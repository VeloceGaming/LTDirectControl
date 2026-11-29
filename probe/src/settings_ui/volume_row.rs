//! A volume row's mute button on the Sound page (1.7.10). The row's slider
//! is the rows' own, drawn narrower (`VOLUME_W`) in `render_row`.
use super::*;

impl SettingsUi {
    /// A volume row's mute button: the speaker glyph, crossed and yellow
    /// while muted.
    pub(super) fn render_mute(
        &mut self,
        ctx: &mut StableClient<'_>,
        row: &str,
        mute: &'static str,
        cursor: Option<(f32, f32)>,
    ) {
        let node = format!("{row}.mute");
        let muted = self.draft.number(mute) == 1.;
        self.paint(
            ctx,
            &node,
            true,
            cursor,
            (
                crate::ui_theme::rgba(0),
                crate::ui_theme::tone(0x3a3837ff),
                crate::ui_theme::tone(0x4b4a49ff),
            ),
            (
                if muted {
                    0xfdee00ff
                } else {
                    crate::ui_theme::tone(0x4b4a49ff)
                },
                1,
            ),
            0xeeececff,
        );
        let hover = self.hovered(ctx, &node, cursor);
        self.props(
            ctx,
            &format!("{node}.icon"),
            format!(
                "source: \"asset/lt_direct_control/ui/{}\"; color: #{};",
                if muted { "ef_volume_x" } else { "ef_volume" },
                if muted {
                    "fdee00ff"
                } else if hover {
                    "ffffffff"
                } else {
                    "cbc9c7ff"
                }
            ),
        );
    }
}
