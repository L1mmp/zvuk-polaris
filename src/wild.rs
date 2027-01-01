//! Two small woodcuts for the Braille stage. All the patterns use stable seeds.
use super::{Canvas, noise};

pub fn draw(c: &mut Canvas, scene: u8, time: f32) {
    if scene == 0 {
        lake(c, time)
    } else {
        moth(c, time)
    }
}

fn stars(c: &mut Canvas, height: f32, t: f32) {
    for i in 0..78 {
        let x = 5. + noise(i * 3 + 1) * 310.;
        let y = 4. + noise(i * 3 + 2) * (height - 8.);
        let light = 0.63 + 0.34 * (noise(i * 3 + 3) * 21. + t * 1.1).cos();
        if i % 17 == 0 {
            c.line(x - 2., y, x + 2., y, light);
            c.line(x, y - 3., x, y + 3., light);
        }
        c.dot(x, y, light);
    }
}

fn pine(c: &mut Canvas, x: f32, base: f32, h: f32, seed: u32) {
    let top = base - h;
    let lit_side = if x < 198. { 1. } else { -1. };
    c.line(x, top, x, base, 0.07);
    for i in 0..6 {
        let n = i as f32;
        let y = top + h * n * 0.117;
        let r = h * (0.05 + 0.026 * n);
        let a = x - r * (0.8 + 0.4 * noise(seed + i));
        let b = x + r * (0.8 + 0.4 * noise(seed + 12 + i));
        let foot = y + h * 0.34;
        c.poly(&[(x, y), (a, foot), (x, foot - h * 0.032), (b, foot)], 0.);
        let tip = if lit_side > 0. { b } else { a };
        c.line(x, y, tip, foot, 0.46 + noise(seed + i * 3) * 0.41);
        if h > 45. {
            c.line(x, y + 0.12 * h, 2. * x - tip, foot, 0.31);
            c.line(tip, foot, tip - lit_side * r * 0.35, foot - h * 0.025, 0.69);
        }
    }
}

fn lake(c: &mut Canvas, t: f32) {
    stars(c, 99., t);
    c.glow(198., 53., 74., 0.36);
    c.glow(198., 53., 44., 0.55);
    c.disc(198., 53., 31., 1.);
    for (x, y, r) in [
        (182., 45., 6.),
        (191., 37., 5.),
        (208., 45., 9.),
        (207., 62., 4.),
        (217., 55., 5.),
        (189., 71., 6.),
    ] {
        c.disc(x, y, r, 0.78);
    }
    // Narrow clouds cross at three different depths.
    for i in 0..5 {
        let mid = (i as f32 * 91. + t * (1.9 + noise(i as u32 + 9) * 2.)).rem_euclid(450.) - 65.;
        let y = [27., 54., 19., 66., 38.][i];
        for j in 0..7 {
            let seed = i as u32 * 37 + j;
            let x = mid + 9. * (j as f32 - 3.);
            let dy = 2.8 * noise(seed + 9);
            let r = 9. + 14. * noise(seed + 7);
            c.ellipse(x, y + dy, r, 1. + 2. * noise(seed), 0.07);
            c.line(x - r, y + dy + 2., x + r * 0.8, y + dy + 2., 0.32);
        }
    }
    // A snow line, long lit ridges and short cuts across the ridge faces.
    for (x, y, w, side) in [
        (134., 66., 62., 1.),
        (253., 58., 67., -1.),
        (72., 35., 94., 1.),
        (24., 73., 58., 1.),
        (302., 74., 59., -1.),
    ] {
        let h = 121. - y;
        let at = |u: f32, v: f32| (x + u * w * side, y + v * h);
        c.poly(
            &[
                at(-1., 1.),
                at(-0.67, 0.54),
                at(-0.53, 0.61),
                at(-0.22, 0.24),
                at(-0.17, 0.26),
                at(0., 0.),
                at(0.23, 0.29),
                at(0.32, 0.28),
                at(0.51, 0.59),
                at(0.59, 0.58),
                at(1., 1.),
            ],
            0.06,
        );
        c.poly(
            &[
                at(0., 0.),
                at(0.23, 0.29),
                at(0.32, 0.28),
                at(0.51, 0.59),
                at(0.59, 0.58),
                at(1., 1.),
                at(0.15, 1.),
                at(0.02, 0.46),
                at(0.11, 0.41),
            ],
            0.31,
        );
        c.poly(
            &[
                at(-0.42, 0.49),
                at(-0.19, 0.22),
                at(-0.16, 0.25),
                at(0., 0.),
                at(0.25, 0.32),
                at(0.11, 0.24),
                at(0.18, 0.44),
                at(0.01, 0.18),
                at(-0.11, 0.44),
                at(-0.07, 0.2),
            ],
            0.94,
        );
        c.poly(
            &[
                at(0.31, 0.28),
                at(0.5, 0.58),
                at(0.36, 0.5),
                at(0.44, 0.72),
                at(0.19, 0.39),
            ],
            0.76,
        );
        for n in 0..11 {
            let u = 0.08 + n as f32 * 0.042;
            let (ax, ay) = at(u, u + 0.1);
            let (bx, by) = at(u + 0.07 + 0.14 * noise(n), u + 0.39);
            c.line(ax, ay, bx, by, if n % 2 == 0 { 0. } else { 0.77 });
        }
    }
    // The distant forest meets the water at y=122.
    c.rect(0., 114., 320., 9., 0.19);
    for i in 0..105 {
        let x = i as f32 * 3.1;
        let h = 6. + noise(i + 18) * 13. + ((198. - x) / 42.).powi(2);
        c.poly(&[(x - 3., 121.), (x, 121. - h), (x + 3., 121.)], 0.);
        c.line(x, 121. - h, x + 2., 120., 0.42);
    }
    c.line(0., 122., 320., 122., 0.73);
    for i in 0..125 {
        let y = 124. + 66. * noise(i + 75);
        let x = 32. + noise(i + 109) * 250. + (t + y).sin() * 3.;
        c.line(
            x,
            y,
            x + noise(i + 347) * 17.,
            y,
            0.13 + 0.3 * noise(i + 222),
        );
    }
    // Break the reflection into ripples. Near waves are longer and less bright.
    for i in 0..39 {
        let z = i as f32 / 39.;
        let phase = t * 1.65 + i as f32 * 17.4;
        let x = 198. + (noise(i + 36) - 0.5) * (18. + 58. * z) + phase.cos() * 4.;
        let r = 4. + noise(i + 70) * (9. + 11. * z) + 3. * phase.sin();
        let y = 123. + z * 67. + 0.7 * phase.sin();
        c.line(x - r, y, x + r, y, 1. - 0.45 * z);
    }
    for (edge, d) in [(0., 1.), (320., -1.)] {
        let width = if d > 0. { 142. } else { 86. };
        c.poly(&[(edge, 106.), (edge + d * width, 134.), (edge, 146.)], 0.);
        for i in 0..15 {
            let z = i as f32 / 15.;
            pine(
                c,
                edge + d * (1. - z) * width,
                134. - z * 2.,
                9. + z * z * 51. + noise(i + 72) * 7.,
                i * 75,
            );
        }
        c.line(edge, 138., edge + d * width, 134., 0.65);
        c.poly(
            &[
                (edge, 146.),
                (edge + d * 47., 162.),
                (edge + d * width * 0.9, 192.),
                (edge, 192.),
            ],
            0.,
        );
        pine(c, edge + d * 44., 166., 64., 87);
        pine(c, edge + d * 16., 158., 94., 147);
        pine(c, edge + d * 71., 181., 45., 240);
    }
    for (offset, dy, size) in [
        (0., 0., 6.),
        (-17., -6., 4.),
        (-28., 2., 4.6),
        (-16., 10., 3.8),
    ] {
        let x = (t * 8. + 219.).rem_euclid(390.) - 31. + offset;
        let y = 48. + dy + 4. * (t * 0.69).sin();
        let l = if (x - 198.).hypot(y - 53.) < 31. {
            0.
        } else {
            0.92
        };
        let beat = (t * 4.5 + dy).sin();
        for s in [-1., 1.] {
            c.line(x, y, x + s * size * 0.52, y - size * 0.35, l);
            c.line(
                x + s * size * 0.52,
                y - size * 0.35,
                x + s * size,
                y - size * beat * 0.59,
                l,
            );
        }
    }
}

fn wings(c: &mut Canvas, side: f32, bob: f32, t: f32) {
    // Both wings hinge on the same axis. Trailing edges move slightly later.
    for lower in [true, false] {
        let phase = t * 2.35 + (0.74 * t).sin() - if lower { 0.37 } else { 0. };
        let fold = (phase.sin() * 0.5 + 0.5).powi(2);
        let scale = 1. - fold * 0.32;
        let point = |(x, y): (f32, f32)| (160. + side * x * scale, y + bob - fold * x * 0.064);
        let line = |c: &mut Canvas, a, b, light| {
            let (ax, ay) = point(a);
            let (bx, by) = point(b);
            c.line(ax, ay, bx, by, light);
        };
        let oval = |c: &mut Canvas, p, rx: f32, ry, light| {
            let (x, y) = point(p);
            c.ellipse(x, y, rx * scale, ry, light);
        };
        if lower {
            let edge = [
                (7., 86.),
                (102., 74.),
                (108., 104.),
                (99., 119.),
                (86., 120.),
                (89., 130.),
                (76., 137.),
                (66., 138.),
                (68., 152.),
                (86., 176.),
                (78., 178.),
                (56., 157.),
                (47., 143.),
                (30., 141.),
                (11., 120.),
            ];
            c.poly(&edge.map(point), 0.38);
            for pair in edge.windows(2) {
                line(c, pair[0], pair[1], 0.94)
            }
            for p in [
                (100., 111.),
                (80., 128.),
                (59., 136.),
                (37., 136.),
                (22., 123.),
            ] {
                line(c, (9., 89.), p, 0.);
                oval(c, p, 5., 5., 0.);
                oval(c, p, 2.4, 2., 0.93);
            }
            line(c, (55., 135.), (66., 157.), 0.86);
            oval(c, (53., 111.), 19., 16., 0.);
            oval(c, (53., 111.), 13., 11., 0.96);
            oval(c, (54., 107.), 11., 10., 0.);
            oval(c, (54., 106.), 3., 3., 1.);
        } else {
            let edge = [
                (5., 80.),
                (30., 60.),
                (68., 40.),
                (111., 25.),
                (141., 22.),
                (134., 38.),
                (127., 44.),
                (130., 49.),
                (124., 64.),
                (115., 69.),
                (115., 76.),
                (105., 88.),
                (92., 89.),
                (72., 98.),
                (45., 95.),
                (36., 100.),
                (8., 93.),
            ];
            c.poly(&edge.map(point), 0.19);
            for pair in edge.windows(2) {
                line(c, pair[0], pair[1], 1.)
            }
            c.poly(
                &[(8., 82.), (67., 44.), (101., 34.), (65., 51.), (32., 74.)].map(point),
                0.74,
            );
            for (n, p) in [
                (133., 27.),
                (124., 40.),
                (120., 55.),
                (113., 65.),
                (104., 79.),
                (91., 83.),
                (72., 92.),
                (49., 90.),
                (36., 94.),
            ]
            .into_iter()
            .enumerate()
            {
                line(c, (7., 89.), p, 0.68);
                let center = (p.0 * 0.88, 88. + (p.1 - 88.) * 0.88);
                oval(c, center, 5., 4., 0.);
                if n % 2 == 1 {
                    oval(c, center, 2.5, 2., 1.)
                }
            }
            // Concentric ocellus with an elongated pupil and a bifurcated highlight.
            oval(c, (68., 66.), 30., 21., 0.);
            oval(c, (68., 66.), 24., 18., 0.65);
            oval(c, (68., 66.), 20., 14., 0.);
            oval(c, (68., 66.), 13., 12., 0.91);
            oval(c, (68., 66.), 5., 12., 0.);
            oval(c, (61., 61.), 3., 3., 1.);
            line(c, (55., 65.), (82., 65.), 0.77);
            line(c, (25., 86.), (43., 78.), 0.88);
            line(c, (25., 86.), (46., 89.), 0.91);
            oval(c, (108., 42.), 6., 5., 1.);
            oval(c, (106., 44.), 5., 4., 0.);
        }
    }
}

fn moth(c: &mut Canvas, t: f32) {
    let bob = 2.7 * (1.33 * t).sin();
    stars(c, 192., t);
    // An interrupted halo behind the shoulders and a guiding star above them.
    c.disc(160., 94., 77., 0.62);
    c.disc(160., 94., 75., 0.);
    c.disc(160., 94., 68., 0.28);
    c.disc(160., 94., 66., 0.);
    c.glow(160., 93., 86., 0.12);
    c.glow(160., 28., 21., 0.45);
    c.poly(
        &[
            (160., 9.),
            (163., 24.),
            (174., 28.),
            (163., 31.),
            (160., 45.),
            (157., 31.),
            (146., 28.),
            (157., 24.),
        ],
        1.,
    );
    for s in [-1., 1.] {
        wings(c, s, bob, t);
        // Feathered antenna follows a curved spine. Motion increases at the tip.
        let spine = |v: f32| {
            let bend = 4. * v * v * (2. * t + s).sin();
            (
                160. + s * (4. + 45. * v.powf(1.45) + bend),
                bob + 66. - 58. * v + 22. * v * v + bend,
            )
        };
        let mut last = spine(0.);
        for i in 1..=15 {
            let v = i as f32 / 15.;
            let (x, y) = spine(v);
            let width = 7. * (std::f32::consts::PI * v).sin();
            c.line(last.0, last.1, x, y, 0.94);
            c.line(x, y, x + s * width, y + width * 0.8, 0.78);
            c.line(x, y, x + s * width * 0.3, y - width, 0.57);
            last = (x, y);
        }
        c.disc(last.0, last.1, 2.1, 1.);
        c.line(160. + s * 5., 102. + bob, 160. + s * 18., 132. + bob, 0.82);
        c.line(160. + s * 18., 132. + bob, 160. + s * 17., 150. + bob, 0.82);
    }
    for i in (0..8).rev() {
        let y = 104. + bob + i as f32 * 5.3;
        let r = 7.8 - i as f32 * 0.74;
        c.ellipse(160., y, r + 2., 6., 0.);
        c.ellipse(160., y, r, 4.5, 0.72);
    }
    c.ellipse(160., 87. + bob, 13., 21., 0.);
    c.ellipse(160., 87. + bob, 10., 18., 0.76);
    c.ellipse(160., 84. + bob, 6., 13., 0.);
    c.disc(160., 85. + bob, 3.8, 1.);
    c.disc(160., 65. + bob, 9., 0.);
    c.disc(160., 65. + bob, 7., 0.42);
    for x in [154., 166.] {
        c.disc(x, 64. + bob, 2.9, 1.)
    }
    for i in 0..15 {
        let phase = noise(173 + i) * 18. + 1.9 * t;
        let x = 160.
            + if i % 2 == 0 { 1. } else { -1. }
                * (78. + 64. * noise(i + 105) + 9. * (phase * 0.4).sin());
        let y = 109. + 60. * noise(i + 52) + 12. * (phase * 0.6).cos();
        let l = 0.56 + 0.43 * phase.sin();
        c.glow(x, y, 7., l * 0.72);
        c.disc(x, y, 1.3, l);
    }
}
