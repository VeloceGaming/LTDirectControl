//! Tests for `shop_ui.rs`.
use super::*;
#[test]
fn every_stat_filter_has_an_icon() {
    assert_eq!(STAT_ICONS.len(), STAT_FILTERS.len());
}

#[test]
fn every_stat_filter_is_in_one_group() {
    let mut all: Vec<usize> = FILTER_GROUPS
        .iter()
        .flat_map(|g| g.iter().copied())
        .collect();
    all.sort_unstable();
    assert_eq!(all, (0..STAT_FILTERS.len()).collect::<Vec<_>>());
    assert_eq!(FILTERS, 1 + STAT_FILTERS.len());
}

#[test]
fn effect_text_gives_filters_from_its_first_plain_paragraph_only() {
    let icon = |tag: &str| format!("<i#asset/base/ui/banpick/champion_stat_icon:{tag}>");
    let pen = icon("armor_pen_0");
    // The Riot pack's Voltaic Cyclosword, in English and in Japanese
    // (where the line starts with its number's colour).
    let en = format!(
        "\nGain <#ffdd8eff>12 {pen} Lethality<>.\n\n<#ff7a3eff>Energized<>: Moving charges it."
    );
    assert_eq!(passive_filters(&en), vec![10]);
    let ja = format!("\n<#ffdd8eff>12の{pen} 脅威<>を得る。\n\n<#ff7a3eff>エネルギー充填<>: 移動");
    assert_eq!(passive_filters(&ja), vec![10]);
    // A named passive that mentions a stat is not a stat the item gives.
    let named = format!(
        "<#ff7a3eff>Cleave<>: Deals damage equal to 3% of your {} Health.",
        icon("hp_0")
    );
    assert!(passive_filters(&named).is_empty());
    let full_width = format!("<#ff7a3eff>冰冷<>：自身{}最大生命值3%", icon("hp_0"));
    assert!(passive_filters(&full_width).is_empty());
    // Later paragraphs never count; omnivamp counts as Life Steal.
    let later = format!(
        "Gain <#ffdd8eff>8% {} Omnivamp<>.\n\nGain 5 {pen}.",
        icon("vamp_0")
    );
    assert_eq!(passive_filters(&later), vec![5]);
    assert!(passive_filters("").is_empty());
    assert!(passive_filters("Basic attacks slow.").is_empty());
}

#[test]
fn description_scroll_reaches_the_end_clamps_and_resets_for_a_new_item() {
    let body = (0..20)
        .map(|i| format!("Line {i}"))
        .collect::<Vec<_>>()
        .join("\n");
    let mut description = Description::default();
    description.prepare("trinity", &body, LINE_H * 7. + 5.);
    assert_eq!(
        description.text(),
        "Line 0\nLine 1\nLine 2\nLine 3\nLine 4\nLine 5\nLine 6"
    );
    description.scroll(-1);
    assert_eq!(description.first, 3);
    description.scroll(i32::MIN);
    assert_eq!(description.first, 13);
    assert!(description.text().ends_with("Line 19"));
    assert!(!description.text().contains('…'));
    description.prepare("trinity", &body, LINE_H * 10.);
    assert_eq!(description.first, 10);
    description.prepare("other_item", &body, LINE_H * 7.);
    assert_eq!(description.first, 0);
    description.scroll(i32::MAX);
    assert_eq!(description.first, 0);
    description.prepare("other_item", "Short text", LINE_H * 7.);
    assert_eq!(description.max(), 0);
    description.scroll(-10);
    assert_eq!(description.text(), "Short text");
}

#[test]
fn description_scroll_preserves_multiline_colors_icons_and_blank_lines() {
    let body = "Stats\n\n<#ff642eff>Spellblade: colorful effect\n<i#asset/base/ui/banpick/champion_stat_icon:hp_0> 彩色效果\nlast colored line<>\nNormal text";
    let mut description = Description::default();
    description.prepare("colored", body, LINE_H * 2.);
    assert_eq!(description.text(), "Stats\n");
    description.scroll(-1);
    assert_eq!(description.text(), "<#ff642eff><i#asset/base/ui/banpick/champion_stat_icon:hp_0> 彩色效果<>\n<#ff642eff>last colored line<>");
    description.scroll(-1);
    assert_eq!(
        description.text(),
        "<#ff642eff>last colored line<>\nNormal text"
    );
    let long = format!("<#ff642eff>{}<>", "物理傷害增加".repeat(50));
    description.prepare("wrapped", &long, LINE_H * 2.);
    description.scroll(i32::MIN);
    assert!(description.text().starts_with("<#ff642eff>"));
    assert!(description.text().ends_with("<>"));
    let recovered = description
        .lines
        .iter()
        .map(|s| crate::tooltips::plain(s))
        .collect::<String>();
    assert_eq!(recovered, crate::tooltips::plain(&long));
}

fn item(key: &str, tier: usize, price: usize, stats: &[&str]) -> shop::Item {
    shop::Item {
        key: key.into(),
        tier,
        price,
        category: String::new(),
        icon: String::new(),
        stats: stats.iter().map(|s| s.to_string()).collect(),
        next: Vec::new(),
        enabled: true,
    }
}

#[test]
fn grid_groups_by_level_and_never_exceeds_the_pools() {
    let cat: Vec<_> = (0..265)
        .map(|i| {
            item(
                &format!("i{i}"),
                i % 5,
                250 + i,
                [
                    &["attack", "crit_chance"][..],
                    &["hp"],
                    &["magic_power", "hp"],
                ][i % 3],
            )
        })
        .collect();
    let (entries, height) = layout(&cat, &[]);
    assert_eq!(
        entries
            .iter()
            .filter(|(e, _, _)| matches!(e, Entry::Head(_)))
            .count(),
        5
    );
    assert_eq!(
        entries
            .iter()
            .filter(|(e, _, _)| matches!(e, Entry::Tile(_)))
            .count(),
        265
    );
    for scroll in (0..=max_scroll(height) as usize).step_by(7) {
        let visible = entries.iter().filter(|(e, _, top)| {
            let h = if matches!(e, Entry::Head(_)) {
                HEAD_H
            } else {
                TILE_H
            };
            let y = VIEW_TOP + top - scroll as f32;
            y + h > VIEW_TOP && y < VIEW_BOTTOM
        });
        let (heads, tiles) = visible.fold((0, 0), |(h, t), (e, _, _)| match e {
            Entry::Head(_) => (h + 1, t),
            Entry::Tile(_) => (h, t + 1),
        });
        assert!(
            heads <= HEADS && tiles <= TILES,
            "scroll {scroll}: {heads} heads {tiles} tiles"
        );
    }
    // Ticked filters combine: Health alone keeps two thirds, Health + AP one third.
    let tiles = |active: &[usize]| {
        layout(&cat, active)
            .0
            .iter()
            .filter(|(e, _, _)| matches!(e, Entry::Tile(_)))
            .count()
    };
    let health = STAT_FILTERS.iter().position(|f| f.0 == "Health").unwrap();
    let ap = STAT_FILTERS
        .iter()
        .position(|f| f.0 == "Ability Power")
        .unwrap();
    let crit = STAT_FILTERS
        .iter()
        .position(|f| f.0 == "Critical Strike")
        .unwrap();
    assert_eq!(tiles(&[health]), 176);
    assert_eq!(tiles(&[health, ap]), 88);
    assert_eq!(tiles(&[crit]), 89);
    assert_eq!(tiles(&[crit, ap]), 0);
}

#[test]
fn prices_are_what_you_still_need_from_what_you_own() {
    let prices = [250, 500, 750, 875, 1000];
    let cat: Vec<_> = prices
        .iter()
        .enumerate()
        .map(|(tier, p)| shop::Item {
            key: format!("l{}", tier + 1),
            tier,
            price: *p,
            category: String::new(),
            icon: String::new(),
            stats: Vec::new(),
            next: if tier < 4 { vec![tier + 1] } else { Vec::new() },
            enabled: true,
        })
        .collect();
    let view = |owned: Vec<usize>| shop::View {
        cat: Arc::new(cat.clone()),
        live: shop::Live {
            owned,
            build: vec![4, 4, 4, 4],
            gold: 900,
            capacity: 4,
        },
        queue: Vec::new(),
        orders: Vec::new(),
        manual: true,
        in_base: true,
        capacity: 4,
        planned: true,
    };
    assert_eq!(ShopUi::default().remaining(&view(vec![]), 4), Some(3375));
    assert_eq!(ShopUi::default().remaining(&view(vec![1]), 4), Some(2625));
    // Tree parts use the same price: their whole chain from what you own.
    assert_eq!(ShopUi::default().remaining(&view(vec![]), 1), Some(750));
    assert_eq!(ShopUi::default().remaining(&view(vec![]), 2), Some(1500));
    assert_eq!(ShopUi::default().remaining(&view(vec![0]), 2), Some(1250));
    // Nothing is blocked: another copy of an owned item costs its whole chain.
    assert_eq!(ShopUi::default().remaining(&view(vec![4]), 4), Some(3375));
}

#[test]
fn export_window_template() {
    let t = template();
    assert!(!t.contains("\\n"));
    assert_eq!(t.matches('{').count(), t.matches('}').count());
    if let Ok(dir) = std::env::var("LT_HUD_EXPORT_DIR") {
        std::fs::write(std::path::Path::new(&dir).join("shop.ui"), &t).unwrap();
    }
    assert_eq!(number(1234567), "1,234,567");
    assert!(t.contains("line_height: 23;"));
}

fn recipe_view(cat: Vec<shop::Item>, owned: Vec<usize>) -> shop::View {
    shop::View {
        cat: Arc::new(cat),
        live: shop::Live {
            owned,
            build: Vec::new(),
            gold: 3000,
            capacity: 4,
        },
        queue: Vec::new(),
        orders: Vec::new(),
        manual: true,
        in_base: true,
        capacity: 4,
        planned: true,
    }
}

#[test]
fn recipe_browsing_keeps_the_entered_branch_even_on_another_page() {
    let mut cat: Vec<_> = (0..5)
        .map(|i| {
            item(
                &format!("i{i}"),
                if i == 0 { 0 } else { i.min(2) },
                250,
                &[],
            )
        })
        .collect();
    cat[0].next = vec![1];
    cat[1].next = vec![2, 3, 4];
    for part in &mut cat[2..5] {
        part.next = vec![5];
    }
    cat[4].price = 800;
    cat.push(item("final", 3, 750, &[]));
    let mut view = recipe_view(cat, Vec::new());
    let mut browser = RecipeBrowser::default();
    browser.prepare(&view, 4, None);
    browser.follow(4, 5);
    let auto = browser.prepare(&view, 5, None);
    assert_eq!(auto, vec![0, 1, 2, 5]);
    assert_eq!(browser.auto, Some(0));
    assert_eq!(browser.page, 1);
    assert_eq!(browser.paths, vec![vec![0, 1, 4, 5]]);
    assert_eq!(browser.browsed, vec![0, 1, 4, 5]);
    // Purchasing the intermediate part changes the buyer, not the tree.
    view.live.owned = vec![4];
    browser.prepare(&view, 5, None);
    assert_eq!(browser.auto, Some(2));
    assert_eq!(browser.page, 1);
    assert_eq!(browser.paths, vec![vec![0, 1, 4, 5]]);
    // Full inventory with no matching component still shows every path.
    view.live.owned = vec![5; 4];
    browser.prepare(&view, 5, None);
    assert_eq!(browser.auto, None);
    assert_eq!(browser.total(), 3);
    assert_eq!(browser.paths, vec![vec![0, 1, 4, 5]]);
    // Previous page and automatic-route navigation use stable path indices.
    browser.page = 0;
    browser.prepare(&view, 5, None);
    assert_eq!(browser.paths, vec![vec![0, 1, 2, 5], vec![0, 1, 3, 5]]);
}

#[test]
fn recipe_component_pages_include_the_base_and_the_end_of_long_chains() {
    let mut cat: Vec<_> = (0..9).map(|i| item(&format!("i{i}"), i, 1, &[])).collect();
    for (i, part) in cat.iter_mut().enumerate().take(8) {
        part.next = vec![i + 1];
    }
    let view = recipe_view(cat, vec![7]);
    let mut browser = RecipeBrowser::default();
    browser.prepare(&view, 8, None);
    assert_eq!(
        browser.cells(),
        vec![Some(0), Some(1), Some(2), Some(3), Some(4), Some(5)]
    );
    browser.column = 1;
    browser.prepare(&view, 8, None);
    assert_eq!(
        browser.cells(),
        vec![Some(6), Some(7), Some(8), None, None, None]
    );
    assert_eq!(browser.max_column(), 1);
    // New root/catalogue cannot retain an out-of-bounds page or column.
    browser.prepare(&view, 0, None);
    assert_eq!(browser.column, 0);
    assert_eq!(browser.page, 0);
    assert_eq!(browser.cells()[0], Some(0));

    // Alternate rows reserve one tile's space for the path button, but
    // keep six event slots per row and carry every component to page two.
    let mut cat: Vec<_> = (0..7).map(|i| item(&format!("b{i}"), i, 1, &[])).collect();
    cat[1].tier = 0;
    cat[0].next = vec![2];
    cat[1].next = vec![2];
    for (i, part) in cat.iter_mut().enumerate().take(6).skip(2) {
        part.next = vec![i + 1];
    }
    let view = recipe_view(cat, vec![]);
    browser.prepare(&view, 6, None);
    assert_eq!(browser.columns(), 5);
    assert_eq!(
        browser.cells(),
        vec![
            Some(0),
            Some(2),
            Some(3),
            Some(4),
            Some(5),
            None,
            Some(1),
            Some(2),
            Some(3),
            Some(4),
            Some(5),
            None
        ]
    );
    browser.column = 1;
    browser.prepare(&view, 6, None);
    assert_eq!(
        browser.cells(),
        vec![
            Some(6),
            None,
            None,
            None,
            None,
            None,
            Some(6),
            None,
            None,
            None,
            None,
            None
        ]
    );
    assert_eq!(browser.max_column(), 1);
}

fn price_branches() -> Vec<shop::Item> {
    let mut cat = vec![
        item("base_a", 0, 250, &[]),
        item("base_b", 0, 250, &[]),
        item("middle", 1, 650, &[]),
        item("final", 2, 750, &[]),
    ];
    cat[0].next = vec![2];
    cat[1].next = vec![2];
    cat[2].next = vec![3];
    cat
}

#[test]
fn recipe_prices_are_cumulative_along_each_branch_and_credit_owned_parts() {
    let mut view = recipe_view(price_branches(), vec![]);
    let path = [0, 2, 3];
    let costs = |view: &shop::View| {
        (1..=path.len())
            .map(|n| recipe_cost(view, &path[..n]).0)
            .collect::<Vec<_>>()
    };
    assert_eq!(costs(&view), vec![250, 900, 1650]);
    view.live.owned = vec![0];
    assert_eq!(costs(&view), vec![250, 650, 1400]);
    view.live.owned = vec![2];
    assert_eq!(recipe_cost(&view, &path), (750, true));
    // A competing branch's cheaper cost must not leak into this row.
    let mut cat = price_branches();
    cat[1].price = 100;
    let view = recipe_view(cat, vec![]);
    assert_eq!(ShopUi::default().remaining(&view, 3), Some(1500));
    assert_eq!(recipe_cost(&view, &path).0, 1650);
    assert_eq!(recipe_cost(&view, &[1, 2, 3]).0, 1500);
    // Full inventory blocks purchase, but the displayed cost stays cumulative.
    let mut full = view;
    full.live.owned = vec![3; 4];
    assert_eq!(recipe_cost(&full, &path), (1650, false));
}

#[test]
fn route_preferences_change_new_offers_without_mutating_queued_orders() {
    let mut cat = price_branches();
    cat[1].price = 100;
    let view = recipe_view(cat, vec![]);
    let mut ui = ShopUi::default();
    ui.pick(Some(3));
    assert_eq!(ui.remaining(&view, 3), Some(1500));
    ui.choices.insert(3, vec![0, 2, 3]);
    assert_eq!(ui.remaining(&view, 3), Some(1650));
    assert_eq!(ui.remaining(&view, 2), Some(900));
    let mut order = shop::new_order(&view.live, 3);
    order.path = ui.chosen_path(3);
    ui.pick(Some(1));
    assert_eq!(ui.chosen_path(3), Some(vec![0, 2, 3]));
    ui.choices.remove(&3);
    assert_eq!(ui.remaining(&view, 3), Some(1500));
    assert_eq!(order.path, Some(vec![0, 2, 3]));
    assert_eq!(
        shop::order_costs(&view.cat, &view.live, &[order]),
        vec![Some(1650)]
    );
}

#[test]
fn every_vanilla_item_keeps_the_compact_linear_display_and_original_buyer() {
    let Some(meta) = crate::test_support::vanilla_items() else {
        return;
    };
    // The asset also has a `mod_items` list, not an item definition.
    let mut keys: Vec<_> = meta
        .iter()
        .filter(|(_, value)| value.is_object())
        .map(|(key, _)| key.clone())
        .collect();
    keys.sort();
    let cat = shop::catalogue(&keys, &meta).unwrap();
    assert_eq!(cat.len(), 30);
    assert_eq!(cat.iter().filter(|i| i.tier == 0).count(), 6);
    assert_eq!(cat.iter().filter(|i| i.next.is_empty()).count(), 6);
    let view = recipe_view(cat, vec![]);
    let mut browser = RecipeBrowser::default();
    for target in 0..view.cat.len() {
        let route = browser.prepare(&view, target, None);
        assert_eq!(browser.total(), 1, "{}", view.cat[target].key);
        assert!(!browser.branched());
        assert!(!browser.detailed());
        assert_eq!(browser.buy_y(), BUY_Y);
        assert_eq!(browser.item_y(0), RECIPE_Y);
        assert!(browser.paths[0].len() <= RECIPE_COLS);
        assert_eq!(route, browser.paths[0]);
        let order = shop::new_order(&view.live, target);
        assert_eq!(order.path, None);
        assert_eq!(
            offer(&view, target),
            offer_path(&view, target, Some(&route))
        );
        for &part in &route[..route.len() - 1] {
            let mut owned = view.clone();
            owned.live.owned = vec![part];
            assert_eq!(
                offer(&owned, target),
                offer_path(&owned, target, Some(&route))
            );
        }
    }
}
