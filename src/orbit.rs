//! Orthographic projection on the 2 × 4 dots of each Braille cell.
use super::MASK;
use std::f32::consts::TAU;

const RADIUS: f32 = 0.56;

const RES: usize = 1024;
const LATITUDES: usize = 96;
const LANES: usize = 7;
const PERIOD: f32 = 19.;

// Each projected dot samples a latitude of the sphere or an annulus.
struct Dot {
    cell: usize,
    mask: u8,
    strip: usize,
    azimuth: usize,
    cutoff: u8,
}
#[derive(Default)]
pub(super) struct Orbit {
    dots: Vec<Dot>,
    fixed: Vec<u8>,
    bits: Vec<u8>,
    strips: Vec<[u8; RES]>,
    cols: usize,
    tilt: (f32, f32),
    opening: f32,
    variant: u32,
    last_time: Option<f64>,
    elapsed: f64,
    tick: Option<u64>,
}

fn lane(radius: f32) -> Option<usize> {
    match radius {
        0.73..0.788 => Some(0),
        0.805..0.87 => Some(1),
        0.879..0.957 => Some(2),
        0.96..1.07 => Some(3),
        1.12..1.207 => Some(4),
        1.21..1.298 => Some(5),
        1.332..1.38 => Some(6),
        _ => None,
    }
}
const RADII: [f32; LANES] = [0.759, 0.837, 0.917, 1.015, 1.164, 1.254, 1.356];
fn orbit_period(distance: f32) -> f32 {
    9.5 * distance.powf(1.5)
}
fn noise(mut n: u32) -> f32 {
    n ^= n >> 16;
    n = n.wrapping_mul(0x7feb352d);
    n ^= n >> 15;
    n = n.wrapping_mul(0x846ca68b);
    (n ^ (n >> 16)) as f32 / u32::MAX as f32
}
fn phase(angle: f32) -> usize {
    ((angle / TAU).rem_euclid(1.) * RES as f32) as usize % RES
}
fn byte(x: f32) -> u8 {
    (x * 255.).clamp(0., 255.) as u8
}
fn surface(height: f32, lon: f32) -> f32 {
    // Alternating cloud belts, curved fronts and an oval storm in the southern belt.
    let lat =
        height + 0.036 * (lon * 3. + height * 8.).sin() + 0.019 * (5. * lon - height * 14.).cos();
    let mut m = 0.63
        + 0.245 * (lat * 26.).sin()
        + 0.11 * (lat * 57. + lon * 2.).cos()
        + 0.09 * (lat * 78. - lon * 4.).sin()
        + 0.13 * (lon * 7. + lat * 19.).cos();
    let eye = (((lon - 0.64).sin() * 0.5).powi(2) * 46. + ((height - 0.034) * 9.).powi(2)).sqrt();
    if eye < 1.6 {
        m = 0.49 - 0.46 * (eye * 3.9).cos()
    }
    m.clamp(0.06, 1.)
}
fn dust(track: usize, angle: f32) -> f32 {
    let n = track as f32;
    let a = angle + n * 2.39;
    // Dense arcs alternate with translucent gaps in each independent orbit.
    let front = (a * (3. + n % 3.) + 0.59 * (a * 2.).sin()).cos();
    let streak = (0.5 + 0.5 * (13. * a + 1.6 * (a * 3.).sin()).sin()).powi(3);
    let density = 0.46 + 0.34 * front + 0.25 * streak + 0.11 * (a * 33. + n).cos();
    (density + if front > 0.87 { 0.27 } else { 0. }).clamp(0.16, 1.)
}
impl Orbit {
    pub fn prepare(&mut self, cols: usize, rows: usize, variant: u32) {
        self.tick = None;
        self.cols = cols;
        self.variant = variant;
        self.fixed.clear();
        self.fixed.resize(cols * rows, 0);
        self.bits.resize(cols * rows, 0);
        if self.strips.is_empty() {
            for j in 0..LATITUDES + LANES {
                self.strips.push(std::array::from_fn(|i| {
                    let a = TAU * i as f32 / RES as f32;
                    byte(if j < LATITUDES {
                        surface(2. * (j as f32 + 0.5) / LATITUDES as f32 - 1., a)
                    } else {
                        dust(j - LATITUDES, a)
                    })
                }));
            }
        }
    }
    fn project(&mut self, seconds: f64) {
        let cols = self.cols;
        let rows = self.fixed.len() / cols;
        let variant = self.variant;
        self.dots.clear();
        self.fixed.fill(0);
        // Precession seen from a fixed camera. The two axes have different periods.
        let roll = 0.235 + 0.048 * (variant % 5) as f32 + 0.204 * (seconds * 0.326).sin() as f32;
        self.opening = 0.258 + 0.136 * (seconds * 0.461 + 0.28).sin() as f32;
        let (sin, cos) = roll.sin_cos();
        self.tilt = (sin, cos);
        let incline = (1. - self.opening * self.opening).sqrt();
        let pitch = 3.18 / (2 * cols) as f32;
        for j in 0..rows * 4 {
            for i in 0..cols * 2 {
                let x = ((i as f32 + 0.5) / (2 * cols) as f32 - 0.5) * 3.18;
                let y = ((j as f32 + 0.5) / (4 * rows) as f32 - 0.5) * 1.91;
                let (u, v) = (cos * x - sin * y, sin * x + cos * y);
                let r = (x * x + y * y).sqrt();
                let d = (u * u + (v / self.opening).powi(2)).sqrt();
                let cell = j / 4 * cols + i / 2;
                let mask = MASK[(j % 4) * 2 + i % 2];
                let idx = ((j * cols * 2 + i) as u32).wrapping_add(variant.wrapping_mul(157));
                let threshold = noise(idx) * 0.94 + 0.02;
                // The front half of the rings crosses the disk. Its far half
                // disappears behind the globe, including the moving highlights.
                if (r >= RADIUS || v > 0.)
                    && let Some(k) = lane(d)
                {
                    let edge = 1. - ((RADII[k] - d).abs() * 6.).min(0.35);
                    let light = if v < 0. && u > 0.0 && u < 0.76 {
                        0.67
                    } else {
                        1.
                    };
                    self.dots.push(Dot {
                        cell,
                        mask,
                        strip: LATITUDES + k,
                        azimuth: phase((v / self.opening).atan2(u)),
                        cutoff: byte(threshold / (edge * light)),
                    });
                } else if r < RADIUS {
                    let z = (RADIUS * RADIUS - r * r).sqrt();
                    let lat = (v * incline - z * self.opening) / RADIUS;
                    let lon = u.atan2(z * incline + v * self.opening);
                    let strip = (((lat + 1.) * 0.5 * LATITUDES as f32) as usize).min(LATITUDES - 1);
                    let light = ((-0.44 * x - 0.72 * y + 0.28 * z) / RADIUS).max(0.);
                    let rim = (1. - (RADIUS - r) / (0.013 + pitch * 0.7)).max(0.);
                    if threshold < rim * 0.86 {
                        self.fixed[cell] |= mask
                    } else {
                        self.dots.push(Dot {
                            cell,
                            mask,
                            strip,
                            azimuth: phase(lon),
                            cutoff: byte(threshold / (0.185 + light * 1.16)),
                        })
                    }
                } else if d > 1.405 && noise(idx ^ 0x931a6e) < (0.0016 * pitch / 0.012).min(0.005) {
                    self.fixed[cell] |= mask;
                }
            }
        }
    }

    // Project bright knots of dust into the same dot grid as the continuous bands.
    fn highlights(&mut self, seconds: f64) {
        let rows = self.bits.len() / self.cols;
        let (sin, cos) = self.tilt;
        for (index, start) in [(0, 0.3), (3, 2.1), (5, 5.4), (6, 3.8)] {
            let d = RADII[index];
            let angle = start + TAU * (seconds / orbit_period(d) as f64).fract() as f32;
            for step in 0..15 {
                let (s, c) = (angle - step as f32 * 0.012).sin_cos();
                let (u, v) = (d * c, d * s * self.opening);
                let (x, y) = (u * cos + v * sin, v * cos - u * sin);
                if v < 0. && x * x + y * y < RADIUS * RADIUS {
                    continue;
                }
                let ix = ((x / 3.18 + 0.5) * (2 * self.cols) as f32) as i32;
                let iy = ((y / 1.91 + 0.5) * (4 * rows) as f32) as i32;
                for (dx, dy) in [(0, 0), (0, 1), (0, -1), (-1, 0), (1, 0)] {
                    if step != 0 && (dx != 0 || dy != 0) {
                        continue;
                    }
                    let (i, j) = ((ix + dx) as usize, (iy + dy) as usize);
                    if i < 2 * self.cols && j < 4 * rows {
                        self.bits[(j / 4) * self.cols + i / 2] |= MASK[(j % 4) * 2 + i % 2];
                    }
                }
            }
        }
    }

    pub fn synchronize(&mut self, seconds: f64) {
        self.elapsed = seconds;
        self.last_time = None;
    }
    pub fn advance(&mut self, now: f64, playing: bool, speed: f64, lines: &mut Vec<String>) {
        if let Some(last) = self.last_time.replace(now)
            && playing
        {
            self.elapsed += (now - last).clamp(0., 0.08) * speed;
        }
        // Keep a 30 Hz render budget even at 0.1x.
        let tick = (self.elapsed * 30. / speed) as u64;
        if self.tick == Some(tick) {
            return;
        }
        self.tick = Some(tick);
        let seconds = self.elapsed;
        self.project(seconds);
        let offset = |period: f32| ((seconds / f64::from(period)).fract() * RES as f64) as usize;
        let mut shifts = [offset(PERIOD); LATITUDES + LANES];
        for (i, d) in RADII.iter().enumerate() {
            shifts[LATITUDES + i] = RES - offset(orbit_period(*d));
        }
        self.bits.copy_from_slice(&self.fixed);
        for p in &self.dots {
            if self.strips[p.strip][(p.azimuth + shifts[p.strip]) % RES] > p.cutoff {
                self.bits[p.cell] |= p.mask;
            }
        }
        self.highlights(seconds);
        lines.resize_with(self.bits.len() / self.cols, String::new);
        for (line, row) in lines.iter_mut().zip(self.bits.chunks_exact(self.cols)) {
            line.clear();
            line.extend(
                row.iter()
                    .map(|b| char::from_u32(0x2800 + u32::from(*b)).unwrap()),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn planet_and_rings_rotate_only_during_playback() {
        let mut orbit = Orbit::default();
        let mut lines = vec![];
        orbit.prepare(100, 33, 1);
        orbit.advance(0., false, 1., &mut lines);
        let first = orbit.bits.clone();
        let tilt = orbit.tilt;
        let opening = orbit.opening;
        for f in 1..=30 {
            orbit.advance(f as f64 / 30., true, 1., &mut lines);
        }
        assert_ne!(orbit.tilt, tilt);
        assert_ne!(orbit.opening, opening);
        for range in [0..LATITUDES, LATITUDES..LATITUDES + LANES] {
            let changed = orbit
                .dots
                .iter()
                .filter(|p| {
                    range.contains(&p.strip) && (first[p.cell] ^ orbit.bits[p.cell]) & p.mask != 0
                })
                .count();
            assert!(changed > 40);
        }
        let paused = lines.clone();
        orbit.advance(90., false, 1., &mut lines);
        assert_eq!(lines, paused);
        orbit.prepare(100, 33, 1);
        orbit.advance(92., false, 1., &mut lines);
        assert_eq!(lines, paused);
        for f in 1..=12 {
            orbit.advance(92. + f as f64 / 30., true, 1., &mut lines);
        }
        assert_ne!(lines, paused);
    }
    #[test]
    fn orbit_speeds_decrease_with_radius() {
        for pair in RADII.windows(2) {
            assert!(orbit_period(pair[0]) < orbit_period(pair[1]));
        }
        assert!(lane(1.09).is_none());
    }
}
