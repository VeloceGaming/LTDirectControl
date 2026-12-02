//! The HUD's skill slots: cooldowns, readiness cues, charges, refusals and
//! health ticks.
use super::*;
pub(super) fn cooldown(ticks: usize) -> String {
    let tenths = ticks.div_ceil(6);
    if ticks == 0 {
        crate::lang::tr("Ready").into()
    } else if tenths < 30 {
        format!("{}.{}", tenths / 10, tenths % 10)
    } else {
        ticks.div_ceil(60).to_string()
    }
}
/// How far the drain edge has warmed (0 white, 1 signal yellow).
pub(super) fn edge_warmth(remaining: usize, peak: usize) -> f32 {
    let progress = 1. - remaining as f32 / peak.max(1) as f32;
    ((progress - EDGE_WARM_FROM) / (1. - EDGE_WARM_FROM)).clamp(0., 1.)
}
/// Keep the moving edge from passing the ready cue's resting position.
/// The shade still drains all the way to zero; this only positions the line.
pub(super) fn cooldown_edge_y(drain: f32, ready_cue: bool) -> f32 {
    if ready_cue {
        READY_EDGE_Y
    } else {
        drain.max(READY_EDGE_Y)
    }
}
/// The ready cue `seconds` after the skill became ready: (edge opacity,
/// icon lift from the cooling brightness, 0 to 1), or None once it is over.
pub(super) fn ready_cue(seconds: f32) -> Option<(f32, f32)> {
    let fade = ((seconds - READY_BEAT) / READY_FADE).clamp(0., 1.);
    (seconds < READY_BEAT + READY_FADE).then(|| {
        let eased = crate::hud_motion::easing(fade, true);
        (1. - eased, eased)
    })
}
pub(super) fn ready_flash_strength(seconds: f32) -> f32 {
    1. - crate::hud_motion::easing(
        ((seconds - READY_FLASH_HOLD) / READY_FLASH_FADE).clamp(0., 1.),
        true,
    )
}
/// Whether the end of a cooldown that peaked at `peak` ticks asks for the chime.
/// An opaque grey at `level` (0 black, 1 white), as `rrggbbaa`.
pub(super) fn grey(level: f32) -> String {
    let v = (level.clamp(0., 1.) * 255.).round() as u8;
    format!("{v:02x}{v:02x}{v:02x}ff")
}
/// A slot shows "--": not learned, or the champion's data says it has no
/// effect. Death is not unavailability: its cooldowns keep showing, like
/// League (the author, 2026-10-20: all "-" while dead).
pub(super) fn skill_unavailable(s: &Snapshot, skills: HudSkills, slot: usize) -> bool {
    s.level < UNLOCK_LEVELS[slot] || skills.available[slot] == Some(false)
}
/// A short held edge warning, then a fade. Repeated presses restart it;
/// holding a key does not. This is functional feedback, like the ready cue.
pub(super) fn denied_strength(seconds: f32) -> f32 {
    1. - crate::hud_motion::easing(((seconds - 0.08) / 0.22).clamp(0., 1.), true)
}
pub(super) fn charge_mark_x(total: usize, mark: usize) -> usize {
    let width = total * CHARGE_MARK_W + (total - 1) * CHARGE_MARK_GAP;
    (SKILL_SIZE - width) / 2 + mark * (CHARGE_MARK_W + CHARGE_MARK_GAP)
}
/// Both feedback cues share the same permanent rings. Red takes priority;
/// gold begins at band 1 (x/y 2), inside R's existing 2 px yellow border.
pub(super) fn slot_glow_color(band: usize, denied: f32, ready: f32) -> u32 {
    let feather = 1. - band as f32 / DENIED_BANDS as f32;
    let (rgb, alpha) = if denied > 0. {
        (0x8f162400, 210. * feather * feather * denied)
    } else {
        let alpha = match band {
            0 => 0.,
            1 | 2 => 230.,
            _ => 125. * feather * feather,
        };
        (0xfff1b300, alpha * ready)
    };
    rgb | alpha.round().clamp(0., 255.) as u32
}
pub(super) fn charge_display(remaining: Option<usize>, total: Option<usize>) -> ChargeDisplay {
    let Some(remaining) = remaining else {
        return ChargeDisplay::Hidden;
    };
    match total {
        Some(total @ 2..=CHARGE_MARKS) => ChargeDisplay::Marks {
            filled: remaining.min(total),
            total,
        },
        Some(total) if total > CHARGE_MARKS => {
            ChargeDisplay::Count(format!("{} / {total}", remaining.min(total)))
        }
        None => ChargeDisplay::Count(remaining.to_string()),
        _ => ChargeDisplay::Hidden,
    }
}

impl HudUi {
    /// The visual cues keep the zero-usable-to-ready trigger. The return
    /// value asks for the chime (played only when "Skill ready sound" is on):
    /// every skill that comes back (the author, 2026-10-22: no 4 s minimum),
    /// and every further use of a multi-use skill that refills while it is
    /// already usable. `uses` is (uses now, uses it holds) for a multi-use
    /// skill.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn track_readiness(
        &mut self,
        slot: usize,
        live: bool,
        ready: bool,
        remaining: usize,
        full: Option<usize>,
        uses: Option<(usize, usize)>,
        now: Instant,
    ) -> bool {
        let recovered = live && ready && self.cooling[slot];
        // A further use came back: the count rose from one or more, with the
        // same number of uses held (not a level-up that adds one).
        let use_back = live
            && matches!((self.use_count[slot], uses),
                (Some((was, held_was)), Some((now_uses, held))) if held == held_was && was > 0 && now_uses > was);
        self.use_count[slot] = uses.filter(|_| live);
        let chime = recovered || use_back;
        if recovered {
            self.ready_at[slot] = Some(now);
        }
        if ready {
            self.cooldown_peak[slot] = 0;
        } else {
            self.cooldown_peak[slot] = self.cooldown_peak[slot].max(remaining);
        }
        self.cooling[slot] = live && !ready && self.full_length(slot, full) >= READY_CUE_MIN_TICKS;
        chime
    }
    /// The cooldown bar's full length: one use's refill time from the game's
    /// cooldown read (1.5.0-dev32), or the highest remaining time seen since
    /// the skill was last ready when no fresh read is at hand.
    pub(super) fn full_length(&self, slot: usize, full: Option<usize>) -> usize {
        full.unwrap_or(self.cooldown_peak[slot])
    }
    /// The denied and ready rings, the charge marks and the uses count.
    pub(super) fn skill_feedback(
        &mut self,
        i: usize,
        denied_at: Option<Instant>,
        ready_flash: f32,
        charges: ChargeDisplay,
    ) {
        let denied = denied_at.map_or(0., |at| {
            denied_strength(crate::clock::since(at).as_secs_f32())
        });
        let shown = denied > 0. || ready_flash > 0.;
        let k = &mut self.view.skills[i];
        k.glow.0 = shown;
        if shown {
            for band in 0..DENIED_BANDS {
                k.glow.1[band] = slot_glow_color(band, denied, ready_flash);
            }
        }
        for (mark, m) in k.charges.iter_mut().enumerate() {
            let (visible, filled, x) = match charges {
                ChargeDisplay::Marks { filled, total } => {
                    (mark < total, mark < filled, charge_mark_x(total, mark))
                }
                _ => (false, false, 0),
            };
            m.shown = visible;
            m.x = x as f32;
            if visible {
                m.fill = if filled { 0xfdee00ff } else { 0x141311ff };
            }
        }
        match &charges {
            ChargeDisplay::Count(text) => k.uses.set(text),
            _ => k.uses.set(""),
        }
    }
    /// The ready sound, when this skill (or one of its uses) comes off
    /// cooldown.
    fn sound_when_ready(
        &mut self,
        i: usize,
        live: bool,
        ready: bool,
        remaining: usize,
        skills: HudSkills,
    ) {
        let uses = skills.uses[i]
            .zip(skills.uses_max[i])
            .filter(|(_, held)| *held > 1);
        if self.track_readiness(
            i,
            live,
            ready,
            remaining,
            skills.period[i],
            uses,
            crate::clock::now(),
        ) {
            crate::ui_sound::ready();
        }
    }

    /// The ready cue (opacity, lift) and flash strength since the skill came
    /// off cooldown; the flash's start is forgotten once it is over.
    fn ready_cue_state(&mut self, i: usize, live: bool, ready: bool) -> (Option<(f32, f32)>, f32) {
        let ready_age = self.ready_at[i]
            .filter(|_| live && ready)
            .map(|at| crate::clock::since(at).as_secs_f32());
        let cue = ready_age.and_then(ready_cue);
        let ready_flash = ready_age.map_or(0., ready_flash_strength);
        if ready_flash <= 0. {
            self.ready_at[i] = None;
        }
        (cue, ready_flash)
    }

    /// One skill slot while you play: readiness (and its chime), the
    /// cooldown drain, hover, press and the slot's border.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn skill_slot(
        &mut self,
        ctx: &mut StableClient<'_>,
        k: &crate::hud_nodes::Skill,
        i: usize,
        unlock_level: usize,
        s: &Snapshot,
        skills: HudSkills,
        cursor: Option<(f32, f32)>,
        pressed: bool,
        log: &Logger,
    ) {
        let icon = self.skill_icon(&s.champion, i);
        self.icon(ctx, (k.icon, Some(k.png)), icon, log);
        let learned = s.level >= unlock_level;
        let unavailable = skill_unavailable(s, skills, i);
        let ready = skills.ready[i].unwrap_or(s.cooldowns[i] == 0);
        let remaining = skills.wait[i].unwrap_or(s.cooldowns[i]);
        // Ready cues and sounds wait for the respawn.
        let live = learned && !unavailable && s.alive;
        self.sound_when_ready(i, live, ready, remaining, skills);
        // motion: B4
        let (b4_shade, b4_cue) = pass::b4_learned_drain(&mut self.pass, i, learned);
        if b4_cue && live && ready {
            self.ready_at[i] = Some(crate::clock::now());
        }
        let (cue, ready_flash) = self.ready_cue_state(i, live, ready);
        // A multi-use skill with some uses left still shows the next use
        // refilling, lighter, with its countdown (the author, 2026-10-22).
        let refill = skills.refill[i].filter(|_| ready && !unavailable && learned);
        let shown = refill.unwrap_or(remaining);
        let drain = if unavailable {
            78.
        } else {
            78. * (shown as f32 / self.full_length(i, skills.period[i]).max(1) as f32).min(1.)
        };
        let edge_y = cooldown_edge_y(drain, cue.is_some());
        let edge = match cue {
            Some((opacity, _)) => 0xfdee0000 | u32::from((opacity * 255.).round() as u8),
            None => crate::hud_motion::color_rgba(
                0xffffffff,
                0xfdee00ff,
                edge_warmth(shown, self.full_length(i, skills.period[i])),
            ),
        };
        let edge_shown = (!unavailable && !ready) || cue.is_some() || refill.is_some();
        // The cue sits just inside the slot's border, which is 2 px and
        // yellow on a ready R.
        let v = &mut self.view.skills[i];
        v.drain_edge = crate::hud_draw::Bar {
            shown: edge_shown,
            y: hundredths(edge_y),
            color: edge,
        };
        // motion: A3
        let comet = pass::a3_drain_comet(
            &mut self.pass,
            i,
            !unavailable && !ready && cue.is_none(),
            edge_y,
            edge,
        )
        .view();
        let v = &mut self.view.skills[i];
        v.comet.shown = comet.is_some();
        if let Some((y, color)) = comet {
            (v.comet.y, v.comet.color) = (y, color);
        }
        // motion: C1 (node and hover moved up from the border code below)
        let hover = self.tile_hover(Tile::Skill(i), cursor);
        // motion: C1
        let c1 = pass::c1_slot_hover(&mut self.pass, i, hover);
        self.view.skills[i].keycap = crate::hud_motion::color_rgba(0xeeececff, 0xffffffff, c1);
        let brightness = match cue {
            Some((_, lift)) => COOLING_ICON + (1. - COOLING_ICON) * lift,
            // motion: B4 (restore `None if live && !ready`)
            None if live && (!ready || b4_shade.is_some()) => COOLING_ICON,
            None => 1.,
        };
        // motion: B4, C1 (restore the 1.3.2 shade write)
        let shade = match (learned, refill) {
            (false, _) => 0x141311dd,
            // Still usable: a lighter shade over the bright icon.
            (true, Some(_)) => REFILL_SHADE,
            (true, None) => 0x0a0908cc,
        };
        let shade_on = unavailable || !ready || b4_shade.is_some() || refill.is_some();
        let shade_color = pass::fade(shade, 1. - 0.3 * c1);
        self.view.skills[i].shade = (shade_on, hundredths(b4_shade.unwrap_or(drain)), shade_color);
        // 0: nothing, 1: "--", 2: a countdown.
        let (cooldown_kind, ticks) = if !learned {
            (0u8, 0)
        } else if unavailable {
            (1, 0)
        } else if !ready {
            (2, skills.wait[i].unwrap_or(s.cooldowns[i]))
        } else if let Some(ticks) = refill {
            (2, ticks)
        } else {
            (0, 0)
        };
        let label = &mut self.view.skills[i].cooldown;
        match cooldown_kind {
            1 => label.set("--"),
            2 => label.set(&cooldown(ticks)),
            _ => label.set(""),
        }
        self.skill_feedback(
            i,
            skills.denied_at[i].filter(|_| s.alive),
            ready_flash,
            charge_display(skills.uses[i].filter(|_| !unavailable), skills.uses_max[i]),
        );
        self.view.skills[i].lock = !learned;
        // A ready skill's frame is light, a skill that is not ready dark
        // (1.7.7-dev3); yellow while you aim it.
        let color = if !learned {
            "0b0a09ff"
        } else if skills.aiming == Some(i) {
            "fdee00ff"
        } else if unavailable || skills.available[i].is_none() || !ready {
            "0b0a09ff"
        } else {
            "eeececff"
        };
        let h = self.motion.tonal(&k.hover_key, f32::from(hover), 0.1);
        let press = self
            .motion
            .tonal(&k.press_key, f32::from(hover && pressed), 0.083);
        let border = crate::ui_theme::color(color).unwrap_or(crate::ui_theme::tone(0x4b4a49ff));
        let v = &mut self.view.skills[i];
        v.border = crate::hud_motion::color_rgba(border, 0xffffffff, h);
        v.inset = if color == "fdee00ff" { 2. } else { 1. };
        // The press tint (85 %) on top of the cooldown brightness.
        let level = brightness * (1. - 0.15 * press);
        for art in [k.icon, k.png] {
            self.pk(
                ctx,
                art,
                S1,
                (level,),
                |(level,)| format!("width: 74px; height: 74px; color: #{};", grey(level)),
                log,
            );
        }
    }
    /// The health bar's ticks: one per 100 health (more per tick past 3,200).
    pub(super) fn health_ticks(&mut self, max: Option<usize>) {
        let (_, width) = crate::hud_draw::health_bar(self.view.columns);
        for (i, tick) in self.view.ticks.iter_mut().enumerate() {
            *tick = max.filter(|max| *max > 0).and_then(|max| {
                let step = max.div_ceil(3200).saturating_mul(100);
                let value = (i + 1).saturating_mul(step);
                (value < max).then(|| {
                    let x = ((f64::from(width) * value as f64 / max as f64) * 100.).round() as f32;
                    (x / 100., value % 1000 == 0)
                })
            });
        }
    }
}
