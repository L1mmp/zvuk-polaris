//! Mathematical studies in the same logical coordinates as the landscape scenes.
use super::Canvas;
use std::{f32::consts::TAU, sync::OnceLock};

type Point = (f32, f32);

pub fn draw(c: &mut Canvas, scene: u8, time: f32) {
    match scene {
        0 => sunflower(c, time),
        1 => lissajous(c, time),
        2 => hyperboloid(c, time),
        3 => lorenz(c, time),
        4 => waves(c, time),
        _ => (),
    }
}

fn join(c: &mut Canvas, a: Point, b: Point, ink: f32) {
    c.line(a.0, a.1, b.0, b.1, ink);
}

fn beacon(c: &mut Canvas, (x, y): Point, radius: f32) {
    c.glow(x, y, radius * 3.8, 0.59);
    c.disc(x, y, radius, 1.);
}

fn sunflower(c: &mut Canvas, t: f32) {
    // Consecutive Fibonacci numbers identify the two families of neighbours
    // around a seed on the golden-angle spiral.
    let (count, left, right) = match c.w {
        0..=115 => (144, 8, 13),
        116..=218 => (233, 13, 21),
        _ => (377, 21, 34),
    };
    let mut seeds = [(0., 0.); 377];
    let spin = t * 0.138;
    for (i, p) in seeds[..count].iter_mut().enumerate() {
        let u = (i as f32 / count as f32).sqrt();
        let swell = (u * 11. - 1.65 * t).sin();
        let r = u * (84. + 2.7 * swell);
        let (s, a) = (i as f32 * 2.399_963_1 + spin + 0.029 * swell).sin_cos();
        *p = (160. + r * a, 96. + r * s);
    }
    for n in [left, right] {
        for i in n * 2..count {
            let d = i as f32 / count as f32;
            let travel = (d * 14. - 2. * t + (i % n) as f32 * 0.79).cos();
            join(c, seeds[i - n], seeds[i], 0.34 + 0.24 * travel);
        }
    }
    let size = (24. / (count as f32).sqrt()).clamp(1.2, 1.85);
    for (i, &(x, y)) in seeds[..count].iter().enumerate() {
        let pulse = 0.5 + 0.5 * (i as f32 * 0.19 - 1.9 * t).cos();
        c.disc(x, y, size * (0.77 + 0.6 * pulse), 0.76 + 0.24 * pulse);
    }
    beacon(c, seeds[0], 2.2);
}

fn lissajous(c: &mut Canvas, t: f32) {
    let phase = t * 0.37;
    let path = |u: f32, lag: f32| {
        (
            160. + 127. * (3. * u + phase - lag).sin(),
            96. + 78. * (4. * u + 0.54 * lag).cos(),
        )
    };
    // A fan of fading phase offsets leaves a silk-like ribbon around the curve.
    let steps = c.w.clamp(96, 420);
    let echoes = if c.w < 150 { 4 } else { 8 };
    for k in (0..=echoes).rev() {
        let f = k as f32 / echoes as f32;
        let lag = f * 0.26;
        let mut prev = path(0., lag);
        for i in 1..=steps {
            let u = TAU * i as f32 / steps as f32;
            let p = path(u, lag);
            let ink = if k == 0 {
                1.
            } else {
                (1. - f * 0.81) * (0.47 + 0.19 * (u * 7. + t).cos())
            };
            join(c, prev, p, ink);
            prev = p;
        }
    }
    for k in 0..3 {
        let u = t * 0.31 + k as f32 * TAU / 3.;
        beacon(c, path(u, 0.), 2.45);
    }
}

fn hyperboloid(c: &mut Canvas, t: f32) {
    // Each generator is a straight line tangent to the central circle.
    // The two different slopes form the two rulings of the surface.
    let waist = 28. + 6. * (t * 0.72).cos();
    let (sin, cos) = (0.235 + 0.084 * (t * 0.45).sin()).sin_cos();
    let (tilt, level) = (0.26 * (t * 0.36).sin()).sin_cos();
    let project = |x: f32, y: f32, z: f32| {
        let h = y * cos - z * sin;
        (160. + x * level - h * tilt, 96. + h * level + x * tilt)
    };
    let count = (c.w / 9).clamp(11, 34);
    for near in [false, true] {
        for j in 0..count {
            let a = TAU * j as f32 / count as f32 + 0.28 * t;
            let (s, k) = a.sin_cos();
            for slope in [-73., 73.] {
                let point = |v: f32| {
                    let z = waist * s + slope * v * k;
                    (project(waist * k - slope * v * s, v * 57., z), z)
                };
                let (mut prev, _) = point(-1.);
                for i in 1..=12 {
                    let v = i as f32 / 6. - 1.;
                    let (p, z) = point(v);
                    if (z > 0.) == near {
                        let pulse = (a * 4. - t * 2.4 + v * 3.).cos();
                        join(c, prev, p, if near { 0.78 + 0.21 * pulse } else { 0.23 });
                    }
                    prev = p;
                }
            }
        }
        for v in [-1_f32, -0.5, 0., 0.5, 1.] {
            let radius = waist.hypot(v * 73.);
            let segment = |a: f32| project(radius * a.cos(), v * 57., radius * a.sin());
            let start = if near { 0. } else { TAU / 2. };
            let mut last = segment(start);
            for i in 1..=52 {
                let p = segment(start + TAU * i as f32 / 104.);
                let ink = if v.abs() == 1. || v == 0. { 1. } else { 0.54 };
                join(c, last, p, if near { ink } else { ink * 0.46 });
                last = p;
            }
        }
    }
    let (s, k) = (1.2 * t).sin_cos();
    beacon(c, project(waist * k, 0., waist * s), 2.);
}

// Midpoint integration of the Lorenz system. Compute the trajectory once,
// independently of the display frame rate and of the user's detail setting.
fn trajectory() -> &'static [[f32; 3]] {
    static PATH: OnceLock<Vec<[f32; 3]>> = OnceLock::new();
    PATH.get_or_init(|| {
        let derivative =
            |[x, y, z]: [f32; 3]| [10. * (y - x), x * (28. - z) - y, x * y - (8. / 3.) * z];
        let mut p = [1., 1., 1.];
        let mut points = Vec::with_capacity(6144);
        for n in 0..7168 {
            let d = derivative(p);
            let mid = std::array::from_fn(|i| p[i] + 0.004 * d[i]);
            let velocity = derivative(mid);
            p = std::array::from_fn(|i| p[i] + 0.008 * velocity[i]);
            if n >= 1024 {
                points.push(p);
            }
        }
        points
    })
}

fn lorenz(c: &mut Canvas, t: f32) {
    let path = trajectory();
    let yaw = 0.105 + 0.12 * (t * 0.39).sin();
    let project = |[x, y, z]: [f32; 3]| (160. + 6.95 * (x + (y - x) * yaw), 96. + (25. - z) * 3.65);
    let stride = if c.w < 160 { 3 } else { 2 };
    let mut prev = project(path[0]);
    for &p in path.iter().step_by(stride).skip(1) {
        let next = project(p);
        let l = (0.42 + (p[1] - p[0]) * 0.032).clamp(0.19, 0.7);
        join(c, prev, next, l);
        prev = next;
    }
    // Separate trails stop at the two ends of the trajectory. Never draw a
    // spurious chord connecting the final sample to the initial sample.
    for i in 0..5 {
        let head = (t * 94. + (i as f32 + 0.5) * path.len() as f32 / 5.) % path.len() as f32;
        let h = head as usize;
        for k in h.saturating_sub(114)..h {
            join(
                c,
                project(path[k]),
                project(path[k + 1]),
                1. - (h - k) as f32 * 0.006,
            );
        }
        beacon(c, project(path[h]), 2.1);
    }
}

fn waves(c: &mut Canvas, t: f32) {
    // Project the mesh front to back. Each column retains its highest visible
    // line, so the crests hide the far side without a full depth buffer.
    let cols = (c.w / 3).clamp(36, 112);
    let rows = (c.h / 6).clamp(12, 31);
    let mut horizon = [f32::INFINITY; 113];
    let mut previous = [false; 113];
    let cx = 0.35 * (0.53 * t).cos();
    let cy = 0.25 * (0.71 * t).sin();
    for j in 0..=rows {
        let v = j as f32 / rows as f32;
        let mut prev = None;
        for i in 0..=cols {
            let u = i as f32 / cols as f32 * 2. - 1.;
            let d = ((u - cx).powi(2) + (1.35 * v - 0.675 - cy).powi(2)).sqrt();
            let ripple = (d * 16. - t * 2.74).cos() * 32. / (1. + d * d * 3.);
            let swell = (4.7 * u + 4. * v + 1.2 * t).cos() * 13.;
            let x = 160. + u * 139.;
            let y = 148. - 104. * v - ripple - swell;
            let visible = y <= horizon[i];
            if visible {
                let l = (0.69 + 0.012 * ripple - v * 0.24).clamp(0.24, 1.);
                if previous[i] && i % 4 == 0 {
                    c.line(x, horizon[i], x, y, l * 0.68);
                }
                if let Some(last) = prev {
                    join(c, last, (x, y), l);
                }
                prev = Some((x, y));
                horizon[i] = y;
            } else {
                prev = None;
            }
            previous[i] = visible;
        }
    }
}
