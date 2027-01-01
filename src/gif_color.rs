//! Non-destructive GIF filters. The default path leaves decoded RGB untouched.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug, Default)]
pub enum Mode {
    #[default]
    Original,
    Selective,
    Grayscale,
}

pub const SWATCHES: [(&str, [u8; 3]); 10] = [
    ("Красный", [252, 70, 80]),
    ("Оранжевый", [255, 144, 46]),
    ("Жёлтый", [255, 221, 62]),
    ("Зелёный", [83, 223, 119]),
    ("Голубой", [64, 220, 239]),
    ("Синий", [67, 117, 255]),
    ("Фиолетовый", [157, 94, 255]),
    ("Розовый", [255, 91, 188]),
    ("Серый", [139, 139, 145]),
    ("Белый", [251, 251, 251]),
];

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Filter {
    pub mode: Mode,
    pub selected: [bool; SWATCHES.len()],
    pub hide_others: bool,
}

impl Default for Filter {
    fn default() -> Self {
        Self {
            mode: Mode::Original,
            selected: [
                true, false, true, false, false, true, false, false, false, false,
            ],
            hide_others: true,
        }
    }
}

fn band([r, g, b]: [u8; 3]) -> usize {
    let high = r.max(g).max(b);
    let delta = high - r.min(g).min(b);
    // GIF compression and resampling can add a little chroma to neutral edges.
    if delta <= 5 || u16::from(delta) * 6 <= u16::from(high) {
        return if high >= 220 { 9 } else { 8 };
    }
    let [red, green, blue] = [r, g, b].map(f32::from);
    let d = f32::from(delta);
    let hue = 60.
        * if high == r {
            (green - blue) / d
        } else if high == g {
            2. + (blue - red) / d
        } else {
            4. + (red - green) / d
        };
    let hue = if hue < 0. { hue + 360. } else { hue };
    [16., 45., 75., 158., 202., 256., 288., 342.].partition_point(|&end| hue >= end) % 8
}

impl Filter {
    pub fn apply(self, rgb: [u8; 3]) -> [u8; 3] {
        match self.mode {
            Mode::Original => return rgb,
            Mode::Selective if self.selected[band(rgb)] => return rgb,
            Mode::Selective if self.hide_others => return [0; 3],
            _ => {}
        }
        let [r, g, b] = rgb.map(u16::from);
        let gray = ((54 * r + 183 * g + 19 * b + 128) >> 8) as u8;
        [gray; 3]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn swatches_match_bands_and_neutral_edges() {
        for (i, &(name, rgb)) in SWATCHES.iter().enumerate() {
            assert_eq!(band(rgb), i, "{name}");
        }
        assert_eq!(band([250, 248, 241]), 9);
        assert_eq!(band([90, 95, 88]), 8);
        assert_eq!(band([254, 5, 12]), 0);
        assert_eq!(band([25, 5, 120]), 5);
    }
    #[test]
    fn selective_filters_hide_or_desaturate_other_pixels() {
        let mut f = Filter {
            mode: Mode::Selective,
            ..Default::default()
        };
        for rgb in [[255, 0, 0], [0, 0, 255], [240, 240, 12]] {
            assert_eq!(f.apply(rgb), rgb);
        }
        for rgb in [[255; 3], [128; 3], [0, 255, 0]] {
            assert_eq!(f.apply(rgb), [0; 3]);
        }
        f.selected[9] = true;
        assert_eq!(f.apply([251; 3]), [251; 3]);
        f.hide_others = false;
        assert_eq!(f.apply([0, 255, 0]), [182; 3]);
        f.mode = Mode::Grayscale;
        assert_eq!(f.apply([255, 0, 0]), [54; 3]);
        assert_eq!(f.apply([255; 3]), [255; 3]);
        assert_eq!(f.apply([0; 3]), [0; 3]);
        f.mode = Mode::Original;
        assert_eq!(f.apply([18, 27, 42]), [18, 27, 42]);
    }
}
