//! The session deck: the select's faces and keys while you choose your
//! athlete, then the key and the chosen face beside the game's portrait
//! row; its clicks, key motion and tooltip.
use super::*;

/// Where the deck stands: the bottom centre of the game's area while you
/// choose your athlete, else after the game's portrait row.
fn deck_anchor(ctx: &StableClient<'_>, select: bool, ingame: (f32, f32, f32, f32)) -> (f32, f32) {
    if select {
        // The bottom centre of the game's area.
        (ingame.0 + ingame.2 / 2., ingame.1 + ingame.3)
    } else {
        // After the game's portrait row, centred on it (its 0.7.4 place
        // at 1920 x 1080 when the row has no layout yet), on even pixels.
        let slots = ctx
            .ui_node_rect(GAME_SLOTS)
            .filter(|r| r.2 > 0. && r.3 > 0.)
            .unwrap_or((ingame.0 + 19., ingame.1 + 1035., 405., 36.));
        let even = |v: f32| (v / 2.).round() * 2.;
        (
            even(slots.0 + slots.2 + 8.),
            even(slots.1 + slots.3 / 2. - session_deck::H_ROW / 2.)
                .min(ingame.1 + ingame.3 - session_deck::H_ROW - 4.),
        )
    }
}

impl SessionUi {
    /// The strip's own tree nodes stay hidden while the deck shows; its root
    /// covers `ingame` so the face nodes are placed in its coordinates.
    fn hide_strip(&mut self, ctx: &mut StableClient<'_>, n: &Nodes) {
        // The strip's tree nodes stay hidden; the root covers `ingame` so
        // the face nodes are placed in its coordinates.
        for b in &n.buttons {
            if b.name.starts_with("lane") {
                self.face(ctx, b.root, None);
            }
        }
        for (node, _) in n.vision {
            self.vis(ctx, node, false);
        }
        self.vis(ctx, n.tooltip, false);
        self.cache.props_keyed(
            ctx,
            n.root,
            S1,
            (false, -1f32, -1f32),
            |_| "anchor_x: 0; anchor_y: 0; pivot_x: 0; pivot_y: 0; x: 0px; y: 0px; width: 1920px; height: 1080px;".into(),
        );
    }

    /// A press and release on the same control clicks it: Start or Take
    /// control, Watch, or one of your athletes (chosen for this match).
    fn handle_deck_click(
        &mut self,
        under: Option<DeckControl>,
        pressed: bool,
        timing: &Arc<NativeTiming>,
    ) {
        if pressed && !self.was_pressed {
            self.deck_press = under;
        }
        let click = (!pressed && self.was_pressed)
            .then_some(self.deck_press)
            .flatten()
            .filter(|c| under == Some(*c));
        if !pressed {
            self.deck_press = None;
        }
        self.was_pressed = pressed;
        // The deck's keys and faces are its own clicks (not `ui_click`):
        // they sound here (1.7.10-dev7).
        if click.is_some() {
            crate::ui_sound::click();
        }
        match click {
            Some(DeckControl::Key) => timing.request_action(true),
            Some(DeckControl::Watch) => timing.request_action(false),
            Some(DeckControl::Tile(lane)) => {
                if let (Some(key), Ok(mut e)) = (timing.match_key(), self.events.lock()) {
                    e.choice = Some((key, timing.generation(), lane));
                }
            }
            None => {}
        }
        if let Some(c) = click.filter(|c| !matches!(c, DeckControl::Tile(_))) {
            self.deck_click = Some((c, crate::clock::now()));
        }
    }

    /// The keys' motion: hover lifts, holding sinks, a click flashes (80 ms)
    /// with four sparks (160 ms); the hovered face lifts; the eye blinks on
    /// hover; the light sweeps across Start every 6 s.
    fn animate_keys(
        &mut self,
        v: &mut session_deck::DeckView,
        under: Option<DeckControl>,
        pressed: bool,
        select: bool,
        team: &[&PlayerIdentity],
    ) {
        // Hover lifts a key, holding sinks it; a click flashes it for 80 ms
        // and sends four sparks out over 160 ms.
        let held = |c: DeckControl| pressed && self.deck_press == Some(c) && under == Some(c);
        let clicked = |c: DeckControl| {
            self.deck_click
                .filter(|(k, _)| *k == c)
                .map(|(_, at)| crate::clock::since(at).as_secs_f32())
                .filter(|t| *t < 0.16)
        };
        for (c, key) in [
            (DeckControl::Key, &mut v.start),
            (DeckControl::Watch, &mut v.watch),
        ] {
            key.hot = under == Some(c);
            key.held = held(c);
            let t = clicked(c);
            key.flash = t.is_some_and(|t| t < 0.08);
            key.spark = t.map(|t| t / 0.16);
        }
        if select {
            v.hover_face = match under {
                Some(DeckControl::Tile(lane)) => team.iter().position(|p| p.lane == lane),
                _ => None,
            };
        }
        // The eye blinks once on hover: half, shut, half, 60 ms each.
        if under == Some(DeckControl::Watch) {
            let at = *self.deck_watch_hover.get_or_insert_with(crate::clock::now);
            v.eye = match crate::clock::since(at).as_millis() {
                0..60 => 1,
                60..120 => 2,
                120..180 => 1,
                _ => 0,
            };
        } else {
            self.deck_watch_hover = None;
        }
        // The light sweep across Start: 0.45 s every 6 s.
        let since = *self.deck_since.get_or_insert_with(crate::clock::now);
        let t = crate::clock::since(since).as_secs_f32() % 6.;
        v.start.sweep = (t < 0.45 && !v.waiting).then_some(t / 0.45);
    }

    /// The tooltip above the deck, starting at the control it names (the
    /// Watch key's ends at its right edge).
    fn deck_tip(
        &self,
        ctx: &mut StableClient<'_>,
        v: &mut session_deck::DeckView,
        under: Option<DeckControl>,
        ai: bool,
        players: &[PlayerIdentity],
    ) {
        // The tooltip above the deck, starting at the control it names (the
        // Watch key's ends at its right edge).
        let keys = &self.keys;
        let text = match under {
            Some(DeckControl::Key) => Some(crate::key_cap::tip(
                if ai {
                    crate::lang::tr("Take control · {key}")
                } else {
                    crate::lang::tr("Start · {key}")
                },
                &keys.start,
            )),
            Some(DeckControl::Watch) => Some(crate::lang::tr("Watch this match").to_owned()),
            Some(DeckControl::Tile(lane)) => players
                .iter()
                .find(|p| p.lane == lane)
                .map(|p| crate::tooltips::champion_name(ctx, &p.champion)),
            None => None,
        };
        let (deck_x, _) = session_deck::origin(v);
        v.tip = text.map(|t| {
            let x = match (under, v.mode) {
                (Some(DeckControl::Watch), _) => {
                    let (wx, _, ww, _) = session_deck::watch_rect(v);
                    wx + ww - session_deck::tip_width(&t)
                }
                (Some(DeckControl::Tile(_)), session_deck::Mode::Select) => v
                    .hover_face
                    .map_or(deck_x, |i| session_deck::face_rect(v, i).0),
                _ => deck_x,
            };
            (t, x)
        });
    }

    /// Beside the game's row: the chosen athlete's face (the game's own
    /// portrait art), and the select's faces hidden.
    fn show_row_face(
        &mut self,
        ctx: &mut StableClient<'_>,
        n: &Nodes,
        v: &session_deck::DeckView,
        players: &[PlayerIdentity],
        selected: Option<usize>,
        ingame: (f32, f32, f32, f32),
    ) {
        let face_shown =
            |done: &str, champion: &str| v.shown && !champion.is_empty() && done == champion;
        for id in n.picks {
            self.face(ctx, id, None);
        }
        let champion = selected
            .and_then(|s| players.iter().find(|p| p.player == s))
            .map(|p| p.champion.clone())
            .unwrap_or_default();
        if !champion.is_empty()
            && self.deck_face != champion
            && ctx.ui_set_champion_icon(&format!("{PATH}.deck_face"), &champion, 32., 32., 2.)
        {
            self.deck_face = champion.clone();
        }
        let (fx, fy, _, _) = session_deck::row_face(v);
        let shown = face_shown(&self.deck_face, &champion);
        let at = shown.then_some((fx + 2. - ingame.0, fy + 2. - ingame.1));
        self.face(ctx, n.deck_face, at);
    }

    /// The spectating deck and the character select (`session_deck.rs`).
    /// While a match loads and while the AI plays: the small deck in the
    /// game's own bottom row, after its portraits; the chosen athlete's tile
    /// there gets the brackets. While the match waits for you ("Ask every
    /// match", Ready; the game hides its own interface then): the character
    /// select at the bottom centre with your five athletes and Watch. They
    /// replace the chooser, the Take control row, the swap column (and the
    /// top plate, `state_plate.rs`). Clicks: the key (Start / Take control),
    /// Watch, and your athletes (choose).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn deck(
        &mut self,
        ctx: &mut StableClient<'_>,
        n: &Nodes,
        phase: Phase,
        players: &[PlayerIdentity],
        selected: Option<usize>,
        timing: &Arc<NativeTiming>,
        cursor: Option<(f32, f32)>,
        pressed: bool,
        log: &Logger,
        bounds: &mut Vec<Rect>,
    ) {
        self.hide_strip(ctx, n);
        self.row_mode = None;
        self.keys.follow(&crate::settings::current_shared());
        let ingame = ctx.ui_node_rect("ingame").unwrap_or((0., 0., 1920., 1080.));
        let select = phase == Phase::Ready;
        let ai = phase == Phase::Ai;
        // Your athletes in lane order: the select's faces.
        let mut team: Vec<&PlayerIdentity> = players.iter().collect();
        team.sort_by_key(|p| p.lane);
        team.truncate(5);
        let at = deck_anchor(ctx, select, ingame);
        // The chosen athlete's tile in the game's row: its children in
        // player order (a guess: logged once so a test can confirm it).
        let children = if select {
            Vec::new()
        } else {
            ctx.ui_child_names(GAME_SLOTS)
        };
        let tile_of = |player: usize| {
            children
                .get(player)
                .and_then(|c| ctx.ui_node_rect(&format!("{GAME_SLOTS}.{c}")))
                .filter(|r| r.2 > 0.)
        };
        if !self.deck_logged && !children.is_empty() {
            self.deck_logged = true;
            log.write(&format!(
                "DECK game portrait row: {} tiles; your players (player, lane) {:?}; deck at ({:.0}, {:.0})",
                children.len(),
                players.iter().map(|p| (p.player, p.lane)).collect::<Vec<_>>(),
                at.0,
                at.1
            ));
        }
        // The brackets fly in (10 px out to 0 in 150 ms) whenever the chosen
        // athlete changes, and when the deck appears.
        if self.deck_selected.is_none_or(|(p, _)| p != selected) {
            self.deck_selected = Some((selected, crate::clock::now()));
        }
        let spread = self.deck_selected.map_or(0., |(_, at)| {
            let t = (crate::clock::since(at).as_secs_f32() / 0.15).min(1.);
            ((1. - t) * 5.).round() * 2.
        });
        let mut v = session_deck::DeckView {
            shown: !crate::ui_root::hidden(),
            mode: if select {
                session_deck::Mode::Select
            } else {
                session_deck::Mode::Row
            },
            at,
            waiting: phase == Phase::Loading,
            start: session_deck::Key {
                cap: self.keys.start.text().to_owned(),
                ..Default::default()
            },
            watch: session_deck::Key {
                cap: self.keys.release.text().to_owned(),
                ..Default::default()
            },
            faces: team.len(),
            chosen: selected.and_then(|s| team.iter().position(|p| p.player == s)),
            tile: selected.filter(|_| !select).and_then(tile_of),
            spread,
            ..Default::default()
        };
        // What the pointer is over: a key, or one of your athletes.
        let covered = covered(cursor);
        let inside = |p: (f32, f32), (x, y, w, h): (f32, f32, f32, f32)| {
            p.0 >= x && p.0 < x + w && p.1 >= y && p.1 < y + h
        };
        let mut under: Option<DeckControl> = None;
        if let Some(p) = cursor.filter(|_| !covered && v.shown) {
            if inside(p, session_deck::start_rect(&v)) && !v.waiting {
                under = Some(DeckControl::Key);
            } else if select && inside(p, session_deck::watch_rect(&v)) {
                under = Some(DeckControl::Watch);
            } else if select {
                // The faces at rest (a lift does not move the target).
                let rest = session_deck::DeckView {
                    chosen: None,
                    hover_face: None,
                    ..v.clone()
                };
                under = (0..team.len())
                    .find(|&i| inside(p, session_deck::face_rect(&rest, i)))
                    .map(|i| DeckControl::Tile(team[i].lane));
            } else {
                under = players
                    .iter()
                    .find(|pl| tile_of(pl.player).is_some_and(|r| inside(p, r)))
                    .map(|pl| DeckControl::Tile(pl.lane));
            }
        }
        self.handle_deck_click(under, pressed, timing);
        self.animate_keys(&mut v, under, pressed, select, &team);
        self.deck_tip(ctx, &mut v, under, ai, players);
        // The faces: the game's own portrait art in tree image nodes.
        let face_shown =
            |done: &str, champion: &str| v.shown && !champion.is_empty() && done == champion;
        if select {
            self.face(ctx, n.deck_face, None);
            for i in 0..5 {
                let champion = team.get(i).map(|p| p.champion.as_str()).unwrap_or("");
                if !champion.is_empty()
                    && self.deck_picks[i] != champion
                    && ctx.ui_set_champion_icon(&format!("{PATH}.pick{i}"), champion, 32., 32., 2.)
                {
                    self.deck_picks[i] = champion.to_owned();
                }
                let shown = i < team.len() && face_shown(&self.deck_picks[i], champion);
                let (fx, fy, _, _) = session_deck::face_rect(&v, i.min(4));
                let at = shown.then_some((fx + 2. - ingame.0, fy + 2. - ingame.1));
                self.face(ctx, n.picks[i], at);
            }
        } else {
            self.show_row_face(ctx, n, &v, players, selected, ingame);
        }
        self.list.clear();
        session_deck::build(&v, &mut self.list);
        if v.shown {
            for (x, y, w, h) in session_deck::bounds(&v) {
                if w > 0. {
                    bounds.push(Rect { x, y, w, h });
                }
            }
        }
        self.deck = v;
    }
}
