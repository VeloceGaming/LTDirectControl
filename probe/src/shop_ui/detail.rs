//! The shop's item detail: the description, stats, buy button and tip.
use super::*;
impl Description {
    pub(super) fn prepare(&mut self, key: &str, body: &str, height: f32) {
        if self
            .source
            .as_ref()
            .is_none_or(|(k, b)| k != key || b != body)
        {
            self.source = Some((key.into(), body.into()));
            self.first = 0;
            let (wrapped, _) = crate::hud_style::wrap(body, BODY_SIZE, BODY_TEXT_W);
            let mut color = String::new();
            self.lines = wrapped
                .split('\n')
                .map(|line| {
                    let mut text = format!("{color}{line}");
                    let mut rest = line;
                    while let Some(start) = rest.find('<') {
                        rest = &rest[start..];
                        let Some(end) = rest.find('>') else {
                            break;
                        };
                        let tag = &rest[..=end];
                        if tag == "<>" {
                            color.clear();
                        } else if tag.starts_with("<#") {
                            color = tag.into();
                        }
                        rest = &rest[end + 1..];
                    }
                    if !color.is_empty() {
                        text.push_str("<>");
                    }
                    text
                })
                .collect();
        }
        self.page = (height / LINE_H).floor().max(1.) as usize;
        self.first = self.first.min(self.max());
    }
    pub(super) fn max(&self) -> usize {
        self.lines.len().saturating_sub(self.page)
    }
    pub(super) fn scroll(&mut self, notches: i32) {
        let steps = (notches.unsigned_abs() as usize).saturating_mul(3);
        self.first = if notches > 0 {
            self.first.saturating_sub(steps)
        } else {
            self.first.saturating_add(steps).min(self.max())
        };
    }
    pub(super) fn text(&self) -> String {
        self.lines
            .iter()
            .skip(self.first)
            .take(self.page)
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// What the recipe rows and parts share in one frame of `render_detail`.
#[derive(Clone, Copy)]
struct RecipeFrame<'a> {
    /// The path automatic buying follows.
    auto: &'a [usize],
    /// The path the player chose, if any.
    chosen: &'a Option<Vec<usize>>,
    /// The first path shown on this page.
    first: usize,
    /// The longest path's length.
    max_len: usize,
    /// Parts shown per row, and the first step shown.
    columns: usize,
    column: usize,
    /// More than one path (upgrade paths); room for path labels.
    branched: bool,
    detailed: bool,
}

impl ShopUi {
    /// "Builds into": what the focused item can become.
    fn render_builds_into(
        &mut self,
        ctx: &mut StableClient<'_>,
        view: &shop::View,
        hud: &HudUi,
        focus: usize,
        cursor: Option<(f32, f32)>,
    ) {
        // Builds into: what the focused item can become.
        self.into = view.cat[focus].next.iter().copied().take(INTO).collect();
        self.visible(ctx, "into_none", self.into.is_empty());
        for i in 0..INTO {
            let node = format!("into{i}");
            let Some(next) = self.into.get(i).copied() else {
                self.visible(ctx, &node, false);
                continue;
            };
            self.visible(ctx, &node, true);
            let k = view.cat[next].key.clone();
            self.icon(ctx, &format!("{node}.icon"), hud, Some(&k));
            let have = view.live.owned.contains(&next);
            let dim = have || !self.buyable(view, next);
            self.tint(ctx, &format!("{node}.icon"), dim);
            self.visible(ctx, &format!("{node}.check"), have);
            self.price_label(ctx, &format!("{node}.price"), view, next);
            let hover = Self::hovered(ctx, &node, cursor);
            let back = self.tone(&format!("i{i}"), hover);
            self.props(ctx, &node, format!("btn: {{ back_color: #{back:08x}; }}"));
        }
    }

    /// One label and "use this path" tick per recipe row.
    fn render_path_rows(
        &mut self,
        ctx: &mut StableClient<'_>,
        view: &shop::View,
        frame: &RecipeFrame<'_>,
        cursor: Option<(f32, f32)>,
    ) {
        let RecipeFrame {
            auto,
            chosen,
            first,
            max_len,
            columns,
            column,
            branched,
            detailed,
        } = *frame;
        for row in 0..RECIPE_ROWS {
            let path = self.recipes.paths.get(row);
            let automatic = path.is_some_and(|p| !auto.is_empty() && p.ends_with(auto));
            let browsed = path.is_some_and(|p| {
                !self.recipes.browsed.is_empty() && p.ends_with(&self.recipes.browsed)
            });
            let mut label = if row == 0 {
                trf("Path {n}", &[("n", &(first + row + 1))])
            } else {
                trf("OR · Path {n}", &[("n", &(first + row + 1))])
            };
            if let Some(path) = path {
                let (cost, _) = recipe_cost(view, path);
                label.push_str(" · ");
                label.push_str(&trf("Need {gold}", &[("gold", &number(cost))]));
            }
            for (on, note) in [
                (automatic, tr("Auto-buy")),
                (browsed && max_len <= columns, tr("Browsed")),
                (column >= path.map_or(0, Vec::len), tr("Earlier steps")),
            ] {
                if on {
                    label.push_str(" · ");
                    label.push_str(note);
                }
            }
            let selected = path.is_some_and(|p| chosen.as_ref() == Some(p));
            let show = branched && path.is_some();
            self.visible(
                ctx,
                &format!("recipe_path{row}"),
                detailed && path.is_some(),
            );
            self.text(ctx, &format!("recipe_path{row}"), &label);
            self.props(
                ctx,
                &format!("recipe_path{row}"),
                format!("color: #{};", if automatic { GOOD } else { INFO }),
            );
            self.props(
                ctx,
                &format!("recipe_path{row}"),
                format!(
                    "y: {:.0}px; width: {}px;",
                    self.recipes.paths_y() + row as f32 * RECIPE_ROW_H,
                    if !branched && max_len > columns {
                        STEPS_X - SIDE_X - 4
                    } else if branched {
                        USE_X - SIDE_X - 8
                    } else {
                        SIDE_W
                    }
                ),
            );
            // Use this path: a tick button, named on hover.
            let node = format!("recipe_use{row}");
            self.recipe_choice(ctx, &node, "", show, selected, cursor);
            self.props(
                ctx,
                &format!("{node}.check"),
                format!(
                    "color: #{};",
                    if selected { "1c1a18ff" } else { "eeececff" }
                ),
            );
            if show && Self::hovered(ctx, &node, cursor) {
                self.use_hint = Some(if selected {
                    tr("Selected path")
                } else {
                    tr("Use this path")
                });
            }
            let y = self.recipes.item_y(row * RECIPE_COLS) + 8.;
            self.props(ctx, &node, format!("x: {USE_X}px; y: {y:.0}px;"));
        }
    }

    /// The recipe's parts: icon, the remaining cost along the row, the link
    /// to the next part (green on the automatic path), owned and focus marks.
    fn render_parts(
        &mut self,
        ctx: &mut StableClient<'_>,
        view: &shop::View,
        hud: &HudUi,
        frame: &RecipeFrame<'_>,
        focus: usize,
        cursor: Option<(f32, f32)>,
    ) {
        let RecipeFrame {
            auto,
            column,
            branched,
            ..
        } = *frame;
        for i in 0..RECIPE {
            let node = format!("recipe{i}");
            let col = i % RECIPE_COLS;
            let y = self.recipes.item_y(i);
            self.props(ctx, &node, format!("y: {y:.0}px;"));
            if col + 1 < RECIPE_COLS {
                self.props(
                    ctx,
                    &format!("recipe_link{i}"),
                    format!("y: {:.0}px;", y + 20.),
                );
                let linked = self.recipe.get(i).copied().flatten().is_some()
                    && self.recipe.get(i + 1).copied().flatten().is_some();
                self.visible(ctx, &format!("recipe_link{i}"), linked);
                if linked {
                    let from = self.recipe[i].unwrap();
                    let to = self.recipe[i + 1].unwrap();
                    let automatic = branched && auto.windows(2).any(|edge| edge == [from, to]);
                    self.props(
                        ctx,
                        &format!("recipe_link{i}"),
                        format!("color: #{};", if automatic { GOOD } else { "~4b4a49ff" }),
                    );
                }
            }
            let Some(step) = self.recipe.get(i).copied().flatten() else {
                self.visible(ctx, &node, false);
                continue;
            };
            self.visible(ctx, &node, true);
            let k = view.cat[step].key.clone();
            self.icon(ctx, &format!("{node}.icon"), hud, Some(&k));
            let have = view.live.owned.contains(&step);
            // Each part shows the remaining cost along THIS row's prefix.
            let path = &self.recipes.paths[i / RECIPE_COLS];
            let at = column + col;
            let (cost, affordable) = recipe_cost(view, &path[..=at]);
            let shown = if have { view.cat[step].price } else { cost };
            self.text(ctx, &format!("{node}.price"), &number(shown));
            let color = if have {
                "989694ff"
            } else if affordable {
                INFO
            } else {
                BAD
            };
            self.props(ctx, &format!("{node}.price"), format!("color: #{color};"));
            let frame = if step == focus { SELECTED } else { "~4b4a49ff" };
            self.props(ctx, &format!("{node}.frame"), format!("color: #{frame};"));
            // Owned: dimmed with a tick. Not buyable now: dimmed, no tick.
            let dim = have || !affordable;
            self.tint(ctx, &format!("{node}.icon"), dim);
            self.visible(ctx, &format!("{node}.check"), have);
            let hover = Self::hovered(ctx, &node, cursor);
            let back = self.tone(&format!("r{i}"), hover);
            self.props(ctx, &node, format!("btn: {{ back_color: #{back:08x}; }}"));
        }
    }

    /// The buy button (what it does now, outlined yellow when it acts) and
    /// the hint under it.
    fn render_buy(
        &mut self,
        ctx: &mut StableClient<'_>,
        view: &shop::View,
        focus: usize,
        chosen: &Option<Vec<usize>>,
        branched: bool,
        cursor: Option<(f32, f32)>,
    ) {
        // Orders of this item still waiting (duplicates of parts are allowed).
        let queued = view.queue.iter().filter(|q| **q == focus).count();
        let offer = self.purchase_offer(view, focus);
        let buying = matches!(offer, shop::Offer::Owned)
            && !self.real.owned.contains(&focus)
            && self.pending.contains(&focus);
        let (label, enabled, back, hint) = if !view.manual {
            (
                tr("Manual shopping off").to_owned(),
                false,
                "~3a3837ff",
                tr("The game is auto-buying for this champion.").to_owned(),
            )
        } else if buying {
            (
                tr("Purchasing").to_owned(),
                false,
                "~3a3837ff",
                if self.paused {
                    tr("Applies when the match resumes.").to_owned()
                } else {
                    tr("Arrives within a moment.").to_owned()
                },
            )
        } else {
            match &offer {
                shop::Offer::Owned => (
                    tr("Unavailable").to_owned(),
                    false,
                    "~3a3837ff",
                    String::new(),
                ),
                shop::Offer::Blocked => (
                    trf(
                        "No free slot · {used}/{slots}",
                        &[("used", &view.live.owned.len()), ("slots", &view.capacity)],
                    ),
                    false,
                    "~3a3837ff",
                    if chosen.is_some() {
                        tr("Chosen path needs a free slot; other components stay in your bag.")
                            .into()
                    } else {
                        String::new()
                    },
                ),
                shop::Offer::Plan(steps) => {
                    let total: usize = steps.iter().map(|s| view.cat[s.item()].price).sum();
                    let first = view.cat[steps[0].item()].price;
                    let again = queued > 0 || view.live.owned.contains(&focus);
                    let price = number(total);
                    let label = if view.in_base && view.live.gold >= first {
                        trf("Purchase · {price}", &[("price", &price)])
                    } else if again {
                        trf("Queue another · {price}", &[("price", &price)])
                    } else {
                        trf("Queue · {price}", &[("price", &price)])
                    };
                    let back = GOOD;
                    let hint = if branched && queued > 0 {
                        tr("Queued purchases keep their path. Remove and requeue to change it.")
                    } else if chosen.is_some() && view.in_base {
                        tr("Chosen path · purchases follow it through completion.")
                    } else if chosen.is_some() {
                        tr("Chosen path · completes at your next base visit.")
                    } else if view.in_base {
                        tr("Right-click any item to buy it. Purchases are final.")
                    } else {
                        tr("Completes automatically at your next base visit.")
                    };
                    (label, true, back, hint.to_owned())
                }
            }
        };
        let size = if crate::hud_style::width(&label, 18.) <= (SIDE_W - 24) as f32 {
            18
        } else {
            15
        };
        // Outlined (1.7.8-dev3): yellow when it acts, grey when it cannot;
        // hover tints the inside.
        let hover = enabled && Self::hovered(ctx, "buy", cursor);
        let accent = if enabled { back } else { "6f6d6bff" };
        let tint = hud_motion::color(
            0xfdee_0000,
            0xfdee_0026,
            self.motion.tonal("buy", f32::from(hover), 0.1),
        );
        self.props(ctx, "buy", format!("ignore_event: {}; btn: {{ back_color: #{tint}; color: #{accent}; stroke: 2; }} text: {{ text: {}; size: {size}; color: #{accent}; }}", !enabled, json(&label)));
        self.text(ctx, "buy_hint", &hint);
    }

    /// The detail heading's cost line (what is still needed, the step price)
    /// and its stat tags.
    fn render_cost_and_tags(
        &mut self,
        ctx: &mut StableClient<'_>,
        view: &shop::View,
        focus: usize,
    ) {
        let cost = match self.remaining(view, focus) {
            Some(t) => format!(
                "{}    {}",
                trf(
                    "Need {gold}",
                    &[(
                        "gold",
                        &format!(
                            "<#{}>{}<>",
                            if view.live.gold >= t {
                                "fdee00ff"
                            } else {
                                "ff642eff"
                            },
                            number(t)
                        )
                    )]
                ),
                trf(
                    "Step price {price}",
                    &[("price", &number(view.cat[focus].price))]
                )
            ),
            None if view.live.owned.contains(&focus) => format!(
                "{}    {}",
                tr("Owned"),
                trf(
                    "Step price {price}",
                    &[("price", &number(view.cat[focus].price))]
                )
            ),
            None => trf(
                "Step price {price}",
                &[("price", &number(view.cat[focus].price))],
            ),
        };
        self.text(ctx, "d_cost", &cost);
        let tags = (0..STAT_FILTERS.len())
            .filter(|f| has(&view.cat[focus], *f))
            .take(3)
            .map(|f| {
                format!(
                    "{} {}",
                    STAT_ICONS[f].inline(),
                    tr(STAT_FILTERS[f].0).to_uppercase()
                )
            })
            .chain(std::iter::once(trf(
                "LEVEL {level}",
                &[("level", &(view.cat[focus].tier + 1))],
            )))
            .collect::<Vec<_>>()
            .join("  ·  ");
        self.text(ctx, "d_tags", &tags);
    }

    /// The item's description below the heading, scrolled by the wheel while
    /// the pointer is over it.
    fn render_description(
        &mut self,
        ctx: &mut StableClient<'_>,
        key: String,
        shift: f32,
        cursor: Option<(f32, f32)>,
        notches: i32,
    ) {
        let body_y = BODY_Y + shift;
        let body = self.bodies.get(&key).cloned().unwrap_or_default();
        let height = (BODY_BOTTOM - body_y).max(LINE_H);
        self.description.prepare(&key, &body, height);
        self.props(
            ctx,
            "d_view",
            format!("y: {body_y:.0}px; height: {height:.0}px;"),
        );
        if Self::hovered(ctx, "d_view", cursor) {
            self.description.scroll(notches);
        }
        self.props(
            ctx,
            "d_body",
            format!("y: {body_y:.0}px; height: {height:.0}px;"),
        );
        self.text(ctx, "d_body", &self.description.text());
        let max = self.description.max();
        self.visible(ctx, "d_scroll_track", max > 0);
        self.visible(ctx, "d_scroll_thumb", max > 0);
        if max > 0 {
            let thumb = (height * self.description.page as f32
                / self.description.lines.len() as f32)
                .max(24.)
                .min(height);
            let y = body_y + (height - thumb) * self.description.first as f32 / max as f32;
            self.props(
                ctx,
                "d_scroll_track",
                format!("y: {body_y:.0}px; height: {height:.0}px;"),
            );
            self.props(
                ctx,
                "d_scroll_thumb",
                format!("y: {y:.1}px; height: {thumb:.1}px;"),
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn render_detail(
        &mut self,
        ctx: &mut StableClient<'_>,
        view: &shop::View,
        hud: &HudUi,
        root: usize,
        focus: usize,
        cursor: Option<(f32, f32)>,
        notches: i32,
    ) {
        self.render_builds_into(ctx, view, hud, focus, cursor);
        // Full structural chains, including ancestors of owned items. Separate
        // rows are alternatives (OR), not components to combine. Purchases
        // use the chosen chain, or automatic cheapest planning by default.
        let chosen = self.choices.get(&root).cloned();
        let auto = self.recipes.prepare(view, root, chosen.as_deref());
        self.recipe = self.recipes.cells();
        let total = self.recipes.total();
        let branched = self.recipes.branched();
        self.text(
            ctx,
            "recipe_head",
            if branched {
                tr("UPGRADE PATHS")
            } else {
                tr("RECIPE")
            },
        );
        let first = self.recipes.page * RECIPE_ROWS;
        self.text(
            ctx,
            "recipe_pages",
            &format!(
                "{}–{}/{}",
                first + 1,
                first + self.recipes.paths.len(),
                total
            ),
        );
        self.visible(ctx, "recipe_pages", total > RECIPE_ROWS);
        self.recipe_control(
            ctx,
            "recipe_prev",
            "<",
            total > RECIPE_ROWS,
            self.recipes.page > 0,
            cursor,
        );
        self.recipe_control(
            ctx,
            "recipe_next",
            ">",
            total > RECIPE_ROWS,
            first.saturating_add(RECIPE_ROWS) < total,
            cursor,
        );
        self.recipe_choice(
            ctx,
            "recipe_auto",
            tr("Automatic (cheapest)"),
            branched,
            chosen.is_none(),
            cursor,
        );
        let max_len = self.recipes.paths.iter().map(Vec::len).max().unwrap_or(0);
        let detailed = self.recipes.detailed();
        let columns = self.recipes.columns();
        let column = self.recipes.column * columns;
        let steps_y = if branched { RECIPE_Y + 8. } else { RECIPE_Y };
        self.props(
            ctx,
            "recipe_steps",
            format!("x: {STEPS_X}px; y: {steps_y:.0}px; width: {STEPS_W}px; height: 24px;"),
        );
        for node in ["recipe_left", "recipe_right"] {
            self.props(ctx, node, format!("y: {steps_y:.0}px; height: 24px;"));
        }
        self.text(
            ctx,
            "recipe_steps",
            &trf(
                "Steps {first}–{last} / {total}",
                &[
                    ("first", &(column + 1)),
                    ("last", &(column + columns).min(max_len)),
                    ("total", &max_len),
                ],
            ),
        );
        self.visible(ctx, "recipe_steps", max_len > columns);
        self.recipe_control(
            ctx,
            "recipe_left",
            "<",
            max_len > columns,
            self.recipes.column > 0,
            cursor,
        );
        self.recipe_control(
            ctx,
            "recipe_right",
            ">",
            max_len > columns,
            self.recipes.column < self.recipes.max_column(),
            cursor,
        );
        let frame = RecipeFrame {
            auto: &auto,
            chosen: &chosen,
            first,
            max_len,
            columns,
            column,
            branched,
            detailed,
        };
        self.render_path_rows(ctx, view, &frame, cursor);
        // Give alternate paths room while retaining the existing detail area.
        let buy_y = self.recipes.buy_y();
        let shift = buy_y - BUY_Y;
        for (node, y) in [
            ("buy", buy_y),
            ("buy_hint", buy_y + 56.),
            ("toast", buy_y + 54.),
            ("d_rule", DETAIL_Y + shift - 12.),
            ("d_frame", DETAIL_Y + shift),
            ("d_icon", DETAIL_Y + shift + 1.),
            ("d_name", DETAIL_Y + shift - 2.),
            ("d_cost", DETAIL_Y + shift + 30.),
            ("d_tags", DETAIL_Y + shift + TAGS_DY),
        ] {
            self.props(ctx, node, format!("y: {y:.0}px;"));
        }
        self.render_parts(ctx, view, hud, &frame, focus, cursor);
        // The focused item's name is already shown in the detail heading.
        let key = view.cat[focus].key.clone();
        let name = self.name(ctx, hud, &key);
        self.render_buy(ctx, view, focus, &chosen, branched, cursor);
        // Detail: the focused item's price, tags, stats and effect.
        self.icon(ctx, "d_icon", hud, Some(&key));
        self.text(ctx, "d_name", &name);
        self.render_cost_and_tags(ctx, view, focus);
        self.render_description(ctx, key, shift, cursor, notches);
    }

    /// Hover tooltip next to the cursor while it stays over an item
    /// (enters over 117 ms, disappears in one frame).
    pub(super) fn render_tip(
        &mut self,
        ctx: &mut StableClient<'_>,
        view: &shop::View,
        hud: &HudUi,
        item: Option<usize>,
        cursor: Option<(f32, f32)>,
        // Band and card lines (`tip_note`): a price line, notes above the text.
        note: Option<(Option<String>, String)>,
    ) {
        let (Some(item), Some((cx, cy))) = (item, cursor) else {
            self.tip = None;
            self.visible(ctx, "tip", false);
            return;
        };
        if self.tip.is_none_or(|(old, _)| old != item) {
            self.tip = Some((item, Instant::now()));
        }
        let key = view.cat[item].key.clone();
        let name = self.name(ctx, hud, &key);
        let mut body = self.bodies.get(&key).cloned().unwrap_or_default();
        let (price_note, notes) = note.unwrap_or_default();
        if !notes.is_empty() {
            body = format!("{notes}\n\n{body}").trim_end().to_owned();
        }
        let (text, lines) = Self::clip(&body, TIP_W as f32 - 32., 14);
        let height = if body.is_empty() {
            80.
        } else {
            94. + lines as f32 * LINE_H
        };
        // Below-right of the pointer, flipped to stay on screen.
        let mut x = cx + 18.;
        let mut y = cy + 22.;
        if x + TIP_W as f32 > 1910. {
            x = cx - 18. - TIP_W as f32;
        }
        if y + height > 1070. {
            y = (cy - 12. - height).max(10.);
        }
        let fade = self.tip.map_or(1., |(_, at)| {
            hud_motion::easing((at.elapsed().as_secs_f32() / 0.117).min(1.), true)
        });
        let alpha = (217. * fade).round() as u8;
        self.props(
            ctx,
            "tip",
            format!(
                "visible: true; x: {:.0}px; y: {:.0}px; height: {height:.0}px; color: #~1e1e1d{alpha:02x};",
                x - WINDOW.0,
                y - WINDOW.1
            ),
        );
        self.icon(ctx, "tip.art", hud, Some(&key));
        self.text(ctx, "tip.title", &name);
        let price = match self.remaining(view, item) {
            _ if price_note.is_some() => price_note.unwrap_or_default(),
            Some(t) if !view.live.owned.contains(&item) => format!(
                "<#{}>{}<>",
                if view.live.gold >= t {
                    "fdee00ff"
                } else {
                    "ff642eff"
                },
                number(t)
            ),
            _ if view.live.owned.contains(&item) => tr("Owned").to_owned(),
            _ => number(view.cat[item].price),
        };
        self.text(ctx, "tip.price", &price);
        self.visible(ctx, "tip.rule", !body.is_empty());
        self.props(
            ctx,
            "tip.body",
            format!("height: {:.0}px;", lines as f32 * LINE_H + 4.),
        );
        self.text(ctx, "tip.body", &text);
    }
}
