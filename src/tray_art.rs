//! Monochrome dot icons. Coordinates are relative to the centre of a 32 px tile.
use std::f32::consts::TAU;

pub const NAMES: [&str; 11] = [
    "Лента Мёбиуса",
    "Полярная звезда",
    "Бесконечность",
    "Кристалл",
    "Сатурн",
    "Брайль",
    "Эквалайзер",
    "Полумесяц",
    "Корона",
    "Орбиты",
    "Сердце",
];

type Dot = (f32, f32, f32);

fn orbit(dots: &mut Vec<Dot>, radii: (f32, f32), tilt: f32, count: u8, hidden: f32) {
    let (sin, cos) = tilt.sin_cos();
    for i in 0..count {
        let (y, x) = (TAU * i as f32 / count as f32).sin_cos();
        let (x, y) = (x * radii.0, y * radii.1);
        if y >= 0. || x.hypot(y) > hidden {
            dots.push((x * cos - y * sin, y * cos + x * sin, 1.56));
        }
    }
}

fn glyph(index: usize) -> Vec<Dot> {
    let mut dots = Vec::with_capacity(40);
    // Reflect the hand-placed beads so even the diagonal strokes meet symmetrically.
    let mut mirror = |mx: bool, my: bool, r: f32, beads: &[(f32, f32)]| {
        for &(x, y) in beads {
            dots.push((x, y, r));
            if mx && x != 0. {
                dots.push((-x, y, r));
            }
            if my && y != 0. {
                dots.push((x, -y, r));
                if mx && x != 0. {
                    dots.push((-x, -y, r));
                }
            }
        }
    };
    match index {
        1 => {
            mirror(
                true,
                true,
                1.72,
                &[(3., 3.4), (6.4, 6.3), (10.4, 5.7), (12.6, 2.1)],
            );
            dots.push((0., 0., 1.95));
        }
        2 => mirror(
            true,
            true,
            1.68,
            &[
                (0., 13.),
                (4., 10.),
                (8., 6.9),
                (8., 2.4),
                (4., 3.6),
                (0., 5.),
                (0., 0.),
            ],
        ),
        3 => {
            orbit(&mut dots, (8.7, 8.7), -0.43, 13, 0.);
            orbit(&mut dots, (13.7, 3.65), -0.43, 18, 9.4);
            dots.push((-2.8, -2.8, 1.6));
        }
        4 => mirror(true, true, 2.7, &[(4.3, 10.8), (4.3, 3.6)]),
        5 => {
            for (i, h) in [0, 1, 3, 1, 2, 1, 0].into_iter().enumerate() {
                for j in -h..=h {
                    dots.push(((i as f32 - 3.) * 4.23, j as f32 * 4.25, 1.71));
                }
            }
        }
        6 => {
            mirror(
                false,
                true,
                1.75,
                &[
                    (5., 10.8),
                    (0.9, 11.9),
                    (-3.4, 11.6),
                    (-7.2, 9.3),
                    (-10., 6.3),
                    (-11.8, 2.3),
                    (-6.9, 2.3),
                    (-5.2, 6.6),
                    (-1.3, 7.9),
                ],
            );
            mirror(
                false,
                false,
                1.3,
                &[(6.7, -6.4), (6.7, 1.2), (10.6, -2.6), (2.8, -2.6)],
            );
            dots.push((6.7, -2.6, 2.3));
        }
        7 => {
            mirror(
                true,
                false,
                1.7,
                &[
                    (12.2, -6.8),
                    (11.3, -2.8),
                    (10.5, 1.4),
                    (9.6, 5.5),
                    (8.6, 9.4),
                    (4.3, 9.4),
                    (4.1, 4.7),
                    (8., -1.7),
                    (5.3, 1.),
                    (3.1, -3.8),
                    (0., -5.),
                    (0., 4.7),
                    (0., 9.4),
                ],
            );
            dots.push((0., -9., 2.1));
        }
        8 => {
            orbit(&mut dots, (13.6, 5.3), 0.83, 16, 0.);
            orbit(&mut dots, (13.6, 5.3), -0.83, 16, 0.);
            dots.push((0., 0., 2.32));
        }
        9 => mirror(
            true,
            false,
            1.75,
            &[
                (0., -5.7),
                (3.4, -8.6),
                (7.3, -9.6),
                (11.1, -7.2),
                (12.5, -3.2),
                (11.2, 1.1),
                (8.5, 4.3),
                (5.6, 7.2),
                (2.5, 10.),
                (0., 12.5),
            ],
        ),
        _ => {
            mirror(
                true,
                true,
                1.7,
                &[
                    (0., 5.),
                    (0., 9.),
                    (0., 13.),
                    (5., 0.),
                    (9., 0.),
                    (13., 0.),
                    (2.7, 2.7),
                ],
            );
            mirror(true, true, 1.36, &[(8., 8.)]);
        }
    }
    dots
}

pub fn rgba(index: usize) -> Vec<u8> {
    if index == 0 {
        return include_bytes!(concat!(env!("OUT_DIR"), "/mobius.rgba")).to_vec();
    }
    let dots = glyph(index - 1);
    let mut out = vec![0; 32 * 32 * 4];
    for (i, pixel) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let x = (i % 32) as f32 - 15.5;
        let y = (i / 32) as f32 - 15.5;
        let d = dots
            .iter()
            .map(|&(u, v, r)| ((x - u).powi(2) + (y - v).powi(2)).sqrt() - r)
            .fold(f32::INFINITY, f32::min);
        // The narrow black keyline keeps white dots visible on a light taskbar.
        let white = ((0.59 - d).clamp(0., 1.) * 255.).round() as u8;
        let alpha = ((1.95 - d).clamp(0., 1.) * 255.).round() as u8;
        pixel.copy_from_slice(&[white, white, white, alpha]);
    }
    out
}

pub fn tray_icon(index: usize) -> tray_icon::Icon {
    tray_icon::Icon::from_rgba(rgba(index), 32, 32).expect("valid 32 px RGBA icon")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinct_at_tray_size() {
        let mut icons = std::collections::HashSet::new();
        for index in 0..NAMES.len() {
            let image = rgba(index);
            assert_eq!(image.len(), 32 * 32 * 4);
            for corner in [0, 31, 992, 1023] {
                assert_eq!(image[4 * corner + 3], 0)
            }
            let mut small = [0u16; 256];
            for (i, p) in image.as_chunks::<4>().0.iter().enumerate() {
                assert!(p[0] == p[1] && p[1] == p[2]);
                small[i / 64 * 16 + i % 32 / 2] += u16::from(p[0]);
            }
            let mask = small.map(|sum| sum > 420);
            assert!(mask.iter().filter(|&&on| on).count() > 20);
            assert!(icons.insert(mask));
        }
    }
}
