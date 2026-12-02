//! The ping wheel's window: its template, faces and drawing.
use super::*;
/// The window's nodes, built like the emote wheel's template: the click
/// catcher, the wheel (`wheel_draw::NODES`: its pictures as image nodes, in
/// draw order), the tooltip's two labels (the emote wheel's label node),
/// the pins and the preview, and the stack's glyphs and portraits. The
/// tooltip's strip, the stack's boxes and countdown are drawn
/// (`Pings::list`).
pub(super) fn template() -> String {
    // The wheel's pictures take z 2302 on, under the tooltip's strip (2328).
    const { assert!(2302 + wheel_draw::NODES.len() - 1 < 2328) };
    let node = wheel_draw::NODE;
    let mut s = format!("lt_pings:empty {{ x: 0px; y: 0px; width: 1920px; height: 1080px; visible: false; ignore_event: true; z: 1040;\n#capture:color {{ x: 0px; y: 0px; width: 1920px; height: 1080px; color: #00000000; visible: false; ignore_event: false; z: 2300; }}\n#wheel:empty {{ width: {node}px; height: {node}px; visible: false; ignore_event: true; z: 2301;\n");
    for (z, n) in (2302..).zip(wheel_draw::NODES.iter().skip(1)) {
        let id = n.trim_start_matches("wheel.");
        s.push_str(&format!("#{id}:image {{ width: 1px; height: 1px; visible: false; ignore_event: true; z: {z}; }}\n"));
    }
    s.push_str("}\n");
    // The tooltip's two labels (the emote wheel's label node), placed each
    // frame beside the chosen slot.
    let size = wheel_draw::TIP_SIZE;
    let (width, height) = (wheel_draw::TIP_LABEL, wheel_draw::TIP_LINE);
    for (id, color) in [
        ("tip_name", 0xeeececffu32),
        ("tip_place", wheel_draw::TIP_PLACE),
    ] {
        s.push_str(&format!("#{id}:label {{ x: 0px; y: 0px; width: {width}px; height: {height}px; size: {size}; font: \"asset/lt_direct_control/font/medium\"; align_x: Left; align_y: Center; color: #{color:08x}; text: \"\"; visible: false; ignore_event: true; z: 2331; }}\n"));
    }
    let singles = [
        ("pin", 1046),
        ("pin_glyph", 1047),
        ("mini", 1106),
        ("mini_glyph", 1107),
        ("preview", 2340),
        ("preview_glyph", 2341),
    ];
    for id in mark::HEAD_NODES {
        s.push_str(&format!("#{id}:image {{ width: 1px; height: 1px; visible: false; ignore_event: true; z: 1045; }}
"));
    }
    for (id, z) in singles {
        s.push_str(&format!("#{id}:image {{ width: 1px; height: 1px; visible: false; ignore_event: true; z: {z}; }}\n"));
    }
    for id in stack::NODES {
        s.push_str(&format!("#{id}:image {{ width: 1px; height: 1px; visible: false; ignore_event: true; z: 1115; }}\n"));
    }
    s.push_str("}\n");
    s
}

impl Pings {
    pub(super) fn props(&mut self, ctx: &mut StableClient<'_>, path: &str, value: &str) {
        crate::hud_motion::properties(ctx, &mut self.cache, path, value);
    }
    /// A stack portrait node shows `name`'s champion icon (set once per
    /// name, tried again a second later on failure, as the session strip),
    /// fitted to the Tab panel's 44 x 48 box at sprite scale 2
    /// (1.7.1-dev21, spec section 14.1). Superseded 2026-11-04: dev15 to
    /// dev19 passed scale 0, which sizes the face to nothing (seen in game,
    /// dev19); dev20's 22 px box was too small and cropped (seen, dev20).
    /// Research builds log each attempt (`PING face`).
    #[cfg_attr(not(feature = "research"), allow(unused_variables))]
    pub(super) fn face(
        &mut self,
        ctx: &mut StableClient<'_>,
        node: &'static str,
        name: Option<&str>,
        log: &Logger,
    ) -> bool {
        let Some(name) = name else {
            return false;
        };
        if self.faces.get(node).is_some_and(|n| n == name) {
            return true;
        }
        let due = self.face_tried.get(node).is_none_or(|(old, at)| {
            old != name || crate::clock::since(at) >= Duration::from_secs(1)
        });
        if due {
            self.face_tried
                .insert(node, (name.to_owned(), crate::clock::now()));
            let (w, h) = stack::FACE;
            let ok = ctx.ui_set_champion_icon(&format!("{PATH}.{node}"), name, w, h, 2.);
            #[cfg(feature = "research")]
            log.write(&format!("PING face node={node} name={name} ok={ok}"));
            if ok {
                self.faces.insert(node, name.to_owned());
                return true;
            }
        }
        false
    }
    /// The answer stack, under the target state panel, with the target's and
    /// the recipients' faces.
    fn render_stack(
        &mut self,
        ctx: &mut StableClient<'_>,
        faces: Option<(Option<String>, [Option<String>; 5])>,
        now: Instant,
        log: &Logger,
    ) {
        let hidden = || "visible: false;".to_owned();
        // The answer stack, under the target state panel.
        let mut stack_nodes: [String; 12] = std::array::from_fn(|_| hidden());
        if let Some((target, rows)) = faces {
            let target_face = self.face(ctx, "stack_face", target.as_deref(), log);
            let row_faces: [bool; 5] = std::array::from_fn(|i| {
                let node = stack::NODES[2 + i];
                self.face(ctx, node, rows[i].as_deref(), log)
            });
            let ingame = ctx.ui_node_rect("ingame");
            let origin = crate::draw_list::anchored(
                ingame,
                (stack::ROW.0, stack::HEIGHT),
                (0., 0.),
                (0., 0.),
                STACK_AT,
            );
            if let Some(s) = self.stack.as_mut() {
                let (bounds, nodes) = s.draw(&mut self.list, origin, (target_face, row_faces), now);
                self.bounds = Some(bounds);
                stack_nodes = nodes;
            }
        }
        for (node, props) in stack::NODES.iter().zip(stack_nodes.iter()) {
            self.props(ctx, &format!("{PATH}.{node}"), props);
        }
    }

    /// The wheel, open or closing, with the chosen slot's tooltip and the
    /// stroke's faint ink trail from the press point.
    fn render_wheel(&mut self, ctx: &mut StableClient<'_>, now: Instant) {
        // The wheel, open or closing.
        let hover = self.hover;
        let view = match (self.state.wheel.as_ref(), self.closing.as_ref()) {
            (Some(w), _) => Some((w.gesture, w.opened, hover, None)),
            (None, Some(c)) => Some((
                c.wheel.gesture,
                c.wheel.opened,
                c.hover,
                Some((c.at, c.fired)),
            )),
            _ => None,
        };
        let drawn = view.and_then(|(g, opened, hover, closing)| {
            let v = wheel_draw::View {
                center: g.center(),
                selection: g.selection(),
                hover,
                opened,
                closing,
                now,
            };
            let nodes = wheel_draw::nodes(&v)?;
            // The tooltip: the chosen slot's name and the place it reads.
            let shown = closing.and_then(|c| c.1).unwrap_or(v.selection);
            let tip = shown.slot().and_then(Slot::at).and_then(|slot| {
                let place = self.place.and_then(|p| slot.place_word(p));
                Some((
                    wheel_draw::tooltip(&v, place.is_some())?,
                    slot.word(),
                    place,
                ))
            });
            Some((nodes, tip))
        });
        let mut tip_shown = false;
        match drawn {
            Some((nodes, tip)) => {
                for (node, props) in wheel_draw::NODES.iter().zip(nodes.iter()) {
                    self.props(ctx, &format!("{PATH}.{node}"), props);
                }
                if let Some((t, name, place)) = tip {
                    tip_shown = true;
                    let (x, y, w, h) = t.strip;
                    self.list.rect(
                        (x - 1., y - 1., w + 2., h + 2.),
                        2328,
                        3.,
                        wheel_draw::TIP_FRAME,
                    );
                    self.list.rect((x, y, w, h), 2329, 2., wheel_draw::TIP_FILL);
                    let label = format!("{PATH}.tip_name");
                    self.cache.text_at(ctx, &label, name);
                    self.props(
                        ctx,
                        &label,
                        &format!("visible: true; x: {:.0}px; y: {:.0}px;", t.name.0, t.name.1),
                    );
                    let label = format!("{PATH}.tip_place");
                    match (t.place, place) {
                        (Some((px, py)), Some(word)) => {
                            self.cache.text_at(ctx, &label, word);
                            self.props(
                                ctx,
                                &label,
                                &format!("visible: true; x: {px:.0}px; y: {py:.0}px;"),
                            );
                        }
                        _ => self.props(ctx, &label, "visible: false;"),
                    }
                }
            }
            None => self.props(ctx, &format!("{PATH}.wheel"), "visible: false;"),
        }
        if !tip_shown {
            self.props(ctx, &format!("{PATH}.tip_name"), "visible: false;");
            self.props(ctx, &format!("{PATH}.tip_place"), "visible: false;");
        }
        // The stroke's faint ink trail from the press point, while open.
        if let Some(w) = self.state.wheel.as_ref() {
            for pair in w.gesture.trail().windows(2) {
                self.list.line(
                    pair[0],
                    pair[1],
                    wheel_draw::TRAIL_WIDTH,
                    2299,
                    wheel_draw::TRAIL_COLOR,
                );
            }
        }
    }

    pub(super) fn render(&mut self, ctx: &mut StableClient<'_>, f: Frame, log: &Logger) {
        let Frame {
            camera: frame,
            show,
            mark_at,
            heads,
            cursor,
            faces,
            now,
        } = f;
        self.list.clear();
        self.bounds = None;
        let open = self.state.wheel.is_some();
        let armed = self.state.armed.is_some();
        let wanted = show
            && (open
                || armed
                || self.closing.is_some()
                || self.mark.is_some()
                || self.stack.is_some());
        if !wanted && !self.shown && (self.ready || !show) {
            return;
        }
        if !ctx.ui_exists(PATH) {
            self.shown = false;
            if !show
                || self
                    .spawn_attempt
                    .is_some_and(|t| t.elapsed() < Duration::from_secs(2))
            {
                return;
            }
            self.spawn_attempt = Some(Instant::now());
            if !self.spawn(ctx) {
                log.write("PING UI spawn failed; the window retries, pings still work");
                return;
            }
        }
        self.ready = true;
        let visible = wanted && !crate::ui_root::hidden();
        self.props(ctx, PATH, &format!("visible: {visible};"));
        // The click catcher, while the wheel is open.
        self.props(
            ctx,
            &format!("{PATH}.capture"),
            &format!("visible: {};", visible && open),
        );
        self.shown = wanted;
        if !visible {
            return;
        }
        // The pins and the armed preview.
        let hidden = || "visible: false;".to_owned();
        let mut pins: [String; 6] = std::array::from_fn(|_| hidden());
        if let (Some(m), Some(frame)) = (self.mark, frame) {
            let [a, b, c, d] = mark::nodes(frame, &m, mark_at, now);
            pins[..4].clone_from_slice(&[a, b, c, d]);
        }
        if let (true, Some(g)) = (armed, self.preview) {
            let [a, b] = mark::preview(cursor, g);
            pins[4..].clone_from_slice(&[a, b]);
        }
        for (node, props) in PIN_NODES.iter().zip(pins.iter()) {
            self.props(ctx, &format!("{PATH}.{node}"), props);
        }
        // Every order's answers over the recipients' champions.
        let answers = match frame {
            Some(frame) => mark::heads(frame, heads.0, heads.1),
            None => std::array::from_fn(|_| hidden()),
        };
        for (node, props) in mark::HEAD_NODES.iter().zip(answers.iter()) {
            self.props(ctx, &format!("{PATH}.{node}"), props);
        }
        self.render_stack(ctx, faces, now, log);
        self.render_wheel(ctx, now);
    }
    pub(super) fn spawn(&mut self, ctx: &mut StableClient<'_>) -> bool {
        self.cache.clear();
        self.faces.clear();
        self.face_tried.clear();
        ctx.ui_spawn_source("ingame", &crate::ui_theme::themed(&template())) && ctx.ui_exists(PATH)
    }
}
