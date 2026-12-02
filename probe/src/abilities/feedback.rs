//! What the player sees of the skills: the HUD's skill state, the refusal
//! chip, the cursor while aiming, and the data the skill preview draws.
use super::*;
impl Abilities {
    pub fn hud_skills(&self) -> HudSkills {
        let Ok(s) = self.0.lock() else {
            return HudSkills::default();
        };
        HudSkills {
            aiming: s.preview.filter(|_| s.active && s.focused),
            available: s
                .metadata
                .as_ref()
                .filter(|m| m.at.elapsed() <= FRESH)
                .map_or([None; 3], |m| m.skills.map(|d| Some(d.is_some()))),
            uses: std::array::from_fn(|i| {
                s.fresh_charges(i)
                    .map(|c| c.multi().then(|| c.remaining(s.cooldowns[i])))
                    .unwrap_or_else(|| {
                        s.last_uses[i]
                            .filter(|(_, _, at)| at.elapsed() <= Duration::from_secs(1))
                            .map(|(n, _, _)| n)
                    })
            }),
            uses_max: std::array::from_fn(|i| {
                s.fresh_charges(i)
                    .map(|c| c.multi().then_some(c.uses))
                    .unwrap_or_else(|| {
                        s.last_uses[i]
                            .filter(|(_, _, at)| at.elapsed() <= Duration::from_secs(1))
                            .map(|(_, total, _)| total)
                    })
            }),
            denied_at: if s.active && s.focused {
                s.denied_at
            } else {
                [None; 3]
            },
            ready: std::array::from_fn(|i| {
                s.fresh_charges(i).map(|c| c.remaining(s.cooldowns[i]) > 0)
            }),
            wait: std::array::from_fn(|i| s.fresh_charges(i).map(|c| c.wait(s.cooldowns[i]))),
            period: std::array::from_fn(|i| s.fresh_charges(i).map(|c| c.period())),
            refill: std::array::from_fn(|i| {
                s.fresh_charges(i).and_then(|c| c.refill(s.cooldowns[i]))
            }),
        }
    }
    pub fn status(&self) -> Option<String> {
        let s = self.0.lock().ok()?;
        if !s.active || !s.focused {
            return None;
        }
        if let Some(slot) = s.preview {
            let d = s
                .metadata
                .as_ref()
                .filter(|m| m.at.elapsed() <= FRESH)
                .and_then(|m| m.skills[slot]);
            return Some(d.map_or_else(
                || {
                    format!(
                        "{} aiming: ability data unavailable | Left-click retry / RMB cancel",
                        NAMES[slot]
                    )
                },
                |d| {
                    format!(
                        "{} aiming: {} | range {:.1} | CD {:.1}s | Left-click cast / RMB cancel",
                        NAMES[slot],
                        d.label(),
                        d.range as f32 / 1000.,
                        s.cooldowns[slot] as f32 / 60.
                    )
                },
            ));
        }
        s.message
            .as_ref()
            .filter(|(_, t)| t.elapsed() < Duration::from_secs(2))
            .map(|(msg, _)| msg.clone())
    }
    /// The refused cast's chip, for 1.4 s (1.7.9-dev9; it replaced the
    /// feedback banner's text).
    pub fn feedback_chip(&self) -> Option<crate::hud_draw::Chip> {
        let s = self.0.lock().ok()?;
        if !s.active || !s.focused {
            return None;
        }
        s.chip
            .filter(|(_, t)| t.elapsed() < Duration::from_millis(1400))
            .map(|(c, _)| c)
    }
    pub fn set_hud_hover(&self, slot: Option<usize>) {
        if let Ok(mut s) = self.0.lock() {
            s.hud_hover = slot.filter(|i| *i < 3).map(|i| (i, Instant::now()));
        }
    }
    pub(super) fn preview_data(&self) -> Option<(crate::skill_preview::Preview, bool)> {
        let s = self.0.lock().ok()?;
        if !s.active || !s.focused || s.updated.is_none_or(|t| t.elapsed() > FRESH) {
            return None;
        }
        let hover = s.preview.is_none();
        let slot = s.preview.or_else(|| {
            s.hud_hover
                .filter(|(_, at)| at.elapsed() <= FRESH)
                .map(|(i, _)| i)
        })?;
        let metadata = s.metadata.as_ref().filter(|m| m.at.elapsed() <= FRESH)?;
        let desc = metadata.skills[slot]?;
        let ready = s.level.is_some_and(|level| level >= [1, 3, 5][slot])
            && s.fresh_charges(slot).map_or(s.cooldowns[slot] == 0, |c| {
                c.remaining(s.cooldowns[slot]) > 0
            });
        let target = if !hover && desc.casting == 0 {
            let picked = if desc.target == 4 {
                s.actor.map(InputTargetV1::target)
            } else {
                s.bind_cursor(slot, s.champion_only)
            };
            picked.and_then(|t| {
                s.units
                    .as_ref()
                    .filter(|(_, at)| at.elapsed() <= FRESH)?
                    .0
                    .iter()
                    .find(|u| u.id == t.target_id)
                    .copied()
            })
        } else {
            None
        };
        Some((
            crate::skill_preview::Preview {
                origin: s.position?,
                aim: (!hover).then(|| s.aim.map(|a| a.world)).flatten(),
                casting: desc.casting,
                self_target: desc.target == 4,
                allies: crate::skill_preview::targets_allies(desc.target as usize),
                range: desc.range,
                ready,
                geometry: crate::skill_preview::main_purpose(
                    crate::skill_preview::with_assignment(s.champion.as_deref(), slot, || {
                        crate::skill_preview::resolve(
                            s.geometry
                                .as_ref()
                                .filter(|(_, at)| at.elapsed() <= FRESH)
                                .map(|(g, _)| &g[slot]),
                            crate::skill_preview::geometry(s.champion.as_deref(), slot),
                        )
                    }),
                    desc.casting == 0,
                ),
                target,
            },
            hover,
        ))
    }
    pub fn draw(&self, ctx: &mut StableClient<'_>, camera: &crate::camera::CameraControl) {
        let data = self.preview_data();
        let (Some(data), Some(frame)) = (data, camera.frame()) else {
            return;
        };
        let mut blockers = camera.overlay_blockers();
        blockers.push(frame.minimap);
        let (data, hover) = data;
        let drawing = if hover {
            crate::skill_preview::hover_drawing(frame, data)
        } else {
            crate::skill_preview::drawing(frame, data)
        };
        drawing.render(ctx, frame, &blockers);
    }
    /// Unit-target aiming replaces passive hover with that skill's eligible
    /// winner. Some(None) deliberately clears hover when aiming misses.
    pub fn hover_target(&self, self_cast: bool) -> Option<Option<Unit>> {
        let s = self.0.lock().ok()?;
        let slot = s.preview?;
        let desc = s
            .metadata
            .as_ref()
            .filter(|m| m.at.elapsed() <= FRESH)?
            .skills[slot]?;
        if desc.casting != 0 {
            return None;
        }
        if self_cast || desc.target == 4 {
            return Some(None);
        }
        Some(s.bind_cursor(slot, s.champion_only).and_then(|target| {
            let (units, _) = s.units.as_ref().filter(|(_, at)| at.elapsed() <= FRESH)?;
            units.iter().find(|u| u.id == target.target_id).copied()
        }))
    }
    pub fn cursor_feedback(&self, self_cast: bool) -> Option<crate::cursor::SkillCursor> {
        use crate::cursor::SkillCursor;
        let s = self.0.lock().ok()?;
        let slot = s.preview?;
        let valid = (|| {
            let desc = s
                .metadata
                .as_ref()
                .filter(|m| m.at.elapsed() <= FRESH)?
                .skills[slot]?;
            let ready = s.level.is_some_and(|l| l >= [1, 3, 5][slot])
                && s.fresh_charges(slot).map_or(s.cooldowns[slot] == 0, |c| {
                    c.remaining(s.cooldowns[slot]) > 0
                });
            if !ready {
                return Some(SkillCursor::Invalid);
            }
            if desc.casting != 0 {
                return Some(SkillCursor::Free);
            }
            if desc.target == 4 {
                return Some(SkillCursor::Valid);
            }
            if self_cast {
                let actor = s.actor?;
                let (units, _) = s.units.as_ref().filter(|(_, at)| at.elapsed() <= FRESH)?;
                return Some(
                    if units
                        .iter()
                        .any(|u| u.id == actor && eligible(desc.target, actor, u))
                    {
                        SkillCursor::Valid
                    } else {
                        SkillCursor::Invalid
                    },
                );
            }
            Some(
                if s.bind_cursor(slot, s.champion_only)
                    .is_some_and(|t| t.target_id != usize::MAX)
                {
                    SkillCursor::Valid
                } else {
                    SkillCursor::Invalid
                },
            )
        })();
        Some(valid.unwrap_or(SkillCursor::Invalid))
    }
}
