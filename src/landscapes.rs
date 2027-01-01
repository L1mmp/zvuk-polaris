//! Two night landscapes for the dot canvas. All positions are in the 320 × 192 view.
use super::{Canvas, noise};
use std::f32::consts::TAU;

pub fn draw(c: &mut Canvas, scene: u8, time: f32) {
    let stars = if c.w < 110 { 23 } else { 57 };
    for i in 0..stars {
        let x = 6. + noise(i + 31) * 308.;
        let y = 4. + noise(i + 126) * 76.;
        let light = 0.63 + 0.32 * (time * 1.35 + noise(i + 718) * TAU).cos();
        if i % 15 == 0 {
            c.line(x - 2., y, x + 2., y, light);
            c.line(x, y - 3., x, y + 3., light);
        }
        c.dot(x, y, light);
    }
    if scene == 0 {
        campfire(c, time)
    } else {
        falls(c, time)
    }
}

fn stroke(c: &mut Canvas, v: &[(f32, f32)], l: f32) {
    for p in v.windows(2) {
        c.line(p[0].0, p[0].1, p[1].0, p[1].1, l);
    }
}

pub(super) fn pine(c: &mut Canvas, x: f32, y: f32, h: f32, seed: u32) {
    let side = if x < 160. { 1. } else { -1. };
    let top = y - h;
    c.line(x, top, x, y, 0.44);
    let n = if h < 42. || c.w < 96 { 4 } else { 6 };
    for i in 0..n {
        let a = i as f32 / n as f32;
        let r = h * (0.075 + 0.15 * a);
        let u = top + h * a * 0.78;
        let v = u + h * 0.28;
        let lit = x + side * r * (0.84 + 0.37 * noise(i + seed));
        let dark = x - side * r * (0.8 + 0.42 * noise(i + seed + 107));
        let bough = [(dark, v), (x, u), (lit, v), (x, v - h * 0.045)];
        c.poly(&bough, 0.);
        c.line(x, u, lit, v, 0.72 - 0.18 * a);
        if h > 45. {
            c.line(lit, v, lit - side * 0.52 * r, v - h * 0.029, 0.74);
            c.line(x, u + h * 0.05, dark, v, 0.26);
            if c.w > 170 {
                c.line(x, u + h * 0.11, lit - side * r * 0.16, v, 0.28);
            }
        }
    }
}

fn campfire(c: &mut Canvas, t: f32) {
    c.glow(83., 34., 42., 0.22);
    c.disc(83., 34., 14., 1.);
    c.disc(88., 28., 14., 0.);
    // A distant gap in the tree line leaves clear sky for smoke and sparks.
    for i in 0..36 {
        let x = i as f32 * 9.2;
        let y = 103. - (x - 146.).abs() * 0.32 - 17. * noise(107 + i);
        c.poly(&[(x - 12., 124.), (x, y), (x + 9., 124.)], 0.04);
        c.line(x, y, x + 6., y + 17., 0.27);
    }
    for (x, h) in [
        (81., 55.),
        (96., 44.),
        (48., 91.),
        (9., 121.),
        (276., 81.),
        (236., 60.),
        (308., 117.),
    ] {
        pine(c, x, 128., h, x as u32);
    }
    c.rect(0., 121., 320., 71., 0.);
    for i in 0..27 {
        let x = noise(i + 86) * 313.;
        let y = 124. + noise(i + 438) * 62.;
        c.line(x, y, x + 4. + noise(i + 48) * 11., y - 1., 0.3);
    }
    let flicker = 0.5 + 0.25 * (t * 4.3).sin() + 0.25 * (t * 7.9 + 1.).cos();
    // Canvas shelter, backlit entrance, tent ropes and crossed front poles.
    c.line(251., 66., 302., 119., 0.6);
    c.line(222., 75., 174., 133., 0.54);
    c.poly(
        &[(221., 75.), (251., 66.), (283., 119.), (253., 132.)],
        0.18,
    );
    stroke(
        c,
        &[(221., 75.), (251., 66.), (283., 119.), (253., 132.)],
        0.91,
    );
    for i in 0..5 {
        let x = 228. + i as f32 * 5.;
        c.line(x, 75. - i as f32 * 1.6, x + 28., 128. - i as f32 * 2., 0.36);
    }
    c.poly(
        &[(190., 132.), (221., 75.), (253., 132.)],
        0.63 + flicker * 0.14,
    );
    c.poly(&[(205., 130.), (221., 87.), (237., 130.)], 0.);
    c.poly(&[(221., 87.), (226., 119.), (237., 130.)], 0.82);
    c.line(190., 132., 224., 69., 1.);
    c.line(253., 132., 218., 69., 1.);
    c.line(190., 132., 253., 132., 0.93);
    c.glow(211., 124., 20., 0.25);
    c.glow(135., 134., 64., 0.22 + flicker * 0.23);
    // Wisps and embers drift in the same breeze as the tongues of fire.
    let wind = |u: f32| u * (18. + 10. * (2.1 * t - u * 8.).sin() + 6. * (t - u * 15.).sin());
    for i in 0..15 {
        let age = (t * 0.21 + i as f32 / 15.).fract();
        let x = 135. + wind(age);
        c.ellipse(
            x,
            77. - age * 76.,
            3. + age * 13.,
            6. + age * 2.,
            0.16 * (1. - age),
        );
    }
    for i in 0..21 {
        let age = (noise(i + 45) + t * (0.38 + 0.29 * noise(i + 741))).fract();
        let x = 134. + wind(age) + (noise(i + 428) - 0.5) * (42. + 28. * age);
        let y = 126. - age * (54. + 47. * noise(i + 693));
        c.line(x, y, x - 0.7, y + 2., 1. - age * 0.55);
    }
    // Layer differently phased ribbons. Widen near the coals and taper to a drifting tip.
    for (x, h, w, phase, l) in [
        (135., 76., 16., 1., 0.76),
        (119., 49., 11., 3., 0.85),
        (151., 55., 10., 5., 0.84),
        (137., 48., 11., 0., 1.),
        (133., 35., 6., 2., 0.15),
    ] {
        let height = h * (0.92 + 0.09 * (t * 4.2 + phase).sin() + 0.052 * (t * 8. + phase).cos());
        let mut path = [(0., 0.); 26];
        for i in 0..13 {
            let a = i as f32 / 12.;
            let sway =
                (t * 4.1 + phase - 7. * a).sin() * 7. + (t * 2.7 + phase - 4. * a).sin() * 4.;
            let mid = x + a * sway + 3. * a;
            let r = w * (1. - a) * (0.9 + 0.75 * (a * 3.4).sin());
            let y = 139. - height * a;
            path[i] = (mid - r, y);
            path[25 - i] = (mid + r, y);
        }
        c.poly(&path, l);
    }
    c.ellipse(135., 143., 34., 6., 0.82);
    for (x, y, u, v) in [(105., 142., 163., 151.), (167., 140., 110., 155.)] {
        c.poly(&[(x, y - 6.), (u, v - 6.), (u, v + 6.), (x, y + 6.)], 0.10);
        c.line(x, y - 6., u, v - 6., 0.90);
        c.line(x, y - 2., u, v - 2., 0.44);
        c.line(x, y + 6., u, v + 6., 0.64);
        c.disc(u, v, 6.6, 0.94);
        c.disc(u, v, 4.2, 0.);
        c.disc(u, v, 1.9, 0.81);
    }
    for i in 0..10 {
        let a = i as f32 * 0.41 - 0.28;
        let x = 135. + 49. * a.cos();
        let y = 147. + 21. * a.sin();
        let r = 5. + 4. * noise(i + 46);
        c.ellipse(x, y, r, 5., 0.75);
        c.ellipse(x + 0.6, y + 2., r, 4.6, 0.07);
    }
    for (x, h) in [(63., 57.), (22., 88.), (281., 42.), (309., 83.)] {
        pine(c, x, 162., h, x as u32 + 91);
    }
    for i in 0..20 {
        let x = noise(i + 662) * 320.;
        let y = 182. + 8. * noise(i + 923);
        let h = (x - 141.).abs() * 0.12 + 4.;
        c.line(x, y, x - 5., y - h, 0.51);
        c.line(x, y, x + 3., y - h * 0.65, 0.68);
    }
}

fn falls(c: &mut Canvas, t: f32) {
    // A sun tucked between the distant peaks.
    c.glow(190., 37., 60., 0.35);
    c.disc(190., 37., 19., 0.93);
    for (x, y, w) in [
        (142., 25., 73.),
        (239., 9., 87.),
        (78., 14., 87.),
        (293., 28., 70.),
    ] {
        let h = 89. - y;
        let p = |a: f32, b: f32| (x + w * a, y + h * b);
        c.poly(
            &[
                p(-1., 1.),
                p(-0.49, 0.43),
                p(-0.38, 0.47),
                p(0., 0.),
                p(0.26, 0.35),
                p(0.4, 0.32),
                p(1., 1.),
            ],
            0.04,
        );
        let d = if x < 190. { 1. } else { -1. };
        c.poly(
            &[
                p(0., 0.),
                p(0.26 * d, 0.35),
                p(0.38 * d, 0.4),
                p(0.81 * d, 1.),
                p(0.23 * d, 1.),
                p(0.07 * d, 0.51),
                p(0.11 * d, 0.44),
            ],
            0.26,
        );
        c.poly(
            &[
                p(-0.34, 0.44),
                p(0., 0.),
                p(0.27, 0.36),
                p(0.09, 0.24),
                p(0.11, 0.41),
                p(-0.07, 0.18),
                p(-0.12, 0.33),
                p(-0.14, 0.24),
            ],
            0.95,
        );
        c.line(x, y, x - w * 0.5, y + h * 0.58, 0.6);
    }
    for i in 0..9 {
        let x = (noise(i + 147) * 420. + t * (2. + noise(79 + i))).rem_euclid(420.) - 50.;
        let y = 37. + noise(i + 48) * 24.;
        c.ellipse(x, y, 24. + 12. * noise(i + 9), 1.6, 0.21);
    }
    // Forested shelf broken by vertical seams and overhanging ledges.
    for side in [-1., 1.] {
        let u = |d: f32| 164. + side * d;
        c.poly(
            &[
                (u(0.), 68.),
                (u(40.), 65.),
                (u(97.), 58.),
                (u(170.), 44.),
                (u(170.), 147.),
                (u(0.), 147.),
            ],
            0.04,
        );
        for i in 0..12 {
            let d = 36. + 11. * i as f32;
            let y = 71. - d * 0.14;
            pine(c, u(d), y, 11. + noise(64 + i) * 22., i * 17);
            let len = 18. + noise(741 + i) * 47.;
            let x = u(d);
            let seam = [
                (x, y),
                (x - side * 4., y + len * 0.28),
                (x + side * 2., y + len * 0.38),
                (x - side * 5., y + len),
            ];
            stroke(c, &seam, 0.54);
            c.poly(
                &[
                    seam[0],
                    seam[1],
                    seam[2],
                    (x + side * 7., y + len * 0.33),
                    (x + side * 9., y - 2.),
                ],
                0.24,
            );
            c.line(x, y, x + side * 12., y - 2., 0.81);
        }
        for i in 0..6 {
            let x = u(55. + i as f32 * 20.);
            let y = 91. + noise(i + 661) * 33.;
            c.poly(
                &[
                    (x, y),
                    (x + side * 23., y - 9.),
                    (x + side * 39., y + 6.),
                    (x + side * 26., 148.),
                    (x, 148.),
                ],
                0.02,
            );
            stroke(c, &[(x, 141.), (x, y), (x + side * 23., y - 9.)], 0.64);
            pine(
                c,
                x + side * 11.,
                y - 3.,
                16. + noise(i + 734) * 32.,
                i + 19,
            );
        }
    }
    // Ribbons fan outward while foamy streaks accelerate down the curtain.
    for (x, y, w, drift) in [
        (167., 65., 36., -1.),
        (136., 69., 9., -5.),
        (195., 67., 7., 6.),
    ] {
        let fall = |a: f32, f: f32| {
            (
                x + drift * f + a * w * (1. + f * f * 0.40),
                y + (145. - y) * f,
            )
        };
        c.poly(
            &[fall(-0.5, 0.), fall(0.5, 0.), fall(0.5, 1.), fall(-0.5, 1.)],
            0.34,
        );
        c.line(x - w * 0.54, y, x + w * 0.54, y, 1.);
        for side in [-0.5, 0.5] {
            stroke(c, &[fall(side, 0.), fall(side, 0.5), fall(side, 1.)], 0.78);
        }
        let count = (w * 0.63) as u32;
        for i in 0..count {
            let n = i + x as u32;
            let a = (i as f32 + 0.5) / count as f32 - 0.5;
            let age = (t * (0.75 + 0.51 * noise(n + 313)) + noise(n + 436)).fract();
            let f = age * (0.38 + 0.62 * age);
            let (x0, y0) = fall(a, f);
            let (x1, y1) = fall(a, (f + 0.17 + 0.17 * age).min(1.));
            let (u, v) = fall(a, 0.);
            c.line(u, v, x0, y0, 0.25 + noise(n + 64) * 0.46);
            c.line(x0, y0, x1, y1, 0.99);
        }
    }
    c.rect(0., 145., 320., 47., 0.);
    for i in 0..39 {
        let k = i as f32 / 39.;
        let x = 166. + (noise(i + 53) - 0.5) * (99. + 70. * k) + 4. * (t * 2. + 15. * k).cos();
        let y = 146. + k * 44.;
        let w = 3. + noise(i + 892) * 13. + 2. * (t * 3. + i as f32).sin();
        c.line(x - w, y, x + w, y, 0.75 - k * 0.4);
    }
    // Mist, airborne droplets and rings expanding across the plunge pool.
    for i in 0..14 {
        let x = 118. + i as f32 * 7. + 4. * (t * 1.8 + i as f32).cos();
        let h = 5. + 3. * (i as f32 * 2.7 + t * 2.1).sin();
        c.glow(x, 141., h + 8., 0.5);
        c.ellipse(x, 144., 9., h, 0.86);
    }
    for i in 0..21 {
        let a = (t * (1. + 0.5 * noise(i + 698)) + noise(i + 557)).fract();
        let x = 164. + (noise(i + 591) - 0.5) * (77. + a * 50.);
        c.dot(x, 143. - a * (1. - a) * (28. + noise(i + 792) * 46.), 0.97);
    }
    for i in 0..4 {
        let age = (i as f32 * 0.25 + t * 0.24).fract();
        for j in 0..35 {
            let a = j as f32 * 0.09;
            let x = 165. + (42. + 75. * age) * a.cos();
            let y = 146. + (5. + 37. * age) * a.sin();
            c.line(x - 2., y, x + 2., y, 0.94 - age * 0.73);
        }
    }
    for (edge, d) in [(0., 1.), (320., -1.)] {
        c.poly(
            &[
                (edge, 113.),
                (edge + 75. * d, 150.),
                (edge + 43. * d, 157.),
                (edge + 107. * d, 192.),
                (edge, 192.),
            ],
            0.,
        );
        for (x, y, h) in [(73., 175., 43.), (46., 155., 79.), (17., 151., 115.)] {
            pine(c, edge + d * x, y, h, x as u32 + 38);
        }
        stroke(
            c,
            &[
                (edge, 145.),
                (edge + 75. * d, 150.),
                (edge + 43. * d, 157.),
                (edge + 107. * d, 192.),
            ],
            0.55,
        );
    }
}
