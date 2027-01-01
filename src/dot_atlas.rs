//! A single regular-weight typeface for both sets of picture glyphs.
use ab_glyph::{Font, FontRef, point};
use eframe::egui::{
    Color32, ColorImage, Context, Mesh, Pos2, Rect, TextureFilter, TextureHandle, TextureOptions,
    Vec2, pos2, vec2,
};

const FONT: &[u8] = include_bytes!("../assets/DejaVuSans.ttf");
const COLUMNS: usize = 16;
const ASCII: usize = 256;
const COUNT: usize = ASCII + 95;
const ROWS: usize = COUNT.div_ceil(COLUMNS);
const TILE: usize = 64;
const SCALE: f32 = 4.;
const SIZE: f32 = 12.;
const PAD: usize = 4;
const WIDTH: usize = TILE * COLUMNS;
const HEIGHT: usize = TILE * ROWS;

pub(super) struct Atlas {
    texture: TextureHandle,
    uv: [Rect; COUNT],
    pub braille: bool,
}

fn character(i: usize) -> char {
    if i < ASCII {
        char::from_u32(0x2800 + i as u32).unwrap()
    } else {
        (32 + (i - ASCII) as u8) as char
    }
}

fn index(ch: char) -> Option<usize> {
    match ch {
        '\u{2801}'..='\u{28ff}' => Some(ch as usize - 0x2800),
        '!'..='~' => Some(ASCII + ch as usize - 32),
        _ => None,
    }
}

fn uv(i: usize) -> Rect {
    let x = i % COLUMNS * TILE;
    let y = i / COLUMNS * TILE;
    let at = |s| {
        pos2(
            (x + s) as f32 / WIDTH as f32,
            (y + s) as f32 / HEIGHT as f32,
        )
    };
    Rect::from_min_max(at(PAD), at(TILE - PAD))
}

fn render() -> (ColorImage, bool) {
    let font = FontRef::try_from_slice(FONT).expect("embedded DejaVu Sans");
    let mut image = ColorImage::new([WIDTH, HEIGHT], Color32::TRANSPARENT);
    let full = font.glyph_id('\u{28ff}');
    let advance = font.h_advance_unscaled(full);
    // Align every mask to the same full eight-dot box. Centering individual
    // masks would move a lone dot to the middle of its cell.
    let block = font.outline(full).map(|o| o.bounds);
    let mut valid = block.is_some();
    let center = TILE as f32 / 2.;
    for i in 0..COUNT {
        let id = font.glyph_id(character(i));
        if i < ASCII {
            valid &= id.0 != 0 && (font.h_advance_unscaled(id) - advance).abs() < 0.01;
        }
        let Some(outline) = font.outline(id) else {
            if (1..ASCII).contains(&i) {
                valid = false
            }
            continue;
        };
        let bounds = if i < ASCII {
            block.unwrap_or(outline.bounds)
        } else {
            outline.bounds
        };
        let factor =
            (SIZE * SCALE / font.height_unscaled()).min(7.5 * SCALE / bounds.width().abs());
        let origin = point(
            center - 0.5 * (bounds.min.x + bounds.max.x) * factor,
            center + 0.5 * (bounds.min.y + bounds.max.y) * factor,
        );
        let glyph = id.with_scale_and_position(factor * font.height_unscaled(), origin);
        let Some(shape) = font.outline_glyph(glyph) else {
            continue;
        };
        let top = shape.px_bounds().min;
        let mut tile = [0f32; TILE * TILE];
        shape.draw(|x, y, coverage| {
            let x = (x as f32 + top.x) as usize;
            let y = (y as f32 + top.y) as usize;
            if x < TILE && y < TILE {
                tile[y * TILE + x] = coverage.min(1.)
            }
        });
        let x0 = i % COLUMNS * TILE;
        let y0 = i / COLUMNS * TILE;
        // A short coverage filter keeps thin dots legible after minification.
        // The surrounding guard pixels remain transparent at every used mip.
        for y in PAD..TILE - PAD {
            for x in PAD..TILE - PAD {
                let p = y * TILE + x;
                let near = tile[p - 1] + tile[p + 1] + tile[p - TILE] + tile[p + TILE];
                let alpha = (tile[p] * 0.83 + near * 0.14).min(1.);
                if alpha > 0. {
                    let a = (255. * alpha.sqrt()) as u8;
                    image[(x0 + x, y0 + y)] = Color32::from_rgba_premultiplied(a, a, a, a);
                }
            }
        }
    }
    (image, valid)
}

impl Atlas {
    pub fn new(ctx: &Context) -> Self {
        let (image, braille) = render();
        let options = TextureOptions::LINEAR.with_mipmap_mode(Some(TextureFilter::Linear));
        Self {
            texture: ctx.load_texture("polaris-regular", image, options),
            braille,
            uv: std::array::from_fn(uv),
        }
    }

    pub fn mesh(&self) -> Mesh {
        Mesh::with_texture(self.texture.id())
    }

    pub fn dot(&self, mesh: &mut Mesh, pos: Pos2, pitch: Vec2, ink: Color32) {
        let size = pitch * vec2(1. / 7.5, 1. / SIZE) * ((TILE - 2 * PAD) as f32 / SCALE);
        mesh.add_rect_with_uv(
            Rect::from_center_size(pos + pitch * vec2(0.25, 0.375), size),
            self.uv[1],
            ink,
        );
    }
    // Each distinct ink inside a 2×4 cell gets its own mask in the same mesh.
    pub fn colored_row(
        &self,
        mesh: &mut Mesh,
        line: &str,
        start: Pos2,
        pitch: Vec2,
        ink: impl Fn(usize, usize) -> Color32,
    ) {
        let size = pitch * vec2(1. / 7.5, 1. / SIZE) * ((TILE - 2 * PAD) as f32 / SCALE);
        for (i, ch) in line.chars().enumerate() {
            let mut active = ch as u8;
            let center = start + vec2((i as f32 + 0.5) * pitch.x, pitch.y * 0.5);
            for (k, &bit) in super::MASK.iter().enumerate() {
                if active & bit == 0 {
                    continue;
                }
                let color = ink(i, k);
                let mut mask = bit;
                for (other, &flag) in super::MASK.iter().enumerate().skip(k + 1) {
                    if active & flag != 0 && ink(i, other) == color {
                        mask |= flag;
                    }
                }
                active &= !mask;
                mesh.add_rect_with_uv(
                    Rect::from_center_size(center, size),
                    self.uv[mask as usize],
                    color,
                );
                if active == 0 {
                    break;
                }
            }
        }
    }
    pub fn row(&self, mesh: &mut Mesh, line: &str, start: Pos2, pitch: Vec2, ink: Color32) {
        // Keep the advance fractional, even at non-integer Windows scale factors.
        // Extend the filtered footprint past the cell edge without adding spacing.
        let size = pitch * vec2(1. / 7.5, 1. / SIZE) * ((TILE - 2 * PAD) as f32 / SCALE);
        for (i, ch) in line.chars().enumerate() {
            let Some(glyph) = index(ch) else { continue };
            let center = start + vec2((i as f32 + 0.5) * pitch.x, pitch.y * 0.5);
            mesh.add_rect_with_uv(Rect::from_center_size(center, size), self.uv[glyph], ink);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn same_cell_keeps_separate_dot_colors_and_masks() {
        let ctx = Context::default();
        let atlas = Atlas::new(&ctx);
        let mut mesh = atlas.mesh();
        atlas.colored_row(&mut mesh, "⣿", pos2(0., 0.), vec2(8., 12.), |_, k| {
            if k % 2 == 0 {
                Color32::RED
            } else {
                Color32::BLUE
            }
        });
        assert_eq!(mesh.vertices.len(), 8);
        for (quad, mask, ink) in [
            (0, 1 | 2 | 4 | 64, Color32::RED),
            (4, 8 | 16 | 32 | 128, Color32::BLUE),
        ] {
            assert_eq!(mesh.vertices[quad].uv, atlas.uv[mask].min);
            assert!(mesh.vertices[quad..quad + 4].iter().all(|v| v.color == ink));
        }
    }

    #[test]
    fn masks_and_ascii_are_present_in_regular_font() {
        let (atlas, valid) = render();
        assert!(valid);
        for i in 0..COUNT {
            if i == 0 || i == ASCII {
                continue;
            }
            assert_eq!(index(character(i)), Some(i));
            let x = i % COLUMNS * TILE;
            let y = i / COLUMNS * TILE;
            assert!((y..y + TILE).any(|j| (x..x + TILE).any(|k| atlas[(k, j)].a() > 0)));
        }
        assert_eq!(index(' '), None);
        assert_eq!(index('\u{2800}'), None);
    }
}
