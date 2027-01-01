//! Procedural engravings rendered at the actual Braille dot pitch.
#[path = "geometry.rs"]
mod geometry;
#[path = "harmonics.rs"]
mod harmonics;
#[path = "hypercube.rs"]
mod hypercube;
#[path = "landscapes.rs"]
mod landscapes;
#[path = "medieval.rs"]
mod medieval;
#[path = "space.rs"]
mod space;
#[path = "wild.rs"]
mod wild;

pub(super) fn noise(mut n: u32) -> f32 {
    n ^= n >> 16;
    n = n.wrapping_mul(0x7feb352d);
    n ^= n >> 15;
    n = n.wrapping_mul(0x846ca68b);
    (n ^ (n >> 16)) as f32 / u32::MAX as f32
}

#[derive(Default)]
pub(super) struct Canvas {
    pub filter: crate::gif_color::Filter,
    pub custom: Option<std::sync::Arc<crate::imports::Animation>>,
    pub w: usize,
    pub h: usize,
    sx: f32,
    sy: f32,
    light: Vec<f32>,
    colors: Vec<eframe::egui::Color32>,
    threshold: Vec<f32>,
    elapsed: f64,
    last: Option<f64>,
    frame: Option<(u8, u64)>,
}
impl Canvas {
    pub fn prepare(&mut self, cols: usize, rows: usize) {
        self.w = cols * 2;
        self.h = rows * 4;
        self.sx = self.w as f32 / 320.;
        self.sy = self.h as f32 / 192.;
        self.frame = None;
        self.light.resize(self.w * self.h, 0.);
        self.threshold = (0..self.light.len())
            .map(|i| 0.03 + 0.93 * noise(i as u32 + 613))
            .collect();
    }
    pub fn pixel(&mut self, i: usize, j: usize, l: f32) {
        if i < self.w && j < self.h {
            self.light[j * self.w + i] = l;
        }
    }
    pub fn dot(&mut self, x: f32, y: f32, l: f32) {
        if x >= 0. && y >= 0. {
            self.pixel((x * self.sx) as usize, (y * self.sy) as usize, l)
        }
    }
    pub fn line(&mut self, x: f32, y: f32, x2: f32, y2: f32, l: f32) {
        let n = (((x2 - x).abs() * self.sx)
            .max((y2 - y).abs() * self.sy)
            .ceil() as usize)
            .max(1);
        for i in 0..=n {
            let t = i as f32 / n as f32;
            self.dot(x + (x2 - x) * t, y + (y2 - y) * t, l);
        }
    }
    fn span(&mut self, left: f32, right: f32, j: usize, l: f32) {
        let a = ((left * self.sx).floor() as usize).min(self.w);
        let b = ((right * self.sx).ceil() as usize).min(self.w);
        if a < b && j < self.h {
            self.light[j * self.w + a..j * self.w + b].fill(l);
        }
    }
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, l: f32) {
        for j in (y * self.sy).floor() as usize..(((y + h) * self.sy).ceil() as usize).min(self.h) {
            self.span(x, x + w, j, l);
        }
    }
    pub fn disc(&mut self, x: f32, y: f32, r: f32, l: f32) {
        self.ellipse(x, y, r, r, l)
    }
    pub fn ellipse(&mut self, x: f32, y: f32, rx: f32, ry: f32, l: f32) {
        if rx <= 0. || ry <= 0. {
            return;
        }
        let a = ((y - ry) * self.sy).floor() as usize;
        let b = (((y + ry) * self.sy).ceil() as usize).min(self.h);
        for j in a..b {
            let v = ((j as f32 + 0.5) / self.sy - y) / ry;
            if v.abs() <= 1. {
                let u = rx * (1. - v * v).sqrt();
                self.span(x - u, x + u, j, l);
            }
        }
        self.dot(x, y, l);
    }
    pub fn glow(&mut self, x: f32, y: f32, r: f32, l: f32) {
        if r <= 0. {
            return;
        }
        let a = ((x - r) * self.sx).floor() as usize;
        let b = (((x + r) * self.sx).ceil() as usize).min(self.w);
        for j in
            ((y - r) * self.sy).floor() as usize..(((y + r) * self.sy).ceil() as usize).min(self.h)
        {
            let v = ((j as f32 + 0.5) / self.sy - y) / r;
            for i in a..b {
                let u = ((i as f32 + 0.5) / self.sx - x) / r;
                self.light[j * self.w + i] += l * (1. - u * u - v * v).max(0.).powi(3)
            }
        }
    }
    pub fn poly(&mut self, v: &[(f32, f32)], l: f32) {
        if v.len() < 3 {
            return;
        }
        let bottom = v.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max);
        let top = v.iter().map(|p| p.1).fold(f32::INFINITY, f32::min);
        let mut cuts = Vec::with_capacity(v.len());
        for j in (top * self.sy).floor() as usize..((bottom * self.sy).ceil() as usize).min(self.h)
        {
            let y = (j as f32 + 0.5) / self.sy;
            cuts.clear();
            let (mut a, mut b) = v[v.len() - 1];
            for &(x1, y1) in v {
                if (b > y) != (y1 > y) {
                    cuts.push(a + (x1 - a) * (y - b) / (y1 - b));
                }
                (a, b) = (x1, y1);
            }
            cuts.sort_unstable_by(f32::total_cmp);
            for pair in cuts.as_chunks::<2>().0 {
                self.span(pair[0], pair[1], j, l)
            }
        }
    }

    pub fn color(&self, col: usize, row: usize, k: usize) -> eframe::egui::Color32 {
        self.colors[(row * 4 + k / 2) * self.w + col * 2 + k % 2]
    }

    pub fn synchronize(&mut self, seconds: f64) {
        self.elapsed = seconds;
        self.last = None;
    }
    pub fn advance(
        &mut self,
        scene: u8,
        now: f64,
        running: bool,
        speed: f64,
        lines: &mut Vec<String>,
    ) {
        if let Some(last) = self.last.replace(now)
            && running
        {
            self.elapsed += (now - last).clamp(0., 0.08) * speed
        }
        // Keep a 30 Hz render budget even at 0.1x.
        let tick = (self.elapsed * 30. / speed) as u64;
        if self.frame == Some((scene, tick)) {
            return;
        }
        self.frame = Some((scene, tick));
        let t = self.elapsed as f32;
        self.light.fill(0.);
        match scene {
            2 | 3 => space::draw(self, scene - 2, t),
            4 | 5 => medieval::draw(self, scene - 4, t),
            6 | 7 => wild::draw(self, scene - 6, t),
            8 | 9 => landscapes::draw(self, scene - 8, t),
            10..=14 => geometry::draw(self, scene - 10, t),
            15..=19 => harmonics::draw(self, scene - 15, t),
            20 => hypercube::draw(self, t),
            _ => {
                if let Some(clip) = &self.custom {
                    let frame = clip.frame(self.elapsed);
                    self.colors
                        .resize(self.light.len(), eframe::egui::Color32::BLACK);
                    for (j, row) in self.light.chunks_mut(self.w).enumerate() {
                        let source = (2 * j + 1) * 192 / (2 * self.h) * 320;
                        for (i, pixel) in row.iter_mut().enumerate() {
                            let [r, g, b] = self
                                .filter
                                .apply(frame.rgb(source + (2 * i + 1) * 320 / (2 * self.w)));
                            self.colors[j * self.w + i] = eframe::egui::Color32::from_rgb(r, g, b);
                            // Density follows value, so saturated blues stay as legible as reds.
                            *pixel = (f32::from(r.max(g).max(b)) / 255.).sqrt();
                        }
                    }
                } else {
                    self.frame = None;
                    return;
                }
            }
        }
        lines.resize_with(self.h / 4, String::new);
        for (j, line) in lines.iter_mut().enumerate() {
            line.clear();
            for i in 0..self.w / 2 {
                let on = std::array::from_fn(|k| {
                    let p = (j * 4 + k / 2) * self.w + i * 2 + k % 2;
                    self.light[p] > self.threshold[p]
                });
                line.push(super::braille(on));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_scenes_move_and_pause() {
        for n in 2..super::super::NAMES.len() as u8 {
            for (w, h) in [(12, 4), (60, 18), (160, 60)] {
                let mut c = Canvas::default();
                c.prepare(w, h);
                let mut lines = vec![];
                c.advance(n, 0., false, 1., &mut lines);
                let a = lines.clone();
                assert!(a.iter().all(|l| l.chars().count() == w));
                c.advance(n, 1., false, 1., &mut lines);
                assert_eq!(a, lines);
                for i in 1..=15 {
                    c.advance(n, 1. + i as f64 / 20., true, 1., &mut lines);
                }
                if w > 30 {
                    assert_ne!(a, lines, "scene {n}");
                }
                assert!(c.light.iter().all(|l| l.is_finite()));
            }
        }
    }
}
