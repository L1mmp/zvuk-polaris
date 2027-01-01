//! Two monochrome skies, drawn in the same 320 × 192 coordinate space as the other scenes.
use super::{Canvas, noise};

pub fn draw(c: &mut Canvas, scene: u8, time: f32) {
    if scene == 0 {
        singularity(c, time);
    } else {
        stars(c, time, true);
        voyager(c, time);
    }
}

fn stars(c: &mut Canvas, t: f32, moving: bool) {
    for n in 1..=245 {
        let depth = noise(n * 17);
        let drift = if moving {
            t * (1.8 + 14. * depth.powi(3))
        } else {
            0.
        };
        let x = (noise(n * 43) * 336. - drift).rem_euclid(336.) - 8.;
        let y = (noise(n * 37) * 206. + drift * 0.225).rem_euclid(206.) - 7.;
        let l = 0.49 + depth * 0.32 + 0.18 * (n as f32 + t * (1.2 + depth)).sin();
        if !moving {
            let (dx, dy) = (x - 160., y - 96.);
            let r = dx.hypot(dy);
            if r < 43. {
                continue;
            }
            if r < 72. {
                // Light close to the rim is stretched along the tangent.
                let f = (72. - r) * 0.0016;
                c.line(x - dy * f, y + dx * f, x + dy * f, y - dx * f, l);
                continue;
            }
        }
        if depth > 0.963 {
            let q = 3.8 * l;
            c.glow(x, y, 5., 0.28);
            c.line(x - q, y, x + q, y, l);
            c.line(x, y - q * 1.35, x, y + q * 1.35, l);
            c.dot(x, y, 1.);
        } else if depth > 0.84 {
            c.disc(x, y, 0.76, l);
        } else {
            c.dot(x, y, l);
        }
    }
}

// Bounded shear keeps the etched filaments coherent over long listening sessions.
fn plasma(x: f32, y: f32, t: f32) -> f32 {
    let r2 = x * x + y * y;
    if !(50. * 50. ..152. * 152.).contains(&r2) {
        return 0.;
    }
    let r = r2.sqrt();
    let angle = y.atan2(x) - t * 0.62 + 0.74 * (r * 0.034 - t * 0.47).sin();
    let twist = angle * 3. + r * 0.117;
    let ribbon = 0.5 + 0.5 * (twist + (angle * 5. - r * 0.24).sin()).cos();
    let ridge = 0.5 + 0.5 * (r * 0.73 + twist * 2. + 0.75 * (angle * 4.).sin()).cos();
    let grain = 0.5 + 0.5 * (r * 1.79 + angle * 10.).cos();
    let fade = ((152. - r) / 78.).min(1.) * ((r - 50.) / 5.).min(1.);
    let beam = 0.86 - 0.30 * x / r;
    let bright = 0.37 + 0.37 * ribbon + 0.52 * ridge.powi(3) + 0.23 * grain;
    fade * beam * bright
}

fn singularity(c: &mut Canvas, t: f32) {
    let sx = 320. / c.w as f32;
    let sy = 192. / c.h as f32;
    let (sin, cos) = (-0.27_f32).sin_cos();
    for j in 0..c.h {
        let dy = (j as f32 + 0.5) * sy - 96.;
        for i in 0..c.w {
            let dx = (i as f32 + 0.5) * sx - 160.;
            let (x, y) = (dx * cos + dy * sin, dy * cos - dx * sin);
            let r = (x * x + y * y).sqrt();
            let mut l = 0.;
            if (39.0..69.).contains(&r) {
                let d = (r - 41.).abs();
                let halo = 0.36 / (1. + d * d * 0.079);
                let rim = (1.92 - d * 0.94).max(0.);
                let arc = (1. - (d - 4.6).abs()).max(0.) * 0.35;
                l = (rim + halo + arc) * (0.89 - x * 0.004);
            }
            if x.abs() < 152. {
                // The far side appears above the shadow and again, compressed, below it.
                if r > 42. && y.abs() < 78. {
                    let bend = 41. * (-(x / 62.).powi(2)).exp();
                    if y < -bend {
                        l += plasma(x, (y + bend) / 0.216, t);
                    } else if y > bend {
                        l += 0.65 * plasma(x, -(y - bend) / 0.104, t);
                    }
                }
                // The near face crosses the shadow and conceals the photon ring.
                let front = y + 3.3 - 1.6 * (x * 0.017).cos();
                if (-2.0..25.).contains(&front) {
                    let light = plasma(x, front.max(0.) / 0.151, t);
                    l = l.max(light * (front + 2.).min(1.));
                }
            }
            if l > 0.02 {
                c.pixel(i, j, l.min(1.));
            }
        }
    }
    stars(c, t, false);
}

// Local axes follow the craft. Hull, foreshortened arrays and thrusters
// move together while the star field is offset by depth.
struct Ship<'a> {
    canvas: &'a mut Canvas,
    origin: (f32, f32),
}

impl Ship<'_> {
    fn project(&self, x: f32, y: f32) -> (f32, f32) {
        (
            self.origin.0 + 0.976 * x + 0.218 * y,
            self.origin.1 - 0.218 * x + 0.976 * y,
        )
    }
    fn line(&mut self, x: f32, y: f32, u: f32, v: f32, l: f32) {
        let (x, y) = self.project(x, y);
        let (u, v) = self.project(u, v);
        self.canvas.line(x, y, u, v, l);
    }
    fn plate<const N: usize>(&mut self, outline: [(f32, f32); N], l: f32) {
        let shape = outline.map(|(x, y)| self.project(x, y));
        self.canvas.poly(&shape, l);
    }
    fn panel(&mut self, side: f32, t: f32) {
        // The two wings share a rotating spar that runs through the hull.
        let pos = |u: f32, v: f32| (u - 3. + side * v * 0.25, v * side);
        for x in [-7., -4., 4., 7.] {
            let (a, b) = pos(x, 13.);
            let (d, e) = pos(x, 83.);
            self.line(a, b, d, e, 0.82);
        }
        for k in 0..3 {
            let v = 25. + 20. * k as f32;
            for u in [-46., 2.] {
                self.plate(
                    [
                        pos(u, v),
                        pos(u + 44., v),
                        pos(u + 44., v + 17.),
                        pos(u, v + 17.),
                    ],
                    0.07,
                );
                for i in 0..=8 {
                    let x = u + 5.5 * i as f32;
                    let (a, b) = pos(x, v);
                    let (d, e) = pos(x, v + 17.);
                    let flare = ((t * 1.24 + x * 0.056 + side * v * 0.022).cos().max(0.)).powi(10);
                    self.line(
                        a,
                        b,
                        d,
                        e,
                        if i % 4 == 0 {
                            0.92
                        } else {
                            0.33 + 0.62 * flare
                        },
                    );
                }
                for i in 0..=4 {
                    let y = v + 4.25 * i as f32;
                    let (a, b) = pos(u, y);
                    self.line(a, b, a + 44., b, if i % 4 == 0 { 0.97 } else { 0.41 });
                }
            }
        }
    }
    fn engine(&mut self, y: f32, t: f32) {
        let phase = y + t * 9.;
        let length = 50. + 6. * phase.sin();
        let (x0, y0) = self.project(-98., y);
        self.canvas.glow(x0, y0, 14., 0.64);
        for i in -3..=3 {
            let off = i as f32;
            let end = -97. - length * (1. - off.abs() * 0.16) + 4. * (phase + off * 2.).sin();
            self.line(
                -97.,
                y + off * 1.6,
                end,
                y + off * 0.7,
                0.95 - off.abs() * 0.22,
            );
        }
        for n in 0..14 {
            let age = (t * 1.8 + noise(n + 96)).fract();
            let x = -97. - age * 64.;
            let dy = (noise(n + 27) - 0.5) * (8. + 11. * age);
            self.line(x, y + dy, x - 3., y + dy, 1. - age * 0.9);
        }
        self.plate(
            [
                (-98., y - 7.),
                (-78., y - 4.),
                (-78., y + 4.),
                (-98., y + 7.),
            ],
            0.24,
        );
        self.line(-98., y - 7., -79., y - 4., 1.);
        self.line(-98., y + 7., -79., y + 4., 0.74);
        self.line(-98., y - 7., -98., y + 7., 1.);
        for i in 0..4 {
            let x = -94. + i as f32 * 4.;
            let h = 6. - i as f32 * 0.55;
            self.line(x, y - h, x, y + h, 0.76);
        }
    }
}

fn voyager(c: &mut Canvas, t: f32) {
    let mut s = Ship {
        canvas: c,
        origin: (169. + 4. * (t * 0.49).sin(), 96. + 4. * (t * 0.74).sin()),
    };
    s.panel(-1., t);
    s.panel(1., t);
    for y in [-16., 0., 16.] {
        s.engine(y, t);
    }

    // Engine cowling, tapered service module and ridged radiators.
    s.plate(
        [
            (-81., -21.),
            (-55., -21.),
            (-39., -13.),
            (32., -13.),
            (32., 14.),
            (-39., 14.),
            (-54., 22.),
            (-81., 22.),
        ],
        0.12,
    );
    s.plate(
        [
            (-81., -21.),
            (-55., -21.),
            (-39., -13.),
            (32., -13.),
            (32., -7.),
            (-40., -7.),
            (-65., -12.),
            (-81., -12.),
        ],
        0.74,
    );
    s.line(-81., -21., -55., -21., 1.);
    s.line(-81., 22., -54., 22., 0.87);
    s.line(-54., 22., -39., 14., 0.94);
    s.line(-39., 14., 32., 14., 0.82);
    for i in 0..8 {
        let x = -81. + i as f32 * 4.32;
        s.line(x, -19., x + 2., 18., 0.88);
        s.line(x + 2., -19., x + 4., 18., 0.07);
    }
    for y in [-6., 7.] {
        s.line(-49., y, 33., y, 0.86);
    }
    for i in 0..5 {
        let x = -45. + i as f32 * 15.;
        s.line(x, 6., x + 15., -6., 0.9);
        s.line(x, -6., x + 15., 6., 0.56);
        s.line(x, -11., x, 12., 0.96);
    }
    // Raised observation bridge, dark canopy and seam lines.
    s.plate(
        [
            (22., -10.),
            (37., -20.),
            (78., -20.),
            (111., -7.),
            (124., 1.),
            (101., 10.),
            (78., 16.),
            (37., 16.),
            (22., 11.),
        ],
        0.38,
    );
    s.plate(
        [
            (22., -10.),
            (37., -20.),
            (78., -20.),
            (111., -7.),
            (124., 1.),
            (94., -3.),
            (35., -4.),
        ],
        0.92,
    );
    s.plate([(62., -17.), (78., -17.), (103., -7.), (69., -7.)], 0.);
    s.line(78., -17., 84., -7., 0.86);
    s.line(90., -13., 94., -7., 0.86);
    s.plate(
        [
            (36., 5.),
            (102., 4.),
            (124., 1.),
            (101., 10.),
            (78., 16.),
            (37., 16.),
        ],
        0.09,
    );
    s.line(37., 16., 78., 16., 0.9);
    s.line(78., 16., 124., 1., 0.91);
    s.line(35., -2., 115., 0., 0.96);
    for x in [28., 32., 38., 54.] {
        s.line(x, -13., x, 13., 0.95);
    }
    for i in 0..8 {
        let x = 43. + i as f32 * 6.;
        s.line(x, 5., x + 2., 5., 1.);
    }
    // Twin aerials with an independently pulsing navigation lamp.
    s.line(42., -20., 44., -38., 0.96);
    s.line(44., -38., 52., -20., 0.83);
    s.line(117., 0., 137., 0., 0.85);
    let (x, y) = s.project(44., -38.);
    let pulse = (0.5 + 0.5 * (t * 3.1).cos()).powi(4);
    s.canvas.glow(x, y, 7., pulse * 0.63);
    s.canvas.disc(x, y, 1.35, 0.98);
}
