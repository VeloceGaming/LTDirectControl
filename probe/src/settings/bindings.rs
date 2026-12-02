//! Key bindings: the table of every bindable action with its default chord,
//! and how a chord is matched, shown and checked for conflicts.
use super::*;
pub(super) const fn chord(code: u8, mods: u8) -> Option<Chord> {
    Some(Chord { code, mods })
}
macro_rules! bind {
    ($k:literal,$g:literal,$l:literal,$c:expr,$m:expr) => {
        BindingDef {
            key: $k,
            group: $g,
            label: $l,
            defaults: [chord($c, $m), None],
        }
    };
}
pub static BINDINGS: &[BindingDef] = &[
    bind!(
        "move",
        "Movement & targeting",
        "Move / attack clicked target",
        2,
        0
    ),
    bind!(
        "attack_aim",
        "Movement & targeting",
        "Attack-move aiming",
        0x41,
        0
    ),
    bind!(
        "attack_click",
        "Movement & targeting",
        "Attack-move click",
        2,
        1
    ),
    BindingDef {
        key: "champion_only",
        group: "Movement & targeting",
        label: "Target champions only",
        defaults: [chord(0xc0, 0), chord(5, 0)],
    },
    bind!("stop", "Movement & targeting", "Stop", 0x53, 0),
    bind!("recall", "Movement & targeting", "Recall", 0x42, 0),
    bind!("q", "Abilities", "Q ability", 0x51, 0),
    bind!("w", "Abilities", "W ability", 0x57, 0),
    bind!("r", "Abilities", "R ability", 0x52, 0),
    bind!(
        "preview_q",
        "Abilities",
        "Q preview / normal-cast override",
        0x51,
        1
    ),
    bind!(
        "preview_w",
        "Abilities",
        "W preview / normal-cast override",
        0x57,
        1
    ),
    bind!(
        "preview_r",
        "Abilities",
        "R preview / normal-cast override",
        0x52,
        1
    ),
    bind!("self_q", "Abilities", "Q self-cast", 0x51, 4),
    bind!("self_w", "Abilities", "W self-cast", 0x57, 4),
    bind!("self_r", "Abilities", "R self-cast", 0x52, 4),
    bind!(
        "start",
        "Control & camera",
        "Start, pause, resume or reclaim control",
        0x7a,
        0
    ),
    bind!(
        "release",
        "Control & camera",
        "Return control to AI",
        0x7b,
        0
    ),
    bind!("tab", "Control & camera", "Team details (hold)", 9, 0),
    bind!("shop", "Control & camera", "Shop", 0x50, 0),
    bind!("emote", "Control & camera", "Emote wheel (hold)", 0x54, 0),
    bind!("ping", "Control & camera", "Ping wheel (hold)", 0x47, 0),
    bind!("ping_retreat", "Control & camera", "Retreat ping", 0x56, 0),
    bind!(
        "stats_panel",
        "Control & camera",
        "Stats panel (toggle)",
        0x43,
        0
    ),
    bind!(
        "camera_toggle",
        "Control & camera",
        "Lock / unlock camera",
        0x59,
        0
    ),
    bind!(
        "follow",
        "Control & camera",
        "Follow champion (hold)",
        0x20,
        0
    ),
    bind!("drag_camera", "Control & camera", "Drag camera", 4, 0),
    bind!(
        "hud_tooltip",
        "Control & camera",
        "HUD tooltip (hold)",
        0x12,
        0
    ),
    bind!("pan_up", "Control & camera", "Pan camera up", 0x49, 0),
    bind!("pan_down", "Control & camera", "Pan camera down", 0x4b, 0),
    bind!("pan_left", "Control & camera", "Pan camera left", 0x4a, 0),
    bind!("pan_right", "Control & camera", "Pan camera right", 0x4c, 0),
    bind!("select_top", "Choose controlled athlete", "Top", 0x31, 2),
    bind!(
        "select_jungle",
        "Choose controlled athlete",
        "Jungle",
        0x32,
        2
    ),
    bind!("select_mid", "Choose controlled athlete", "Mid", 0x33, 2),
    bind!(
        "select_bottom",
        "Choose controlled athlete",
        "Bottom",
        0x34,
        2
    ),
    bind!(
        "select_support",
        "Choose controlled athlete",
        "Support",
        0x35,
        2
    ),
];
pub fn modifiers(raw: &[bool; 256]) -> u8 {
    u8::from(raw[0x10]) | (u8::from(raw[0x11]) * 2) | (u8::from(raw[0x12]) * 4)
}

impl Values {
    pub fn binding(&self, key: &str) -> [Option<Chord>; 2] {
        let def = BINDINGS
            .iter()
            .find(|d| d.key == key)
            .expect("declared binding");
        std::array::from_fn(|i| {
            match self
                .0
                .get("bindings")
                .and_then(|v| v.get(key))
                .and_then(|v| v.get(i))
            {
                None => def.defaults[i],
                Some(Value::Null) => None,
                Some(v) => {
                    let code = v.get("code")?.as_u64()?;
                    let mods = v.get("mods")?.as_u64()?;
                    (code > 0 && code < 256 && mods < 8).then_some(Chord {
                        code: code as u8,
                        mods: mods as u8,
                    })
                }
            }
        })
    }
    pub fn bind(&mut self, key: &str, slot: usize, c: Option<Chord>) {
        let mut a = self.binding(key);
        a[slot] = c;
        if !self.0.get("bindings").is_some_and(Value::is_object) {
            self.0["bindings"] = json!({})
        }
        self.0["bindings"][key] = json!(a.map(|c| c.map(|c| json!({"code":c.code,"mods":c.mods}))));
    }
    pub fn conflicts(&self, c: Chord, key: &str, slot: usize) -> Vec<(&'static str, usize)> {
        BINDINGS
            .iter()
            .flat_map(|d| {
                self.binding(d.key)
                    .into_iter()
                    .enumerate()
                    .filter_map(move |(i, b)| {
                        (b == Some(c) && (d.key != key || i != slot)).then_some((d.key, i))
                    })
            })
            .collect()
    }
    pub fn essential(&self) -> bool {
        ["move", "start", "release"]
            .iter()
            .all(|k| self.binding(k).iter().any(Option::is_some))
    }
    pub fn pressed(&self, key: &str, raw: &[bool; 256]) -> bool {
        self.binding(key).into_iter().flatten().any(|c| {
            if !raw[c.code as usize] {
                return false;
            }
            let mods = modifiers(raw);
            if mods & c.mods != c.mods {
                return false;
            } // More specific chords suppress their base command.
            !BINDINGS.iter().any(|d| {
                d.key != key
                    && self.binding(d.key).into_iter().flatten().any(|o| {
                        o.code == c.code
                            && o.mods != c.mods
                            && o.mods & c.mods == c.mods
                            && mods & o.mods == o.mods
                    })
            })
        })
    }
    /// The chord a key cap shows: the first one bound to `key`, if any.
    pub fn shown_chord(&self, key: &str) -> Option<Chord> {
        self.binding(key).into_iter().flatten().next()
    }
}

impl Chord {
    /// The full name the Settings window shows: `Shift + B`, `Mouse4`,
    /// `Page Up`; punctuation by the keyboard layout (`key_names`).
    pub fn label(self) -> String {
        let mut out = String::new();
        for (bit, prefix) in [(2, "Ctrl + "), (1, "Shift + "), (4, "Alt + ")] {
            if self.mods & bit != 0 {
                out.push_str(prefix);
            }
        }
        crate::key_names::write(self.code, false, &mut out);
        out
    }
    /// The short name a key cap or tooltip shows (1.6.0-dev4): `S+B`,
    /// `F11`, `M4`, `Tab`. Written into `out` so a caller can keep its
    /// buffer; `label` stays the Settings window's full name.
    pub fn short(self, out: &mut String) {
        for (bit, prefix) in [(2, "C+"), (1, "S+"), (4, "A+")] {
            if self.mods & bit != 0 {
                out.push_str(prefix);
            }
        }
        crate::key_names::write(self.code, true, out);
    }
}
