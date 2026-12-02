//! The HUD's item tiles: icons, texts, the inventory layout and hovering a
//! tile.
use super::*;
/// [`HudUi::tile_hover`] for a root rectangle: the tile's design position
/// scaled to the root.
pub(super) fn tile_hover_in(
    root: Option<(f32, f32, f32, f32)>,
    tile: Tile,
    inventory_count: Option<usize>,
    cursor: Option<(f32, f32)>,
) -> bool {
    let Some(point) = cursor else { return false };
    let Some((x, y, w, h)) = root else {
        return false;
    };
    let (left, top, size) = match tile {
        Tile::Skill(i) => (
            (SKILL_X + i * SKILL_STEP) as f32,
            SKILL_Y as f32,
            SKILL_SIZE as f32,
        ),
        Tile::Next => {
            let columns = crate::hud_draw::item_columns(inventory_count.unwrap_or(0));
            let (x, y) = crate::hud_draw::next_tile(columns);
            (x, y, crate::hud_draw::RING)
        }
        Tile::Item(i) => {
            let count = inventory_count.unwrap_or(0);
            if i >= count {
                return false;
            }
            let (x, y) = crate::hud_draw::item_slot(count, i);
            (x, y, ITEM_SIZE as f32)
        }
    };
    Rect {
        x: x + left * w / WIDTH as f32,
        y: y + top * h / HEIGHT as f32,
        w: size * w / WIDTH as f32,
        h: size * h / HEIGHT as f32,
    }
    .contains(point)
}
/// An inventory tile's container and icon (its box is drawn, `hud_draw.rs`).
pub(super) fn inventory_tile(i: usize) -> String {
    format!("item{i}:empty {{ x: 0px; y: 100px; width: 36px; height: 36px; z: 1001; visible: false; ignore_event: true; #icon:image {{ x: 2px; y: 2px; width: 32px; height: 32px; z: 1003; sample_linear: false; ignore_event: true; visible: false; }} }}\n")
}

impl HudUi {
    pub(super) fn item_spec(&self, key: &str) -> Option<&serde_json::Value> {
        self.live_items.get(key).or_else(|| item(key))
    }
    /// Localized item text, as the strip's item tooltip shows it: title line,
    /// stat lines and the item's effect (with inline stat icons).
    pub(crate) fn item_text(&self, ctx: &StableClient<'_>, key: &str) -> String {
        crate::tooltips::item(ctx, key, self.item_spec(key))
    }
    /// An item's effect text as written (`tooltips::item_option`).
    pub(crate) fn item_option(&self, ctx: &StableClient<'_>, key: &str) -> Option<String> {
        crate::tooltips::item_option(ctx, key, self.item_spec(key))
    }
    pub(crate) fn item_icon(&self, key: &str) -> Option<Icon> {
        self.item_spec(key)
            .and_then(hud_icons::item_icon)
            .or_else(|| {
                self.custom_icons
                    .as_ref()
                    .filter(|c| c.item_tags.contains(key))
                    .map(|_| Icon {
                        source: "asset/base/aseprite_resources/ingame/item_icons_18x18".into(),
                        tag: Some(key.into()),
                    })
            })
    }
    /// An image tile's icon: the sheet or PNG node shows it, the other is
    /// hidden. All image children are built with the HUD once; no
    /// remove/spawn here. An icon already shown is not checked again until
    /// one of its nodes is written by something else.
    pub(super) fn icon(
        &mut self,
        ctx: &mut StableClient<'_>,
        nodes: (NodeId, Option<NodeId>),
        icon: Option<Icon>,
        log: &Logger,
    ) {
        let (icon_node, png_node) = nodes;
        let versions = [
            self.cache.version(icon_node),
            png_node.map_or(0, |n| self.cache.version(n)),
        ];
        let env = crate::ui_writes::environment();
        if self
            .icons_shown
            .iter()
            .any(|(n, i, v, e)| *n == icon_node && *i == icon && *v == versions && *e == env)
        {
            return;
        }
        let skill = png_node.is_some();
        let mut all = true;
        for (node, properties) in icon_updates(icon.as_ref(), skill) {
            let id = if node == "png" {
                png_node.unwrap_or(icon_node)
            } else {
                icon_node
            };
            let path = self.cache.path(id).to_owned();
            if self.cache.unchanged(&path, &properties) {
                continue;
            }
            let applied = self.pid(ctx, id, &properties, log);
            all &= applied;
            log.write(&format!(
                "PLAYER HUD stable image node={} applied={applied} exists={} rect={:?} source={properties}",
                path.strip_prefix(PATH).and_then(|n| n.strip_prefix('.')).unwrap_or(&path),
                ctx.ui_exists(&path),
                ctx.ui_node_rect(&path)
            ));
        }
        self.icons_shown.retain(|(n, ..)| *n != icon_node);
        if all {
            let versions = [
                self.cache.version(icon_node),
                png_node.map_or(0, |n| self.cache.version(n)),
            ];
            self.icons_shown.push((icon_node, icon, versions, env));
        }
    }
    pub(super) fn inventory_layout(
        &mut self,
        ctx: &mut StableClient<'_>,
        nodes: &mut Nodes,
        count: usize,
        identity: Option<(MatchKey, usize)>,
        log: &Logger,
    ) {
        for i in self.allocated_slots..count {
            if !ctx.ui_spawn_source(
                PATH,
                &crate::ui_theme::themed(&crate::hud_style::fonts(inventory_tile(i))),
            ) {
                log.write(&format!("INVENTORY slot spawn rejected index={i}"));
                break;
            }
            self.allocated_slots = i + 1;
            self.view.grow_items(i + 1);
        }
        nodes.grow_items(&mut self.cache, self.allocated_slots.max(count));
        self.view.grow_items(self.allocated_slots.max(count));
        for i in 0..self.allocated_slots {
            let visible = i < count && self.playing;
            let (x, y) = if visible {
                let (x, y) = crate::hud_draw::item_slot(count, i);
                (x as isize, y as isize)
            } else {
                (0, 0)
            };
            let tile = &mut self.view.items[i];
            tile.shown = visible;
            if visible {
                (tile.x, tile.y) = (x as f32, y as f32);
            }
            self.pk(
                ctx,
                nodes.items[i].root,
                S1,
                (visible, x, y),
                |(visible, x, y)| {
                    if visible {
                        format!("visible: true; x: {x}px; y: {y}px;")
                    } else {
                        "visible: false;".into()
                    }
                },
                log,
            );
        }
        self.inventory_count = Some(count);
        // The purchase column follows the item columns (`purchase_motion`).
        self.view.columns = crate::hud_draw::item_columns(count);
        if let Some(identity) = identity {
            if self.inventory_report != Some((identity, count)) {
                log.write(&format!("INVENTORY HUD identity={identity:?} slots={count}; native target vector/owned lower bound"));
                self.inventory_report = Some((identity, count));
            }
        }
    }
    /// One inventory tile (or the next purchase, `PURCHASE`): hover, press,
    /// a new item's edge and fade-in.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn item_tile(
        &mut self,
        ctx: &mut StableClient<'_>,
        n: &Nodes,
        i: usize,
        s: &Snapshot,
        cursor: Option<(f32, f32)>,
        pressed: bool,
        log: &Logger,
    ) {
        let purchase = i == crate::inventory::PURCHASE;
        let (tile, t) = if purchase {
            (Tile::Next, &n.next)
        } else {
            (Tile::Item(i), &n.items[i])
        };
        let hover = self.tile_hover(tile, cursor);
        let h = self.motion.tonal(&t.hover_key, f32::from(hover), 0.1);
        let press = self
            .motion
            .tonal(&t.press_key, f32::from(hover && pressed), 0.083);
        // Inventory rest positions are owned by inventory_layout.
        let back = crate::hud_motion::color_rgba(
            // Filled: background + 5; empty: + 13.
            if s.items.get(i).is_some() || purchase {
                crate::ui_theme::shade_rgba(5, 0xff)
            } else {
                crate::hud_look::EMPTY_TILE
            },
            crate::ui_theme::tone(0x3a3837ff),
            (h - press * 0.25).clamp(0., 1.),
        );
        if purchase {
            self.view.column.background = back;
        } else {
            self.view.items[i].background = back;
        }
        if !purchase {
            // motion: B5 (restore the 1.3.2 border write)
            let item = s.items.get(i).map(String::as_str);
            let (b5_alpha, b5_edge) = pass::b5_item_bought(&mut self.pass, i, item);
            let border = crate::hud_motion::color_rgba(crate::hud_look::INK, 0xffffffff, h);
            self.view.items[i].border = crate::hud_motion::color_rgba(border, 0xfdee00ff, b5_edge);
            // motion: C2, B5
            let brightness = pass::c2_item_press(&self.pass, press);
            self.pk(
                ctx,
                t.icon,
                S1,
                (brightness, b5_alpha),
                |(b, a)| pass::icon_tint(b, a),
                log,
            );
        } else {
            // The target's icon: full, 38 % while blocked (1.7.11-dev7).
            let opacity = if self.view.column.blocked { 97. } else { 255. };
            // motion: B5 (restore `opacity` as before)
            let b5 = pass::b5_next_item(
                &mut self.pass,
                self.purchase_icon.as_ref().map(|i| i.source.as_str()),
            );
            let opacity = (opacity * b5).round() as u8;
            self.pk(
                ctx,
                t.icon,
                S1,
                (opacity,),
                |(opacity,)| format!("color: #ffffff{opacity:02x};"),
                log,
            );
        }
    }
}
