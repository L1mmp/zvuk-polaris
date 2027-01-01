//! Shared UI inks. One palette is active on the rendering thread.
use eframe::egui::{self, Color32, CornerRadius, Stroke};
use std::cell::Cell;

pub const NAMES: [&str; 8] = [
    "Лёд",
    "Монохром",
    "Лаванда",
    "Шалфей",
    "Янтарь",
    "Роза",
    "Лазурь",
    "Медь",
];

#[derive(Clone, Copy)]
struct Inks {
    accent: Color32,
    line: Color32,
    focus: Color32,
    hover: Color32,
    art: Color32,
}

const fn rgb(hex: u32) -> Color32 {
    let [_, r, g, b] = hex.to_be_bytes();
    Color32::from_rgb(r, g, b)
}

const fn inks(accent: u32, line: u32, focus: u32, hover: u32, art: u32) -> Inks {
    Inks {
        accent: rgb(accent),
        line: rgb(line),
        focus: rgb(focus),
        hover: rgb(hover),
        art: rgb(art),
    }
}

// Keep outlines and backgrounds opaque so overlapping panels do not change hue.
const THEMES: [Inks; NAMES.len()] = [
    inks(0x92e0ed, 0x37555f, 0xaff5ff, 0x102329, 0xc4f2fa),
    inks(0xffffff, 0x585858, 0xffffff, 0x242424, 0xeeeeee),
    inks(0xcbaff2, 0x554567, 0xe9ceff, 0x231b30, 0xe6d6fc),
    inks(0xabdab1, 0x415b46, 0xccffd1, 0x17281d, 0xd1f3d9),
    inks(0xefca86, 0x645232, 0xffe6ac, 0x2a2111, 0xfbe4bb),
    inks(0xeea9bf, 0x694051, 0xffcede, 0x2e1923, 0xfcd3df),
    inks(0xa1c5f7, 0x394f6d, 0xc2e0ff, 0x132339, 0xcde3ff),
    inks(0xefa78a, 0x674536, 0xffd0b1, 0x301c16, 0xfdd5c4),
];

thread_local! {
    static ACTIVE: Cell<Inks> = const { Cell::new(THEMES[0]) };
}
fn theme(index: usize) -> Inks {
    THEMES.get(index).copied().unwrap_or(THEMES[0])
}
pub fn color(index: usize) -> Color32 {
    theme(index).accent
}
pub fn accent() -> Color32 {
    ACTIVE.get().accent
}
pub fn line() -> Color32 {
    ACTIVE.get().line
}
pub fn focus() -> Color32 {
    ACTIVE.get().focus
}
pub fn hover() -> Color32 {
    ACTIVE.get().hover
}
pub fn art() -> Color32 {
    ACTIVE.get().art
}

pub fn apply(ctx: &egui::Context, index: usize) {
    let ink = theme(index);
    ACTIVE.set(ink);
    let mono = ink.accent == Color32::WHITE;
    let bg = if mono { rgb(0x050505) } else { rgb(0x050506) };
    let fg = if mono { rgb(0xf4f4f4) } else { rgb(0xf4f4f7) };
    let panel = bg.lerp_to_gamma(ink.hover, 0.25);
    let button = bg.lerp_to_gamma(ink.hover, 0.56);
    let pressed = ink.hover.lerp_to_gamma(ink.line, 0.44);
    ctx.style_mut(|s| {
        let v = &mut s.visuals;
        v.dark_mode = true;
        v.override_text_color = Some(fg);
        v.panel_fill = bg;
        v.window_fill = panel;
        v.window_stroke = Stroke::new(1_f32, ink.line);
        v.window_corner_radius = CornerRadius::ZERO;
        v.menu_corner_radius = CornerRadius::ZERO;
        v.faint_bg_color = button;
        v.extreme_bg_color = bg;
        v.code_bg_color = bg;
        v.hyperlink_color = ink.accent;
        v.selection.bg_fill = pressed;
        v.selection.stroke = Stroke::new(1.5_f32, ink.accent);
        v.text_cursor.stroke = Stroke::new(1.5_f32, ink.focus);
        let widget = |fill, border, text| egui::style::WidgetVisuals {
            bg_fill: fill,
            weak_bg_fill: fill,
            bg_stroke: Stroke::new(1_f32, border),
            fg_stroke: Stroke::new(1.4_f32, text),
            corner_radius: CornerRadius::ZERO,
            expansion: 0.,
        };
        v.widgets.noninteractive = widget(panel, ink.line, fg);
        v.widgets.inactive = widget(button, ink.line, ink.art);
        v.widgets.hovered = widget(ink.hover, ink.accent, ink.accent);
        v.widgets.active = widget(pressed, ink.focus, ink.focus);
        v.widgets.open = widget(ink.hover, ink.accent, ink.art);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn palette_tracks_selection_and_invalid_indices_restore_ice() {
        let ctx = egui::Context::default();
        for i in 0..NAMES.len() {
            apply(&ctx, i);
            assert_eq!(color(i), accent());
            assert_eq!(ctx.style().visuals.selection.stroke.color, accent());
            assert_eq!(ctx.style().visuals.text_cursor.stroke.color, focus());
        }
        apply(&ctx, 1);
        for c in [accent(), line(), focus(), hover(), art()] {
            assert_eq!(c.r(), c.g());
            assert_eq!(c.b(), c.g());
        }
        apply(&ctx, usize::MAX);
        assert_eq!(accent(), Color32::from_rgb(146, 224, 237));
    }
}
