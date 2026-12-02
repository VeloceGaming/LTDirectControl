//! Reading what a skill does: the game's effect data, the Workshop champions'
//! files, the player's overrides and the preview table, turned into a skill's
//! Geometry.
use super::*;
/// The game's own data-defined base champions (`asset/base/setting/<id>`,
/// `data_champion`; 8 on 0.6.4), read from the installed bundle so they
/// follow game updates (the author, 2026-10-20, stage 2). Empty when the
/// bundle cannot be read. The same pass hands the bundle's balance patch
/// rules (`patch_setting`) to `patch_fields`.
#[cfg_attr(not(feature = "research"), allow(unused_variables))]
pub(super) fn bundle_champions(log: &Logger) -> Vec<(String, Value)> {
    let Some(bundle) = crate::game_bundle::installed() else {
        return Vec::new();
    };
    let mut champions = Vec::new();
    for (path, bytes) in crate::game_bundle::files(&bundle, |extension, path| {
        (extension == "data_champion"
            || (cfg!(feature = "research") && extension == "patch_setting"))
            && path.starts_with("asset/base/")
    }) {
        let Ok(value) = serde_json::from_slice::<Value>(&bytes) else {
            continue;
        };
        if path.ends_with("/patch_setting") {
            #[cfg(feature = "research")]
            crate::patch_fields::set_rules(&value, log);
        } else if let Some(id) = value.get("id").and_then(Value::as_str) {
            champions.push((id.to_owned(), value));
        }
    }
    champions
}
pub fn initialize(log: &Logger, game: &str) {
    let mut shapes = HashMap::new();
    let mut base = bundle_champions(log);
    let source = if base.is_empty() {
        // The copy taken by `tools/read_preview_assets.py` at build time.
        let baked: Value = serde_json::from_str(include_str!("../preview_assets.json"))
            .expect("preview declarations");
        base = baked
            .as_object()
            .expect("preview map")
            .iter()
            .map(|(name, value)| (name.clone(), value.clone()))
            .collect();
        "built-in copy (bundle unreadable)"
    } else {
        "game bundle"
    };
    base.sort_by(|a, b| a.0.cmp(&b.0));
    for (name, value) in base {
        let geometry = skills(&value);
        log.write(&format!(
            "PREVIEW BASE champion={name} source={source} Q={} W={} R={}",
            geometry[0].summary(),
            geometry[1].summary(),
            geometry[2].summary()
        ));
        shapes.insert(name, geometry);
    }
    // One line per enabled mod champion: what its file gives each skill
    // (checking coverage needs no description from the player).
    let mut files: Vec<_> = hud_icons::enabled_assets()
        .descriptions
        .into_iter()
        .collect();
    files.sort_by(|a, b| a.0.cmp(&b.0));
    for (name, value) in files {
        let geometry = skills(&value);
        log.write(&format!(
            "PREVIEW FILE champion={name} Q={} W={} R={}",
            geometry[0].summary(),
            geometry[1].summary(),
            geometry[2].summary()
        ));
        shapes.insert(name, geometry);
    }
    let count = shapes
        .values()
        .flatten()
        .filter(|s| !s.footprints.is_empty())
        .count();
    log.write(&format!("PREVIEW declared_slots={count}; runtime effect geometry preferred; input and footprint independent"));
    // What the files gave, for the preview viewer (champions no match has
    // recorded show what the game draws).
    if let Some(root) = log.directory() {
        let path = root.join("file-shapes.json");
        if let Err(error) = crate::shape_json::write_file_shapes(&path, game, &shapes) {
            log.write(&format!("PREVIEW FILE SHAPES not written ({error})"));
        }
    }
    let _ = SHAPES.set(shapes);
    let (champions, skills) = crate::preview_table::counts();
    log.write(&format!(
        "PREVIEW TABLE champions={champions} skills={skills}; sizes from the game's numbers by name"
    ));
    let _ = OVERRIDES.set(load_overrides(log));
}
pub(super) fn load_overrides(log: &Logger) -> HashMap<(String, usize), Geometry> {
    let path = std::env::var_os("LOCALAPPDATA").map(|root| {
        std::path::PathBuf::from(root)
            .join("LTDirectControl")
            .join("skill-overrides.json")
    });
    let Some(value) = path
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
    else {
        return HashMap::new();
    };
    let mut out = HashMap::new();
    let mut custom = HashMap::new();
    let (mut refused, mut shipped) = (0, 0);
    for (key, entry) in value
        .get("skills")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        let skill = key.rsplit_once(' ').and_then(|(champion, slot)| {
            let slot = ["Q", "W", "R"].iter().position(|s| *s == slot)?;
            Some((champion.to_owned(), slot))
        });
        // A custom preview (pieces with their size sources) goes through
        // the shipped table's path, so its sizes follow the game's numbers
        // like the table's; the author's file wins over the table.
        if entry.get("type").and_then(Value::as_str) == Some("custom") {
            match (skill, entry.get("pieces").filter(|p| p.is_array())) {
                (Some(k), Some(pieces)) => {
                    custom.insert(k, pieces.clone());
                }
                _ => refused += 1,
            }
            continue;
        }
        // The shipped table holds this assignment with sizes that follow
        // the game's numbers: that copy is used (the author's own file).
        if let Some((champion, slot)) = &skill {
            if crate::preview_table::ships_assignment(champion, *slot, entry) {
                shipped += 1;
                continue;
            }
        }
        match skill.and_then(|k| Some((k, assigned(entry)?))) {
            Some((k, g)) => {
                out.insert(k, g);
            }
            None => refused += 1,
        }
    }
    log.write(&format!(
        "PREVIEW OVERRIDES skills={} custom={} refused={refused} shipped={shipped}",
        out.len(),
        custom.len()
    ));
    crate::preview_table::set_custom(custom);
    out
}
/// One assignment as a preview: a type and its values in world units.
pub fn assigned(v: &Value) -> Option<Geometry> {
    let n = |name: &str| {
        v.get(name)
            .and_then(Value::as_f64)
            .filter(|n| n.is_finite() && *n >= 0. && *n <= 10_000.)
            .map(|n| n as f32)
    };
    let allies = v.get("allies").and_then(Value::as_bool).unwrap_or(false);
    let mut g = Geometry::default();
    g.family("override");
    g.adds = v.get("add").and_then(Value::as_bool).unwrap_or(false);
    match v.get("type")?.as_str()? {
        "no_preview" => g.hidden = true,
        "unit_target" => {
            if let Some(radius) = n("area_radius").filter(|r| *r > 0.) {
                g.add_for(Shape::Circle { radius }, Placement::Aim, allies);
            }
        }
        "self_circle" => g.add_for(
            Shape::Circle {
                radius: n("radius")?,
            },
            Placement::Caster,
            allies,
        ),
        "aim_circle" => g.add_for(
            Shape::Circle {
                radius: n("radius")?,
            },
            Placement::Aim,
            allies,
        ),
        "aim_rectangle" => g.add_for(
            Shape::Rectangle {
                width: n("width")?,
                height: n("depth")?,
            },
            Placement::Aim,
            allies,
        ),
        "line" => g.add_for(
            Shape::Corridor {
                radius: n("width")? / 2.,
                length: n("length").unwrap_or(0.),
            },
            Placement::Caster,
            allies,
        ),
        "fan" => g.add_for(
            Shape::Spread {
                count: n("count")?.round().clamp(1., 16.) as usize,
                radius: n("width")? / 2.,
                length: n("length").unwrap_or(0.),
                degrees: n("spread")?.min(360.),
                rounded: false,
            },
            Placement::Caster,
            allies,
        ),
        "cone" => g.add_for(
            Shape::Cone {
                radius: n("radius")?,
                cosine: (n("angle")?.min(360.) / 2.).to_radians().cos(),
            },
            Placement::Caster,
            allies,
        ),
        "dash" => {
            let blink = v.get("blink").and_then(Value::as_bool).unwrap_or(false);
            let placement = match n("distance").filter(|d| *d > 0.) {
                Some(length) => Placement::End { length },
                None => Placement::Aim,
            };
            g.add(Shape::Movement { blink }, placement);
        }
        "jump_back" => g.add(
            Shape::Backstep {
                length: n("distance")?,
            },
            Placement::Caster,
        ),
        // A ring at the caster's attack range plus `extra` (Bombardier Q).
        "attack_reach" => g.add(Shape::Reach { extra: n("extra")? }, Placement::Caster),
        _ => return None,
    }
    Some(g)
}
/// The author's assignment for this champion's skill, if any.
pub fn assignment(name: Option<&str>, slot: usize) -> Option<Geometry> {
    OVERRIDES.get()?.get(&(name?.to_owned(), slot)).cloned()
}
/// The skill's preview with the author's assignment applied: a replacing
/// assignment wins over everything read (a deliberate correction); an
/// adding one is drawn on top of what `read` gives.
pub fn with_assignment(
    name: Option<&str>,
    slot: usize,
    read: impl FnOnce() -> Geometry,
) -> Geometry {
    combine(assignment(name, slot), read)
}
pub(super) fn combine(assigned: Option<Geometry>, read: impl FnOnce() -> Geometry) -> Geometry {
    match assigned {
        Some(a) if a.adds => {
            let mut g = read();
            for f in a.footprints {
                g.push(f.shape, f.placement, f.allies, f.projectile);
            }
            g.family("override");
            g.hidden |= a.hidden;
            g
        }
        Some(a) => a,
        None => read(),
    }
}
pub fn geometry(name: Option<&str>, slot: usize) -> Geometry {
    name.and_then(|n| SHAPES.get()?.get(n)?.get(slot).cloned())
        .unwrap_or_default()
}
/// Recognized runtime footprints are authoritative, even if sibling effects are
/// unresolved. A file declaration can fill an opaque tree, not replace live dimensions.
/// An assignment from the shipped table wins even when it draws nothing
/// ("no preview", or a unit target without an area).
pub fn resolve(native: Option<&Geometry>, declared: Geometry) -> Geometry {
    match native {
        Some(g) if !g.footprints.is_empty() || g.hidden => g.clone(),
        Some(g)
            if g.families
                .iter()
                .any(|f| f == crate::preview_table::ASSIGNMENT) =>
        {
            g.clone()
        }
        Some(g) if !declared.footprints.is_empty() => {
            let mut result = declared;
            for reason in &g.issues {
                result.issue(format!("runtime: {reason}"));
            }
            result
        }
        Some(g) => g.clone(),
        None => declared,
    }
}
/// What a preview shows of a skill that moves the caster, by the skill's
/// main purpose (the author, 2026-10-20, from League: Zac R shows no jump
/// path, Corki W shows its dash):
/// - cast on a unit: no path; the range and the target cue say it all;
/// - a dash that hits along its way: its corridor (kept: not a `Movement`);
/// - a dash that does nothing else: the path, since moving is the point;
/// - a dash that leaves areas (Candygel R's pools): the areas only.
///
/// A projectile beside a dash is not an area left behind: both stay.
pub fn main_purpose(mut geometry: Geometry, unit_target: bool) -> Geometry {
    if geometry.exact {
        return geometry;
    }
    let leaves_areas = geometry
        .footprints
        .iter()
        .any(|f| !f.projectile && !matches!(f.shape, Shape::Movement { .. }));
    if unit_target || leaves_areas {
        geometry
            .footprints
            .retain(|f| !matches!(f.shape, Shape::Movement { .. }));
    }
    geometry
}
pub(super) fn number(v: &Value, name: &str) -> Option<f32> {
    let n = v.get(name)?.as_f64()?;
    (n.is_finite() && n > 0. && n <= 1_000_000.).then_some(n as f32 / 1000.)
}
pub(super) fn scalar(v: &Value, name: &str) -> Option<f32> {
    let n = v.get(name)?.as_f64()?;
    (n.is_finite() && n.abs() <= 1_000_000.).then_some(n as f32 / 1000.)
}
pub(super) fn declared_shape(v: &Value) -> Option<Shape> {
    let shape = v.get("shape")?;
    if let Some(c) = shape.get("Circle") {
        return Some(Shape::Circle {
            radius: number(c, "radius")?,
        });
    }
    if let Some(r) = shape.get("Rect") {
        return Some(Shape::Rectangle {
            width: number(r, "width")?,
            height: number(r, "height")?,
        });
    }
    if let Some(c) = shape.get("DirDot") {
        let cosine = scalar(c, "range")?;
        if !(-1. ..=1.).contains(&cosine) {
            return None;
        }
        return Some(Shape::Cone {
            radius: number(c, "radius")?,
            cosine,
        });
    }
    if let Some(l) = shape.get("Line") {
        return Some(Shape::Segment {
            radius: number(l, "width")?,
            from: (scalar(l, "from_x")?, scalar(l, "from_y")?),
            to: (scalar(l, "to_x")?, scalar(l, "to_y")?),
        });
    }
    None
}
pub(super) fn skills(v: &Value) -> [Geometry; 3] {
    ["skill", "skill2", "ult"].map(|key| {
        let mut geometry = Geometry::default();
        let Some(spec) = v.get(key) else {
            return geometry;
        };
        let inherited = if spec.get("casting_type").and_then(Value::as_str) == Some("None") {
            Placement::Caster
        } else {
            Placement::Aim
        };
        if let Some(effect) = spec.get("effect") {
            collect(effect, inherited, &mut geometry, 0);
        }
        geometry
    })
}
pub(super) fn collect(v: &Value, inherited: Placement, out: &mut Geometry, depth: usize) {
    if depth > 12 || out.footprints.len() >= 8 {
        out.issue("declaration tree limit");
        return;
    }
    let Some(kind) = v.get("type").and_then(Value::as_str) else {
        out.issue("missing effect type");
        return;
    };
    out.family(kind);
    match kind {
        "Combine" => {
            if let Some(list) = v
                .get("effects")
                .and_then(Value::as_array)
                .filter(|s| s.len() <= 32)
            {
                collect_list(list, inherited, out, depth);
            } else {
                out.issue("invalid Combine children");
            }
        }
        "Delayed" | "Animated" | "Animation" | "WithSelf" => {
            let placement = if kind == "WithSelf" {
                Placement::Caster
            } else {
                inherited
            };
            if let Some(e) = v.get("effect") {
                collect(e, placement, out, depth + 1);
            } else if let Some(list) = v
                .get("effects")
                .and_then(Value::as_array)
                .filter(|s| s.len() <= 32)
            {
                collect_list(list, placement, out, depth);
            } else {
                out.issue(format!("unsupported {kind} wrapper"));
            }
        }
        "LinearProjectile" | "BackToCasterLinearProjectile" => {
            if let (Some(Shape::Circle { radius }), Some(length)) =
                (declared_shape(v), number(v, "range"))
            {
                out.add_projectile(Shape::Corridor { radius, length }, Placement::Caster);
            } else {
                out.issue("unsupported linear projectile shape");
            }
        }
        "RangeEffect" => {
            let placement = match v.get("apply_type") {
                Some(Value::String(s)) if s == "AroundCaster" => Some(Placement::Caster),
                Some(Value::String(s)) if s == "AroundTarget" => Some(Placement::Aim),
                Some(Value::Object(o)) => o
                    .get("Foward")
                    .or_else(|| o.get("Forward"))
                    .and_then(|v| scalar(v, "offset"))
                    .map(|offset| Placement::Forward { offset }),
                _ => None,
            };
            if let (Some(shape), Some(placement)) = (declared_shape(v), placement) {
                if matches!(shape, Shape::Cone { .. }) && placement == Placement::Caster {
                    out.issue("DirDot facing unresolved at caster center");
                } else {
                    out.add_for(shape, placement, declared_allies(v));
                }
            } else {
                out.issue("RangeEffect placement/shape unresolved");
            }
            // Applied descendants are effects on hit units, not additional primary footprints.
        }
        "RangeProjectile" | "RangePeriodProjectile" => {
            if let Some(shape) = declared_shape(v) {
                out.add_for(shape, inherited, declared_allies(v));
            } else {
                out.issue("range projectile shape unresolved");
            }
        }
        // A line hit from the caster toward the aim (Workshop examples:
        // abbie W, `width` 27000 and `length` 100000; bulldozer Q). Read
        // from the game's code (0.6.4 and 0.6.5, 1.5.2-dev1): `width` is
        // the hit's distance on each side of the line (the radius of the
        // game's segment shape), so the line is twice `width` wide. Before
        // 1.5.2-dev1 this guessed `width` was the full width. The game's
        // shape check also reaches `width` past both ends of the line, so it
        // has rounded ends by default (the author, 2026-10-23: Taliyah R).
        "LineRangeProjectile" => match (number(v, "width"), number(v, "length")) {
            (Some(radius), Some(length)) => out.add_for(
                Shape::Capsule { radius, length },
                Placement::Caster,
                declared_allies(v),
            ),
            _ => out.issue("LineRangeProjectile width/length missing"),
        },
        _ => collect_more(v, kind, inherited, out, depth),
    }
}
/// `collect`, continued: movers and lobs (with what happens where they
/// land), bouncing shots, buff variants, hand-written (`Native`) effects,
/// and the effects that have no area to draw.
fn collect_more(v: &Value, kind: &str, inherited: Placement, out: &mut Geometry, depth: usize) {
    match kind {
        // Movers end where the caster lands, so their `end_effects` drawn
        // "around the caster" belong at the aim. MoveToTarget dashes to the
        // target unit; RushTime and Rush charge toward the aim; RushMoveToBack
        // dashes to the target (its `applied_effects` hit that target only).
        "MoveTo" | "Teleport" | "MoveToTarget" | "Rush" | "RushTime" | "RushMoveToBack" => {
            out.add(
                Shape::Movement {
                    blink: kind == "Teleport",
                },
                Placement::Aim,
            );
            landed(v, out, depth);
        }
        // A lob that lands at the target; its `end_effects` happen there.
        // Its own `shape` is the area it hits on landing when effects are
        // attached (Workshop example: bulldozer R, a 120000 circle that
        // damages and stuns, seen in game by the author 2026-10-20), and
        // only a flight marker otherwise (league_annie R: radius 1, no
        // effects).
        "ParabolicProjectile" => {
            let hits = v
                .get("applied_effects")
                .and_then(Value::as_array)
                .is_some_and(|e| !e.is_empty());
            if let Some(Shape::Circle { radius }) = declared_shape(v).filter(|_| hits) {
                if radius > LOB_MARKER {
                    out.add_for(Shape::Circle { radius }, inherited, declared_allies(v));
                }
            }
            landed(v, out, depth);
        }
        // A shot at the target unit that bounces on to further units within
        // `range` of the unit it just hit, like League's Jhin Q (the author,
        // 2026-10-20, of voidling Q: 45000 on a 90000 cast; cf_void_mage W
        // 30000 on 60000). Later bounces cannot be foreseen, so the circle is
        // the bounce range around the first target.
        "TargetSplashProjectile" => match number(v, "range") {
            Some(radius) => out.add_for(Shape::Circle { radius }, Placement::Aim, declared_allies(v)),
            None => out.issue("TargetSplashProjectile radius missing"),
        },
        // Two variants by a buff on the caster (Workshop example: heavyblade
        // Q, a larger circle while charged). The preview cannot know the
        // buff, so it shows the usual state, `effect_none`.
        "SwitchByBuff" => match v.get("effect_none").or_else(|| v.get("effect_buff")) {
            Some(e) => collect(e, inherited, out, depth + 1),
            None => out.issue("SwitchByBuff without variants"),
        },
        // Astrologer (player's description, 1.1.19): Q and R land a circle
        // at the aim after a delay; W is a line from her toward the aim, as
        // long as the cast range and `line_width` wide.
        "Native"
            if matches!(
                v.get("effect_ref").and_then(Value::as_str),
                Some("astrologer_skill1" | "astrologer_ult")
            ) && number(v, "radius").is_some() =>
        {
            out.add(
                Shape::Circle {
                    radius: number(v, "radius").unwrap_or(0.),
                },
                Placement::Aim,
            );
        }
        "Native"
            if v.get("effect_ref").and_then(Value::as_str) == Some("astrologer_skill2")
                && number(v, "line_width").is_some() =>
        {
            out.add(
                Shape::Corridor {
                    radius: number(v, "line_width").unwrap_or(0.) / 2.,
                    length: 0.,
                },
                Placement::Caster,
            );
        }
        // A hand-written effect is opaque, but one that names a single
        // projectile's hit radius is a shot from the caster over its `range`
        // (the cast range when it has none): Crossbowman, Harpooner Q and W.
        "Native"
            if v.get("projectile_count").is_none() && number(v, "projectile_radius").is_some() =>
        {
            out.add_projectile(
                Shape::Corridor {
                    radius: number(v, "projectile_radius").unwrap_or(0.),
                    length: number(v, "range").unwrap_or(0.),
                },
                Placement::Caster,
            );
        }
        "Native" | "ShrinkingBarrier" => out.issue(format!("opaque {kind}")),
        "Attack"
        | "ApAttack"
        | "FixedAttack"
        | "Heal"
        | "Shield"
        | "AddBuff"
        | "AddCasterBuff"
        | "RemoveCasterBuff"
        | "AddStatScaledBuff"
        | "AddCasted"
        | "Sfx"
        | "TargetSfx"
        | "ViewEffect"
        | "CasterViewEffect"
        | "CasterAnimation"
        | "RemoveCasterAnimation"
        | "Stun"
        | "Bind"
        | "Slow"
        | "Airborne"
        | "Knockback"
        | "Pull"
        | "Fear"
        | "Charm"
        | "BlockSkill"
        | "BlockMoveSkill"
        | "BlockAttack"
        | "Invisible"
        | "CasterInvisible"
        | "TargetProjectile"
        | "MoveBack"
        | "Grab"
        | "Taunt"
        // Effects on one random unit near the hit (Workshop examples: ruby
        // Q, kharazim R): nothing to aim.
        | "RandomTarget" => {}
        _ => out.issue(format!("unknown declaration {kind}")),
    }
}
/// World units at or below which a lob's own circle is a flight marker,
/// not an area it hits.
pub(super) const LOB_MARKER: f32 = 5.;
/// A mover's or lob's `end_effects`, which happen where it lands: an area
/// "around the caster" there is drawn at the aim.
/// A list of effects. When it holds a move to the aimed point or onto the
/// target unit, the other effects go with that move: a circle around the
/// caster is around where the caster lands (the author, 2026-10-21:
/// Invincible R slams where she lands, as League's Fizz E).
pub(super) fn collect_list(list: &[Value], inherited: Placement, out: &mut Geometry, depth: usize) {
    let is_move = |v: &Value| {
        matches!(
            v.get("type").and_then(Value::as_str),
            Some("MoveTo" | "MoveToTarget" | "Teleport")
        )
    };
    let mover = list.iter().any(is_move);
    for child in list {
        if mover && !is_move(child) {
            let mut beside = Geometry::default();
            collect(child, inherited, &mut beside, depth + 1);
            to_landing(beside, out);
        } else {
            collect(child, inherited, out, depth + 1);
        }
    }
}
pub(super) fn landed(v: &Value, out: &mut Geometry, depth: usize) {
    let Some(list) = v
        .get("end_effects")
        .and_then(Value::as_array)
        .filter(|s| s.len() <= 32)
    else {
        return;
    };
    let mut at_landing = Geometry::default();
    for child in list {
        collect(child, Placement::Aim, &mut at_landing, depth + 1);
    }
    to_landing(at_landing, out);
}
/// `at_landing`'s footprints where the caster lands, with its issues and
/// families.
pub(super) fn to_landing(at_landing: Geometry, out: &mut Geometry) {
    for f in at_landing.footprints {
        // Only a circle moves to the landing point; a line or cone keeps its
        // own placement rather than being drawn from a guessed origin.
        let placement = match (f.placement, f.shape) {
            (Placement::Caster, Shape::Circle { .. }) => Placement::Aim,
            (other, _) => other,
        };
        out.push(f.shape, placement, f.allies, f.projectile);
    }
    for reason in at_landing.issues {
        out.issue(reason);
    }
    for name in at_landing.families {
        out.family(name);
    }
}
