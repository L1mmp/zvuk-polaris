//! A tesseract with two nested cells exchanging places under a gentle camera tilt.
use super::Canvas;
use std::f32::consts::TAU;

#[derive(Clone, Copy)]
struct Point {
    x: f32,
    y: f32,
    light: f32,
}

fn project(phase: f32) -> [Point; 16] {
    // The camera rocks around the same point as the shells trade places.
    let (sy, cy) = (0.41 + 0.15 * (2. * phase).sin()).sin_cos();
    let (sp, cp) = (0.27 + 0.08 * (2. * phase).cos()).sin_cos();
    let (crossing, size) = phase.sin_cos();
    std::array::from_fn(|i| {
        let axis = |bit: usize| if i & bit == 0 { -1. } else { 1. };
        let (x, y, z, w) = (axis(1), axis(2), axis(4), axis(8));
        let scale = 40. + 19. * size * w;
        // Offset along depth while crossing to keep equal-size cells distinct.
        let depth = z * scale + 31. * crossing * w;
        let side = x * scale * cy - depth * sy;
        let front = x * scale * sy + depth * cy;
        Point {
            x: 160. + side,
            y: 96. + y * scale * cp + front * sp,
            light: (0.78 - 0.13 * w + 0.11 * z).min(1.),
        }
    })
}

pub(super) fn draw(c: &mut Canvas, t: f32) {
    let period = crate::scene_mix::cycle(20) as f32;
    let phase = (t % period) / period;
    let points = project(phase * TAU);
    // Each bit is one axis. Follow only negative-to-positive edges to draw
    // all 32 exactly once. Light travels in waves between opposing vertices.
    for (i, a) in points.iter().enumerate() {
        for bit in [1, 2, 4, 8] {
            if i & bit != 0 {
                continue;
            }
            let b = points[i | bit];
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let steps = ((dx * c.sx).hypot(dy * c.sy) * 1.3).ceil().max(1.) as usize;
            let pulse = (phase * 2. - i.count_ones() as f32 * 0.25).rem_euclid(1.) * 4.;
            for k in 0..=steps {
                let u = k as f32 / steps as f32;
                let x = a.x + dx * u;
                let y = a.y + dy * u;
                let energy = a.light + (b.light - a.light) * u;
                let beam = (1. - (u - pulse).abs() * 6.).max(0.);
                // Scale the halo with sampling pitch, keeping thin edges legible
                // in the gallery and at high detail without overexposing crossings.
                let radius = (2.3 + beam * 1.7).max(1.5 / c.sx);
                c.glow(
                    x,
                    y,
                    radius,
                    (0.28 * energy + 0.24 * beam) / (radius * c.sx),
                );
                let col = (x * c.sx) as usize;
                let row = (y * c.sy) as usize;
                if col < c.w && row < c.h {
                    let p = &mut c.light[row * c.w + col];
                    *p = p.max(energy + beam);
                }
            }
        }
    }
    for p in points {
        c.glow(p.x, p.y, 7., 0.7 * p.light);
        c.disc(p.x, p.y, 1.1 + p.light, 1.);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_vertices_stay_in_frame() {
        for tick in 0..360 {
            for p in project(TAU * tick as f32 / 360.) {
                assert!((7.0..313.).contains(&p.x) && (7.0..185.).contains(&p.y));
            }
        }
    }
    #[test]
    fn cells_swap_while_view_stays_oblique() {
        let start = project(0.);
        let swapped = project(TAU / 2.);
        let crossing = project(TAU / 4.);
        for i in 0..8 {
            assert!((start[i].x - swapped[i + 8].x).abs() < 0.001);
            assert!((start[i].y - swapped[i + 8].y).abs() < 0.001);
            assert!((crossing[i].x - crossing[i + 8].x).abs() > 10.);
        }
        for tick in 1..240 {
            let frame = project(TAU * tick as f32 / 240.);
            for face in frame.as_chunks::<4>().0 {
                let dx = face[1].x - face[0].x;
                let dy = face[1].y - face[0].y;
                assert!(dx > 0. && (0.04..0.23).contains(&(dy / dx)));
            }
        }
    }
    #[test]
    fn full_cycle_repeats() {
        let mut c = Canvas::default();
        c.prepare(160, 60);
        draw(&mut c, 0.);
        let first = c.light.clone();
        c.light.fill(0.);
        draw(&mut c, crate::scene_mix::cycle(20) as f32);
        assert_eq!(first, c.light);
    }
}
