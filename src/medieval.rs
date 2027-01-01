use super::{Canvas, noise};
use std::f32::consts::TAU;

pub fn draw(c: &mut Canvas, scene: u8, time: f32) {
    let castle = scene == 0;
    for i in 0..87 {
        let x = 4. + noise(i + 12) * 312.;
        let y = 4. + noise(i + 111) * 119.;
        let light = 0.56 + 0.38 * (time * 1.6 + i as f32 * 2.7).cos();
        if i % 16 == 0 {
            c.line(x - 2., y, x + 2., y, light);
            c.line(x, y - 3., x, y + 3., light);
        }
        c.dot(x, y, light);
    }
    if castle {
        citadel(c, time)
    } else {
        relic(c, time)
    }
}

fn outline(c: &mut Canvas, points: &[(f32, f32)], light: f32) {
    for pair in points.windows(2) {
        let [(x, y), (u, v)] = [pair[0], pair[1]];
        c.line(x, y, u, v, light);
    }
}

fn fir(c: &mut Canvas, x: f32, y: f32, h: f32) {
    c.line(x, y, x, y - h, 0.28);
    for j in 0..5 {
        let top = y - h + h * j as f32 * 0.15;
        let w = h * (0.075 + 0.026 * j as f32);
        let edge = top + h * 0.31;
        c.poly(
            &[(x - w, edge), (x, top), (x + w, edge), (x, edge - h * 0.07)],
            0.,
        );
        c.line(x, top, x + w, edge, 0.40);
    }
}

fn fog(c: &mut Canvas, base: f32, time: f32) {
    for i in 0..22 {
        let y = base + noise(i + 782) * 21.;
        let x = (time * (1.9 + noise(i + 572) * 4.) + noise(i + 428) * 400.).rem_euclid(400.) - 40.;
        c.ellipse(
            x,
            y,
            9. + noise(235 + i) * 28.,
            0.6 + noise(i + 425) * 1.3,
            0.12 + 0.17 * noise(934 + i),
        );
    }
}

fn citadel(c: &mut Canvas, t: f32) {
    c.glow(244., 62., 73., 0.25);
    c.disc(246., 45., 25., 0.96);
    c.disc(235., 36., 25., 0.);
    c.glow(224., 44., 32., 0.13);
    fog(c, 65., t);
    // Distant crags and moonlit fog behind the keep.
    for i in 0..13 {
        let x = i as f32 * 27.;
        let y = 78. + noise(i + 395) * 47.;
        c.poly(&[(x - 51., 148.), (x, y), (x + 50., 148.)], 0.06);
        c.poly(
            &[
                (x + 4., y + 17.),
                (x, y),
                (x + 29., y * 0.55 + 66.),
                (x + 12., y + 15.),
                (x + 17., y + 29.),
            ],
            0.32,
        );
    }
    c.glow(140., 101., 92., 0.32);
    fog(c, 116., -t + 180.);
    for (x, y, w, flag) in [
        (150., 20., 29., true),
        (116., 43., 23., false),
        (181., 36., 20., false),
        (93., 59., 18., true),
        (211., 63., 19., true),
    ] {
        tower(c, x, y, w, flag, t);
    }
    // Front curtain wall, merlons and a lancet gate.
    c.rect(103., 95., 98., 28., 0.03);
    for j in 0..12 {
        let x = 103. + j as f32 * 8.45;
        c.rect(x, 89., 4.7, 7., 0.36);
        c.line(x + 4., 89., x + 4., 95., 0.92);
        c.line(x, 99., x, 119., 0.16);
    }
    c.line(103., 95., 201., 95., 0.88);
    c.line(103., 99., 201., 99., 0.36);
    for side in [-1., 1.] {
        for i in 0..3 {
            let x = 150. + side * (24. + 9. * i as f32);
            c.rect(x, 104., 2.2, 6., 0.65);
        }
    }
    for (w, l) in [(16., 0.65), (13., 0.), (9., 0.9)] {
        let y = 109. - w;
        c.poly(
            &[
                (150. - w, 123.),
                (150. - w, 108.),
                (150., y),
                (150. + w, 108.),
                (150. + w, 123.),
            ],
            l,
        );
    }
    for i in -1..=1 {
        let x = 150. + i as f32 * 4.;
        c.line(x, 103., x, 112., 0.);
    }
    c.glow(150., 116., 22., 0.42 + 0.1 * (t * 2.6).sin());

    let ridge = [
        (3., 190.),
        (34., 175.),
        (46., 152.),
        (69., 145.),
        (81., 122.),
        (104., 116.),
        (124., 123.),
        (173., 123.),
        (202., 115.),
        (224., 120.),
        (231., 141.),
        (255., 147.),
        (269., 169.),
        (314., 192.),
    ];
    c.poly(&ridge, 0.025);
    outline(c, &ridge, 0.71);
    for (i, &(x, y)) in ridge.iter().enumerate().take(ridge.len() - 1).skip(1) {
        let dx = if x < 150. { -1. } else { 1. };
        for k in 0..5 {
            let offset = k as f32 * 2.;
            let run = 10. + noise((i * 5 + k) as u32) * 23.;
            c.line(
                x - offset * dx,
                y + offset,
                x + (run * 0.49 - offset) * dx,
                (y + run).min(191.),
                0.48 - 0.085 * k as f32,
            );
        }
    }
    // Steps wind towards the viewer as their treads grow wider.
    for i in 0..19 {
        let k = i as f32 / 19.;
        let y = 123. + 68. * k.powf(1.34);
        let x = 150. + (k * 6.6).sin() * (7. + 21. * k);
        let w = 6. + 21. * k;
        c.line(x - w, y, x + w, y, 0.87 - 0.47 * k);
        c.line(x - w - 2., y + 1., x - w, y + 1., 0.76);
    }
    for side in [-1., 1.] {
        for j in 0..7 {
            let i = j as f32;
            fir(
                c,
                160. + side * (153. - 12. * i),
                185. + (3. * i).sin() * 5.,
                (65. - i * 7.) * (0.55 + noise(j + 15) * 0.6),
            );
        }
    }
    for i in 0..5 {
        let n = i as f32;
        let x = (19. * t + 54. + n * 9.).rem_euclid(350.) - 15.;
        let y = 46. + 10. * (n * 2.2).sin() + 7. * (t * 0.86 + n).sin();
        let wing = (t * 8. + n * 2.7).sin() * 3.;
        let l = if (x - 246.).hypot(y - 45.) < 24. {
            0.
        } else {
            0.87
        };
        outline(
            c,
            &[
                (x - 4., y - wing),
                (x - 2., y - 1.),
                (x, y + 1.),
                (x + 2., y - 1.),
                (x + 4., y - wing),
            ],
            l,
        );
    }
}

fn tower(c: &mut Canvas, x: f32, top: f32, w: f32, flag: bool, t: f32) {
    let a = w * 0.5;
    let y = top + w * 1.17;
    c.rect(x - a, y, w, 124. - y, 0.025);
    c.rect(x + 0.22 * w, y, 0.28 * w, 124. - y, 0.26);
    c.line(x + a, y, x + a, 122., 0.84);
    c.line(x - a, y, x - a, 122., 0.49);
    let spire = [
        (x - a - 4., y),
        (x - a * 0.5, y - 10.),
        (x, top),
        (x + a * 0.5, y - 10.),
        (x + a + 4., y),
    ];
    c.poly(&spire, 0.);
    c.poly(
        &[
            (x, top),
            (x + 0.5 * a, y - 10.),
            (x + a + 4., y),
            (x + 2., y),
        ],
        0.43,
    );
    outline(c, &spire, 0.93);
    c.line(x - a - 3., y, x + a + 3., y, 0.96);
    c.line(x - a, y + 4., x + a, y + 4., 0.58);
    c.line(x, top, x, top - 12., 0.89);
    if flag {
        for i in 0..22 {
            let dx = i as f32;
            let start = top - 12. + (dx * 0.32 - t * 3.2 + x).sin() * dx * 0.12;
            c.line(x + dx, start, x + dx, start + 6.6 - dx * 0.26, 0.82);
        }
    }
    for k in 0..3 {
        let q = y + 10. + k as f32 * 13.;
        if q + 6. > 119. {
            break;
        }
        for side in [-1., 1.] {
            let u = x + side * w * 0.17;
            let light = 0.71 + 0.26 * (x + side + t * 2.8 + q).sin();
            c.rect(u - 1.5, q, 3., 6., light);
            c.line(u, q - 2., u, q + 1., light);
            c.glow(u, q + 2., 5., light * 0.36);
        }
    }
}

fn relic(c: &mut Canvas, t: f32) {
    c.glow(160., 76., 82., 0.22);
    // Two broken, counter-rotating engraved rings.
    for (r, spin) in [(56., -0.065), (63., 0.041)] {
        let point = |a: f32, d: f32| (160. + a.cos() * d, 81. + a.sin() * d);
        for i in 0..96 {
            let a = i as f32 * TAU / 96. + spin * t;
            if i % 8 < 6 {
                let (x, y) = point(a, r);
                let (u, v) = point(a + TAU / 96., r);
                c.line(x, y, u, v, 0.38);
            } else if i % 8 == 6 {
                let (x, y) = point(a + TAU / 96., r);
                c.disc(x, y, 1.3, 0.8);
            }
        }
    }
    for side in [-1., 1.] {
        for i in 0..9 {
            let x = 160. + side * (149. - 12. * i as f32);
            fir(
                c,
                x,
                174.,
                (143. - (x - 160.).abs()) * 0.23 + 19. + noise(360 + i) * 43.,
            );
        }
        brazier(c, 160. + side * 97., 134., t);
    }
    fog(c, 145., t);
    // Broad steel blade with a dark fuller and alternating etched lozenges.
    c.rect(150., 70., 20., 91., 0.);
    c.rect(151., 71., 18., 90., 0.93);
    c.rect(153., 71., 7., 90., 0.37);
    c.rect(157., 71., 6., 90., 0.);
    for j in 0..5 {
        let y = 85. + j as f32 * 12.;
        outline(
            c,
            &[
                (160., y),
                (162., y + 4.),
                (160., y + 8.),
                (158., y + 4.),
                (160., y),
            ],
            0.77,
        );
    }
    c.rect(154., 23., 12., 44., 0.05);
    for i in 0..6 {
        let y = 28. + i as f32 * 5.7;
        c.line(155., y, 165., y - 4., 0.89);
        c.line(155., y - 4., 165., y, 0.43);
    }
    for side in [-1., 1.] {
        let u = |d: f32| 160. + side * d;
        c.line(u(6.), 24., u(6.), 64., 0.94);
        let wing = [
            (u(5.), 63.),
            (u(21.), 60.),
            (u(42.), 47.),
            (u(39.), 57.),
            (u(50.), 53.),
            (u(42.), 67.),
            (u(23.), 71.),
            (u(9.), 80.),
            (u(5.), 63.),
        ];
        c.poly(&wing, 0.05);
        outline(c, &wing, 1.);
        for i in 0..4 {
            let s = i as f32;
            c.line(
                u(9. + s * 5.),
                68. + s * 0.4,
                u(36. + s * 2.),
                54. + s * 3.,
                0.84,
            );
        }
        c.disc(u(45.), 67., 3., 1.);
        c.disc(u(45.), 67., 1.4, 0.);
    }
    for (y, r) in [(18., 10.), (68., 15.)] {
        for (f, l) in [(1., 1.), (0.82, 0.), (0.53, 0.82)] {
            c.poly(
                &[
                    (160., y - r * f),
                    (160. + r * f, y),
                    (160., y + r * f),
                    (160. - r * f, y),
                ],
                l,
            );
        }
        c.glow(160., y, r, 0.32 + 0.18 * (t * 2.5).sin());
    }
    let rock = [
        (42., 192.),
        (75., 173.),
        (103., 168.),
        (124., 146.),
        (151., 141.),
        (160., 147.),
        (173., 139.),
        (195., 145.),
        (211., 161.),
        (232., 168.),
        (242., 181.),
        (276., 192.),
    ];
    c.poly(&rock, 0.02);
    outline(c, &rock, 0.98);
    for &(x, y) in &rock[1..rock.len() - 1] {
        let d = if x < 160. { -1. } else { 1. };
        c.poly(
            &[(x, y), (x + d * 20., y + 29.), (x - d * 5., y + 10.)],
            0.29,
        );
        c.line(x, y, x + d * 16., y + 31., 0.54);
    }
    outline(
        c,
        &[
            (160., 145.),
            (147., 155.),
            (159., 164.),
            (138., 180.),
            (143., 192.),
        ],
        1.,
    );
    outline(c, &[(147., 155.), (136., 157.), (122., 168.)], 0.83);
    outline(
        c,
        &[
            (160., 145.),
            (173., 159.),
            (171., 166.),
            (190., 170.),
            (202., 182.),
        ],
        0.85,
    );
    let glint = 0.5 + 0.5 * (t * 2.).sin();
    c.glow(160., 144., 28., 0.32 + glint * 0.5);
    let y = 136. - (t * 19.).rem_euclid(50.);
    c.glow(168., y, 10., 0.52);
    c.line(160., y, 176., y, 0.91);
    c.line(168., y - 6., 168., y + 6., 1.);
}

fn brazier(c: &mut Canvas, x: f32, y: f32, t: f32) {
    let t = t + x;
    c.glow(x, y - 9., 28., 0.41 + 0.09 * (t * 6.).sin());
    for j in -2..=2 {
        let d = j as f32;
        let h = 24. - d.abs() * 5. + 5. * (t * 4. + 2. * d).cos();
        let mid = x + d * 4.;
        let tip = mid + 5. * (t * 3. + d).sin();
        c.poly(
            &[
                (mid - 4., y),
                (mid - 3., y - h * 0.4),
                (tip, y - h),
                (mid + 3., y - h * 0.4),
                (mid + 4., y),
            ],
            0.79,
        );
        c.line(mid, y, tip, y - h * 0.64, 1.);
    }
    for i in 0..13 {
        let age = (noise(i + 406) + t * (0.29 + 0.16 * noise(i + 821))).fract();
        let dx = (noise(i + 79) - 0.5) * (12. + 23. * age);
        c.dot(
            x + dx + 3. * (t * 1.9 + 8. * age).sin(),
            y - 16. - age * 58.,
            1. - age * 0.68,
        );
    }
    c.rect(x - 4., y + 9., 8., 38., 0.);
    c.line(x + 3., y + 10., x + 3., y + 37., 0.7);
    c.poly(
        &[
            (x - 15., y),
            (x + 15., y),
            (x + 6., y + 12.),
            (x - 6., y + 12.),
        ],
        0.08,
    );
    c.line(x - 15., y, x + 15., y, 0.98);
    for i in -2..=2 {
        let d = i as f32;
        c.line(x + d * 5., y + 2., x + d * 2., y + 10., 0.76);
    }
    c.line(x - 6., y + 13., x + 6., y + 13., 0.83);
}
