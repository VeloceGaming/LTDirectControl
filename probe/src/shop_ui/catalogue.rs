//! The shop's item lists: the rail, the grid, the recommendations, the stat
//! and passive filters and their badges.
use super::*;
pub(super) fn has(item: &shop::Item, filter: usize) -> bool {
    STAT_FILTERS[filter]
        .1
        .iter()
        .any(|k| item.stats.iter().any(|s| s == k))
        || PASSIVE_STATS.with(|p| {
            p.borrow()
                .1
                .get(&item.key)
                .is_some_and(|f| f.contains(&filter))
        })
}
/// Filters from an item's effect text (1.7.8-dev3): a stat an item mod
/// grants in its effect instead of its stats, such as the Riot pack's
/// "Gain 12 Lethality". Only the effect's first paragraph counts, and only
/// when it is not a named passive ("<#colour>Name<>: …"), which may just
/// mention a stat. Each game stat icon in it gives its filter.
pub(super) fn passive_filters(option: &str) -> Vec<usize> {
    let first = option.trim_start().split("\n\n").next().unwrap_or("");
    if named_passive(first) {
        return Vec::new();
    }
    let mut out = Vec::new();
    for tag in first.split("<i#").skip(1) {
        let tag = tag.split('>').next().unwrap_or("");
        let Some(name) = tag
            .strip_prefix("asset/base/ui/banpick/champion_stat_icon:")
            .map(str::trim)
        else {
            continue;
        };
        for (icon, filter) in STAT_ICON_FILTERS {
            if icon == name && !out.contains(&filter) {
                out.push(filter);
            }
        }
    }
    out
}
/// Read every item's effect text once per catalogue (`passive_filters`).
pub(super) fn refresh_passive_stats(
    ctx: &StableClient<'_>,
    hud: &HudUi,
    view: &shop::View,
    log: &Logger,
) {
    PASSIVE_STATS.with(|p| {
        let mut p = p.borrow_mut();
        if p.0.as_ref().is_some_and(|cat| Arc::ptr_eq(cat, &view.cat)) {
            return;
        }
        p.1 = view
            .cat
            .iter()
            .filter(|item| item.enabled)
            .filter_map(|item| {
                let filters = passive_filters(&hud.item_option(ctx, &item.key)?);
                (!filters.is_empty()).then(|| (item.key.clone(), filters))
            })
            .collect();
        p.0 = Some(view.cat.clone());
        log.write(&format!("SHOP UI effect-text filters: {} items", p.1.len()));
    });
}
/// "<#rrggbbaa>Name<>:" (or a full-width colon) at the start.
pub(super) fn named_passive(text: &str) -> bool {
    let Some(rest) = text.strip_prefix("<#") else {
        return false;
    };
    let Some((colour, rest)) = rest.split_once('>') else {
        return false;
    };
    if colour.len() != 8 || !colour.chars().all(|c| c.is_ascii_hexdigit()) {
        return false;
    }
    let Some((name, rest)) = rest.split_once("<>") else {
        return false;
    };
    !name.contains('<')
        && (rest.trim_start().starts_with(':') || rest.trim_start().starts_with('：'))
}

impl ShopUi {
    /// The three tabs: the open tab's block and yellow bar slide over
    /// 167 ms; each icon and name is centred in its tab.
    fn render_tabs(&mut self, ctx: &mut StableClient<'_>) {
        // The open tab's block and yellow bar slide over 167 ms (ease-move).
        let at = self.motion.value("tab", self.tab as u8 as f32, 0.167);
        let x = at * TAB_W as f32;
        let width = tab_x(self.tab as usize + 1) - tab_x(self.tab as usize);
        for node in ["tab_fill", "tab_indicator"] {
            self.props(ctx, node, format!("x: {x:.1}px; width: {width}px;"));
        }
        for (i, (node, tab)) in [
            ("tab_rec", Tab::Recommended),
            ("tab_all", Tab::All),
            ("tab_builds", Tab::Builds),
        ]
        .into_iter()
        .enumerate()
        {
            let on = self.tab == tab;
            let color = if on { "eeececff" } else { "6f6c68ff" };
            // Icon and name centred in the tab.
            let text = match tab {
                Tab::Recommended => tr("Recommended"),
                Tab::All => tr("All items"),
                Tab::Builds => tr("My builds"),
            };
            let tab_w = tab_x(i + 1) - tab_x(i);
            // Centred by the label's width as the game draws it; the label
            // box runs to the tab's end so the name never wraps.
            let text_w = (crate::hud_style::label_width(text, 16.).ceil() as i32).min(tab_w - 40);
            let left = ((tab_w - 26 - text_w) / 2).max(4);
            self.props(
                ctx,
                &format!("{node}.label"),
                format!(
                    "x: {}px; width: {}px; color: #{color};",
                    left + 26,
                    tab_w - left - 28
                ),
            );
            self.props(
                ctx,
                &format!("{node}.icon"),
                format!("x: {left}px; color: #{color};"),
            );
        }
    }

    pub(super) fn render_rail(
        &mut self,
        ctx: &mut StableClient<'_>,
        view: &shop::View,
        cursor: Option<(f32, f32)>,
    ) {
        self.render_tabs(ctx);
        // Stat filters present in this item set, in their groups. Counts
        // (in the hover name) show how many items would remain if that
        // filter were added to the ticked ones.
        let matching = |extra: Option<usize>, active: &[usize]| {
            view.cat
                .iter()
                .filter(|item| item.enabled)
                .filter(|item| active.iter().chain(extra.iter()).all(|f| has(item, *f)))
                .count()
        };
        let present = |f: usize| view.cat.iter().any(|item| item.enabled && has(item, f));
        let groups: Vec<Vec<usize>> = FILTER_GROUPS
            .iter()
            .map(|g| {
                g.iter()
                    .copied()
                    .filter(|f| present(*f))
                    .collect::<Vec<_>>()
            })
            .filter(|g| !g.is_empty())
            .collect();
        self.filters = std::iter::once(None)
            .chain(groups.iter().flatten().copied().map(Some))
            .take(FILTERS)
            .collect();
        // Shown while it slides out, fading to nothing before the icons
        // would cross the window's left edge (the window does not clip).
        let fade = ((self.rail + 12) as f32 / 12.).clamp(0., 1.);
        let show = fade > 0.;
        let dx = self.rail;
        self.props(
            ctx,
            "rail_rule",
            format!("visible: {show}; x: {}px;", RAIL_W + dx),
        );
        // Each button's top, and a short line before each group.
        let mut tops = vec![FILTER_Y];
        let mut seps = Vec::new();
        let mut y = FILTER_Y + FILTER_STEP;
        for g in &groups {
            seps.push(y + (FILTER_GAP - 2) / 2);
            y += FILTER_GAP;
            for _ in g {
                tops.push(y);
                y += FILTER_STEP;
            }
        }
        for i in 0..FILTER_GROUPS.len() {
            match seps.get(i).filter(|_| show) {
                Some(y) => self.props(
                    ctx,
                    &format!("fsep{i}"),
                    format!("visible: true; x: {}px; y: {y}px;", 14 + dx),
                ),
                None => self.visible(ctx, &format!("fsep{i}"), false),
            }
        }
        let active = self.active.clone();
        self.filter_hint = None;
        for i in 0..FILTERS {
            let node = format!("filter{i}");
            match self.filters.get(i).copied().filter(|_| show) {
                Some(f) => {
                    let top = tops.get(i).copied().unwrap_or(FILTER_Y);
                    let (name, count, on) = match f {
                        None => (tr("All"), matching(None, &[]), active.is_empty()),
                        Some(f) => (
                            tr(STAT_FILTERS[f].0),
                            matching(Some(f), &active),
                            active.contains(&f),
                        ),
                    };
                    // Ticked: a light square behind the icon at full
                    // brightness. Others dimmed; dimmer when none would remain.
                    let alpha = if on {
                        255.
                    } else if count == 0 {
                        51.
                    } else {
                        140.
                    };
                    let alpha = format!("{:02x}", (alpha * fade).round() as u8);
                    for j in 0..STAT_ICONS.len() {
                        let shown = f == Some(j);
                        self.props(
                            ctx,
                            &format!("ficon{i}_{j}"),
                            format!(
                                "visible: {shown}; x: {}px; y: {}px; color: #ffffff{alpha};",
                                16 + dx,
                                top + 8
                            ),
                        );
                    }
                    self.props(
                        ctx,
                        &format!("{node}.all"),
                        format!("visible: {}; color: #eeecec{alpha};", f.is_none()),
                    );
                    let hover = Self::hovered(ctx, &node, cursor);
                    let t = self.motion.tonal(&format!("f{i}"), f32::from(on), 0.083);
                    let peak = (61. * fade).round() as u32;
                    let back = hud_motion::color(0xeeec_ec00, 0xeeec_ec00 | peak, t);
                    let back = if hover && !on {
                        "eeecec1f".to_owned()
                    } else {
                        back
                    };
                    self.props(
                        ctx,
                        &node,
                        format!(
                            "visible: true; x: {}px; y: {top}px; btn: {{ back_color: #{back}; }}",
                            6 + dx
                        ),
                    );
                    if hover {
                        self.filter_hint = Some(format!("{name} · {count}"));
                    }
                }
                None => {
                    self.visible(ctx, &node, false);
                    for j in 0..STAT_ICONS.len() {
                        self.props(ctx, &format!("ficon{i}_{j}"), "visible: false;".into());
                    }
                }
            }
        }
    }

    /// Tile badge: a queue position, or nothing.
    pub(super) fn badge(view: &shop::View, item: usize) -> String {
        view.queue
            .iter()
            .position(|q| *q == item)
            .map_or(String::new(), |n| (n + 1).to_string())
    }

    pub(super) fn render_grid(
        &mut self,
        ctx: &mut StableClient<'_>,
        view: &shop::View,
        hud: &HudUi,
        entries: &[(Entry, i32, f32)],
        height: f32,
        cursor: Option<(f32, f32)>,
    ) {
        let scroll = self.scroll;
        let visible = entries.iter().filter(|(e, _, top)| {
            let h = if matches!(e, Entry::Head(_)) {
                HEAD_H
            } else {
                TILE_H
            };
            let y = VIEW_TOP + top - scroll;
            y + h > VIEW_TOP && y < VIEW_BOTTOM
        });
        let mut tiles = vec![None; TILES];
        let (mut t, mut h) = (0, 0);
        for (entry, x, top) in visible {
            let y = VIEW_TOP + top - self.scroll;
            match *entry {
                Entry::Head(tier) if h < HEADS => {
                    let node = format!("head{h}");
                    self.props(
                        ctx,
                        &node,
                        format!("visible: true; x: {}px; y: {y:.1}px;", GRID_X + self.rail),
                    );
                    let name = match tier {
                        0 => tr("LEVEL 1 · BASE PARTS").to_owned(),
                        t => trf("LEVEL {level}", &[("level", &(t + 1))]),
                    };
                    self.text(ctx, &format!("{node}.text"), &name);
                    h += 1;
                }
                Entry::Tile(item) if t < TILES => {
                    let node = format!("tile{t}");
                    let key = view.cat[item].key.clone();
                    let hover = Self::hovered(ctx, &node, cursor);
                    let back = self.tone(&format!("tile{item}"), hover);
                    let selected = self.root == Some(item);
                    let x = x + self.rail;
                    self.props(ctx, &node, format!("visible: true; x: {x}px; y: {y:.1}px; btn: {{ back_color: #{back:08x}; color: #{}; stroke: {}; }}", if selected { SELECTED } else if hover { "ffffffff" } else { "00000000" }, if selected { 2 } else { u32::from(hover) }));
                    self.icon(ctx, &format!("{node}.icon"), hud, Some(&key));
                    let badge = Self::badge(view, item);
                    // Item list: items you cannot buy right now (gold or a
                    // full inventory) are dimmed, owned or not: another copy
                    // can be bought.
                    let dim = !self.buyable(view, item);
                    self.tint(ctx, &format!("{node}.icon"), dim);
                    // League price: gold still needed; red when not affordable now.
                    self.price_label(ctx, &format!("{node}.price"), view, item);
                    // Only a queue position is badged; owned items look normal.
                    self.visible(ctx, &format!("{node}.badge"), !badge.is_empty());
                    self.visible(ctx, &format!("{node}.badge_text"), !badge.is_empty());
                    self.visible(ctx, &format!("{node}.badge_check"), false);
                    self.text(ctx, &format!("{node}.badge_text"), &badge);
                    tiles[t] = Some(item);
                    t += 1;
                }
                _ => {}
            }
        }
        for i in h..HEADS {
            self.visible(ctx, &format!("head{i}"), false);
        }
        for i in t..TILES {
            self.visible(ctx, &format!("tile{i}"), false);
        }
        self.tiles = tiles;
        let max = max_scroll(height);
        let view_h = VIEW_BOTTOM - VIEW_TOP;
        let thumb = if max > 0. {
            (view_h * view_h / (height + 16.)).max(40.)
        } else {
            view_h
        };
        let y = VIEW_TOP
            + if max > 0. {
                (view_h - thumb) * self.scroll / max
            } else {
                0.
            };
        self.props(
            ctx,
            "scroll_thumb",
            format!("visible: {}; y: {y:.1}px; height: {thumb:.1}px;", max > 0.),
        );
        self.visible(ctx, "scroll_track", max > 0.);
    }
    pub(super) fn hide_grid(&mut self, ctx: &mut StableClient<'_>) {
        for i in 0..HEADS {
            self.visible(ctx, &format!("head{i}"), false);
        }
        for i in 0..TILES {
            self.visible(ctx, &format!("tile{i}"), false);
        }
        self.tiles = vec![None; TILES];
        self.visible(ctx, "scroll_thumb", false);
        self.visible(ctx, "scroll_track", false);
    }
    pub(super) fn tone(&mut self, key: &str, hover: bool) -> u32 {
        // Hover tint over 100 ms (tonal).
        let h = self
            .motion
            .tonal(&format!("h_{key}"), f32::from(hover), 0.1);
        u32::from_str_radix(
            &hud_motion::color(0x0000_0000, crate::ui_theme::tone(0x3a38_37ff), h),
            16,
        )
        .unwrap_or(0)
    }

    pub(super) fn render_recommended(
        &mut self,
        ctx: &mut StableClient<'_>,
        view: &shop::View,
        hud: &HudUi,
        cursor: Option<(f32, f32)>,
    ) {
        // Without the filter column the list starts at the window's edge.
        let (x, w) = (GRID_X + self.rail, GRID_W - self.rail);
        self.props(ctx, "rec_head", format!("visible: true; x: {x}px;"));
        self.text(ctx, "rec_note", tr("The game's build list for your champion. Click a row for details; Buy or right-click to buy it, or queue the whole build in order."));
        // A thin grey outline (1.7.8-dev4: Buy stays the one yellow
        // action); hover lightens it.
        let hover = Self::hovered(ctx, "queue_build", cursor);
        let back = self.tone("queue_build", hover);
        self.props(
            ctx,
            "queue_build",
            format!("visible: true; btn: {{ back_color: #{back:08x}; color: #{}; stroke: 1; }} text: {{ color: #eeececff; }}", if hover { "989694ff" } else { "6f6d6bff" }),
        );
        self.recs = view.live.build.iter().copied().take(RECS).collect();
        // The note under the last row, when it fits above the band.
        let note_y = REC_Y + self.recs.len() as i32 * REC_STEP + 6;
        self.props(
            ctx,
            "rec_note",
            format!(
                "visible: {}; x: {x}px; y: {note_y}px; width: {w}px;",
                note_y as f32 + 40. <= VIEW_BOTTOM
            ),
        );
        for i in 0..RECS {
            let node = format!("rec{i}");
            let Some(item) = self.recs.get(i).copied() else {
                self.visible(ctx, &node, false);
                continue;
            };
            let key = view.cat[item].key.clone();
            let name = self.name(ctx, hud, &key);
            self.props(
                ctx,
                &node,
                format!("visible: true; x: {x}px; width: {w}px;"),
            );
            self.props(ctx, &format!("{node}.plate"), format!("width: {w}px;"));
            self.props(
                ctx,
                &format!("{node}.state"),
                format!("x: {}px; width: {}px;", w - 276, GRID_W - 312),
            );
            self.icon(ctx, &format!("{node}.icon"), hud, Some(&key));
            self.text(ctx, &format!("{node}.name"), &format!("{}. {name}", i + 1));
            // The build wants one copy: owned means complete.
            let plan = if view.live.owned.contains(&item) {
                None
            } else {
                match self.purchase_offer(view, item) {
                    shop::Offer::Plan(steps) => Some(steps),
                    _ => None,
                }
            };
            let (sub, state) = match &plan {
                None if view.live.owned.contains(&item) => {
                    (tr("Complete").to_owned(), tr("Owned").to_owned())
                }
                None => (tr("No free slot").to_owned(), String::new()),
                Some(steps) => {
                    let total: usize = steps.iter().map(|s| view.cat[s.item()].price).sum();
                    let next = view.cat[steps[0].item()].key.clone();
                    let next_name = self.name(ctx, hud, &next);
                    (
                        {
                            let gold = format!(
                                "<#{}>{}<>",
                                if view.live.gold >= total {
                                    "fdee00ff"
                                } else {
                                    "ff642eff"
                                },
                                number(total)
                            );
                            if steps.len() == 1 {
                                trf("Need {gold} · 1 step", &[("gold", &gold)])
                            } else {
                                trf(
                                    "Need {gold} · {count} steps",
                                    &[("gold", &gold), ("count", &steps.len())],
                                )
                            }
                        },
                        trf(
                            "Next: {item} · {price}",
                            &[
                                ("item", &next_name),
                                ("price", &number(view.cat[steps[0].item()].price)),
                            ],
                        ),
                    )
                }
            };
            self.text(ctx, &format!("{node}.sub"), &sub);
            self.text(ctx, &format!("{node}.state"), &state);
            let hover = Self::hovered(ctx, &node, cursor);
            let selected = self.root == Some(item);
            self.props(
                ctx,
                &node,
                format!(
                    "btn: {{ color: #{}; stroke: {}; }}",
                    if selected {
                        SELECTED
                    } else if hover {
                        "ffffffff"
                    } else {
                        "00000000"
                    },
                    if selected { 2 } else { u32::from(hover) }
                ),
            );
        }
    }
    pub(super) fn hide_recommended(&mut self, ctx: &mut StableClient<'_>) {
        self.visible(ctx, "queue_build", false);
        self.visible(ctx, "rec_head", false);
        self.visible(ctx, "rec_note", false);
        for i in 0..RECS {
            self.visible(ctx, &format!("rec{i}"), false);
        }
        self.recs.clear();
    }
}
