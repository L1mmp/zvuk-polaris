use crate::palette;
use eframe::egui::{Color32 as C, ColorImage, Mesh, Rect, Ui, Vec2, emath::Rot2, vec2};
use std::{f32::consts::TAU, sync::Arc, time::Duration};
#[path = "dot_atlas.rs"]
mod dot_atlas;
#[path = "orbit.rs"]
mod orbit;
#[path = "reassemble.rs"]
mod reassemble;
#[path = "scenes.rs"]
mod scenes;
pub const NAMES: [&str; 21] = [
    "Обложка трека",
    "Планета",
    "Чёрная дыра",
    "Звездолёт",
    "Цитадель",
    "Меч в камне",
    "Лунное озеро",
    "Ночной мотылёк",
    "Лесной костёр",
    "Водопад",
    "Лента Мёбиуса",
    "Трилистник",
    "Бутылка Клейна",
    "Скрученный тор",
    "Икосаэдр",
    "Спирали Фибоначчи",
    "Фигура Лиссажу",
    "Гиперболоид",
    "Аттрактор Лоренца",
    "Волновая сетка",
    "Гиперкуб",
];
const MASK: [u8; 8] = [1, 8, 2, 16, 4, 32, 64, 128];
fn braille(points: [bool; 8]) -> char {
    let code = points
        .iter()
        .zip(MASK)
        .fold(0u8, |v, (set, bit)| if *set { v | bit } else { v });
    char::from_u32(0x2800 + code as u32).unwrap()
}
// A single still from the same generator as the player, stored as a tintable
// texture. No additional animation clocks or full glyph atlases for the cards.
pub fn thumbnail(
    scene: u8,
    clip: Option<Arc<crate::imports::Animation>>,
    filter: crate::gif_color::Filter,
) -> ColorImage {
    let (cols, rows) = (48, 16);
    let mut lines = Vec::new();
    let mut canvas = scenes::Canvas::default();
    if scene == 1 {
        let mut orbit = orbit::Orbit::default();
        orbit.prepare(cols, rows, seed("polaris"));
        orbit.advance(0., false, 1., &mut lines);
    } else {
        canvas.prepare(cols, rows);
        canvas.custom = clip;
        canvas.filter = filter;
        canvas.advance(scene, 0., false, 1., &mut lines);
    }
    let mut image = ColorImage::new([cols * 4, rows * 8], C::TRANSPARENT);
    for (row, line) in lines.iter().enumerate() {
        for (i, c) in line.chars().enumerate() {
            for (k, bit) in MASK.iter().enumerate() {
                if c as u8 & bit == 0 {
                    continue;
                }
                let x = 4 * i + 2 * (k % 2);
                let y = 8 * row + 2 * (k / 2);
                for (dx, dy, a) in [(0, 0, 255), (1, 0, 191), (0, 1, 191), (1, 1, 116)] {
                    image[(x + dx, y + dy)] =
                        if scene >= crate::custom::FIRST && canvas.custom.is_some() {
                            let c = canvas.color(i, row, k);
                            C::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
                        } else {
                            C::from_white_alpha(a)
                        };
                }
            }
        }
    }
    image
}
fn seed(s: &str) -> u32 {
    s.chars().fold(213, |v, c| (131 * v + c as u32) % 65521)
}
fn luminance(c: C) -> f32 {
    let linear = |x: u8| {
        let v = x as f32 / 255.;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    (0.2126 * linear(c.r()) + 0.7152 * linear(c.g()) + 0.0722 * linear(c.b())).sqrt()
}
const SIZES: [f32; 5] = [20., 16., 12., 10., 8.];

#[derive(Default)]
struct Animation {
    last: f64,
    phase: f32,
    mouse: f32,
}
impl Animation {
    // Keep a local clock so pauses, minimising and scrubbing can't advance the drawing.
    fn advance(&mut self, now: f64, effect: u8, playing: bool, target: f32, speed: f32) -> bool {
        let dt = (now - self.last).clamp(0., 0.08) as f32;
        self.last = now;
        match effect {
            1 | 2 if playing => {
                let period = if effect == 1 { 5.5 } else { 46. };
                self.phase = (self.phase + dt * speed * TAU / period) % TAU;
                true
            }
            3 => {
                self.mouse += (target - self.mouse) * (1. - (-dt * 12.).exp());
                if (self.mouse - target).abs() < 0.002 {
                    self.mouse = target;
                    false
                } else {
                    true
                }
            }
            _ => false,
        }
    }
}

fn grid_size(r: Rect, ratio: f32, size: f32, effect: u8) -> (usize, usize, Vec2) {
    let width = match effect {
        1 => r.width() - 8.,
        // Fit the full diagonal at every angle, even on a narrow portrait cover.
        2 => (r.width().min(r.height()) - 2.) * ratio / ratio.hypot(1.),
        3 => r.width() * 0.88,
        _ => r.width(),
    };
    let w = width.min(r.height() * ratio).max(1.);
    let h = w / ratio;
    // At 1200×720, Regular 12 occupies a 7.5×12 cell. On small panels
    // reduce the pitch gradually; above the reference size scale the mesh.
    let fit = (w / 1200.).max(h / 720.);
    let ch = size * fit.sqrt().max(0.52).max(fit);
    let cols = (w / (ch * 0.625)).round().max(1.) as usize;
    let rows = (h / ch).round().max(1.) as usize;
    (cols, rows, vec2(w / cols as f32, h / rows as f32))
}

#[derive(PartialEq)]
struct Layout {
    area: Rect,
    pitch: Vec2,
    light: C,
    shade: C,
    phase: f32,
    mouse: f32,
}

#[derive(Default)]
pub struct Grid {
    pub detail: u8,
    pub motion: u8,
    pub playing: bool,
    pub allowed: bool,
    key: String,
    lines: Vec<String>,
    animation: Animation,
    orbit: orbit::Orbit,
    pub scene: u8,
    pub speed: f64,
    pub mix_time: Option<f64>,
    pub transition_seconds: f32,
    previous_scene: u8,
    previous_size: (usize, usize),
    transition: Option<reassemble::Transition>,
    canvas: scenes::Canvas,
    atlas: Option<dot_atlas::Atlas>,
    still: Option<(Layout, Arc<Mesh>)>,
}
impl Grid {
    pub fn set_clip(
        &mut self,
        clip: Option<Arc<crate::imports::Animation>>,
        filter: crate::gif_color::Filter,
    ) {
        let same = match (&self.canvas.custom, &clip) {
            (Some(old), Some(new)) => Arc::ptr_eq(old, new),
            (None, None) => true,
            _ => false,
        };
        if !same || self.canvas.filter != filter {
            self.canvas.filter = filter;
            self.canvas.custom = clip;
            self.key.clear();
            self.still = None;
        }
    }
    // The source photograph stays on the CPU. Only text glyphs go to the renderer.
    pub fn portrait(
        &mut self,
        ui: &Ui,
        center: eframe::egui::Pos2,
        size: f32,
        image: Option<&ColorImage>,
        ascii: bool,
    ) {
        let atlas = self
            .atlas
            .get_or_insert_with(|| dot_atlas::Atlas::new(ui.ctx()));
        let ascii = ascii || !atlas.braille;
        let rows = (size / if ascii { 8.5 } else { 7. }).round().max(5.) as usize;
        let cols = (rows as f32 * 1.6).round() as usize;
        let pitch = vec2(size / cols as f32, size / rows as f32);
        let start = center - vec2(size, size) * 0.5;
        let mut mesh = atlas.mesh();
        let mut line = String::with_capacity(cols * 3);
        ui.painter()
            .circle_filled(center, size * 0.5, palette::hover());
        for y in 0..rows {
            line.clear();
            for x in 0..cols {
                let samples: [f32; 8] = std::array::from_fn(|i| {
                    let u = (2 * x + i % 2) as f32 + 0.5;
                    let v = (4 * y + i / 2) as f32 + 0.5;
                    let offset = vec2(u / (2 * cols) as f32 - 0.5, v / (4 * rows) as f32 - 0.5);
                    if offset.length_sq() > 0.239 {
                        return 0.;
                    }
                    if let Some(img) = image {
                        let side = img.width().min(img.height()) as f32;
                        let p = img[(
                            (img.width() as f32 * 0.5 + offset.x * side) as usize,
                            (img.height() as f32 * 0.5 + offset.y * side) as usize,
                        )];
                        let l =
                            (0.25 * p.r() as f32 + 0.65 * p.g() as f32 + 0.1 * p.b() as f32) / 255.;
                        l.powf(0.78)
                    } else if (offset + vec2(0., 0.15)).length() < 0.17
                        || (offset - vec2(0., 0.46)).length() < 0.34
                    {
                        1.
                    } else {
                        0.
                    }
                });
                let ch = if ascii {
                    let ramp = b" .:-=+*#%@";
                    ramp[(samples.iter().sum::<f32>() * 1.125).round() as usize] as char
                } else {
                    let thresholds = [0.06, 0.56, 0.81, 0.31, 0.19, 0.69, 0.94, 0.44];
                    braille(std::array::from_fn(|i| samples[i] > thresholds[i]))
                };
                line.push(ch);
            }
            atlas.row(
                &mut mesh,
                &line,
                start + vec2(0., y as f32 * pitch.y),
                pitch,
                palette::accent(),
            );
        }
        ui.painter().add(mesh);
    }
    pub fn draw(
        &mut self,
        ui: &Ui,
        r: Rect,
        id: &str,
        mode: u8,
        variant: u32,
        image: Option<&ColorImage>,
    ) {
        if mode == 2 || !ui.is_rect_visible(r) || !r.is_positive() {
            return;
        }
        let image = image.filter(|_| variant == 0);
        let size = SIZES[usize::from(self.detail.min(4))];
        let atlas = self
            .atlas
            .get_or_insert_with(|| dot_atlas::Atlas::new(ui.ctx()));
        let mode = u8::from(mode == 1 && atlas.braille);
        let effect = if self.allowed && (mode == 1 || image.is_none()) {
            self.motion
        } else {
            0
        };
        let orbital = image.is_none();
        let effect = if orbital && effect != 3 { 0 } else { effect };
        let ratio = image
            .map(|i| i.width() as f32 / i.height() as f32)
            .unwrap_or(320. / 192.);
        let (cols, rows, pitch) = grid_size(r, ratio, size, effect);
        let key = format!(
            "v4:{id}:{cols}:{rows}:{mode}:{variant}:{effect}:{}",
            if image.is_some() {
                0
            } else {
                self.scene.max(1)
            }
        );
        let scene = if mode == 1 && orbital { self.scene } else { 0 };
        let morph = self.allowed
            && self.transition_seconds > 0.
            && scene != 0
            && self.previous_size == (cols, rows);
        self.previous_size = (cols, rows);
        let old = if morph && self.previous_scene != 0 && self.previous_scene != scene {
            Some(reassemble::dots(&self.lines))
        } else {
            None
        };
        if !morph {
            self.transition = None
        }
        self.previous_scene = scene;
        if self.key != key {
            self.still = None;
            self.key = key;
            let number = seed(id) + variant;
            if let Some(img) = image {
                let values: Vec<_> = img.pixels.iter().copied().map(luminance).collect();
                let sample = |x: f32, y: f32| {
                    let x = (x * img.width() as f32 - 0.5).clamp(0., (img.width() - 1) as f32);
                    let y = (y * img.height() as f32 - 0.5).clamp(0., (img.height() - 1) as f32);
                    let row = |j: usize| {
                        let at = |i: usize| values[j * img.width() + i];
                        at(x as usize) * (1. - x.fract()) + at(x.ceil() as usize) * x.fract()
                    };
                    row(y as usize) * (1. - y.fract()) + row(y.ceil() as usize) * y.fract()
                };
                self.lines = (0..rows)
                    .map(|j| {
                        (0..cols)
                            .map(|i| {
                                let cell = |x: f32, y: f32| {
                                    sample(
                                        (i as f32 + x) / cols as f32,
                                        (j as f32 + y) / rows as f32,
                                    )
                                };
                                if mode == 0 {
                                    let l = cell(0.25, 0.25)
                                        + cell(0.75, 0.25)
                                        + cell(0.25, 0.75)
                                        + cell(0.75, 0.75);
                                    b" .:-=+*#%@"[(l * 2.25).round().min(9.) as usize] as char
                                } else {
                                    braille(std::array::from_fn(|k| {
                                        // Fixed interleaved gradient noise avoids clumps in midtones.
                                        let x = (2 * i + k % 2) as f32;
                                        let y = (4 * j + k / 2) as f32;
                                        let hash = ((0.067_110_56 * x
                                            + 0.005_837_15 * y
                                            + (number % 251) as f32 / 251.)
                                            .fract()
                                            * 52.982)
                                            .fract();
                                        cell(
                                            (k % 2) as f32 * 0.5 + 0.25,
                                            (k / 2) as f32 * 0.25 + 0.125,
                                        ) > 0.018 + 0.86 * hash
                                    }))
                                }
                            })
                            .collect()
                    })
                    .collect();
            } else if self.scene <= 1 {
                self.orbit.prepare(cols, rows, number)
            } else {
                self.canvas.prepare(cols, rows)
            }
        }
        let now = ui.input(|i| i.time);
        if orbital {
            // Hold the target pose until the travelling dots have reached it.
            let running =
                self.playing && self.allowed && self.motion != 0 && self.transition.is_none();
            if let Some(t) = self.mix_time
                && running
            {
                if self.scene <= 1 {
                    self.orbit.synchronize(t)
                } else {
                    self.canvas.synchronize(t)
                }
            }
            if self.scene <= 1 {
                self.orbit
                    .advance(now, running, self.speed, &mut self.lines)
            } else {
                self.canvas
                    .advance(self.scene, now, running, self.speed, &mut self.lines)
            }
            if mode == 0 && self.lines.first().is_some_and(|s| !s.is_ascii()) {
                for row in &mut self.lines {
                    *row = row
                        .chars()
                        .map(|ch| b" .:-=+#%@"[(ch as u8).count_ones() as usize] as char)
                        .collect();
                }
            }
            if running {
                self.still = None;
                ui.ctx().request_repaint_after(Duration::from_millis(33));
            }
        }
        let mouse = ui.ctx().pointer_hover_pos().map_or(0., |p| {
            ((p.x - r.center().x) * 2. / r.width()).clamp(-1., 1.)
        });
        if self
            .animation
            .advance(now, effect, self.playing, mouse, self.speed as f32)
        {
            ui.ctx()
                .request_repaint_after(Duration::from_millis(if effect == 3 { 16 } else { 33 }));
        }
        let phase = self.animation.phase;
        let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
        let start = r.center() - vec2(cols as f32, rows as f32) * pitch * 0.5;
        let light = palette::art().lerp_to_gamma(C::WHITE, 0.24);
        let shade = palette::art().lerp_to_gamma(palette::accent(), 0.35);
        if let Some(old) = old {
            self.transition = reassemble::Transition::new(
                &old,
                &reassemble::dots(&self.lines),
                now,
                self.transition_seconds,
            );
        }
        if let Some(transition) = &self.transition {
            if let Some(mesh) = transition.render(
                now,
                atlas,
                start,
                vec2(cols as f32, rows as f32) * pitch,
                pitch,
                palette::art(),
            ) {
                p.add(mesh);
                ui.ctx().request_repaint_after(Duration::from_millis(16));
                return;
            }
            self.transition = None;
            ui.ctx().request_repaint();
        }
        let layout = Layout {
            area: r,
            pitch,
            light,
            shade,
            phase,
            mouse: self.animation.mouse,
        };
        if let Some((old, mesh)) = &self.still
            && *old == layout
        {
            p.add(mesh.clone());
            return;
        }
        let mut mesh = atlas.mesh();
        mesh.reserve_vertices(cols * rows * 3);
        mesh.reserve_triangles(cols * rows * 2);
        for (row, line) in self.lines.iter().enumerate() {
            let t = (row as f32 + 0.5) / rows as f32;
            let mut color = light.lerp_to_gamma(shade, t);
            let dx = match effect {
                1 => {
                    let (wave, light) = (t * TAU * 1.25 - phase).sin_cos();
                    color = color.gamma_multiply(0.90 + 0.10 * light);
                    wave * 3.
                }
                3 => {
                    let depth = 1. - (2. * t - 1.).powi(2);
                    self.animation.mouse * (0.6 + 0.4 * depth) * (r.width() * 0.055).min(36.)
                }
                _ => 0.,
            };
            let origin = start + vec2(dx, row as f32 * pitch.y);
            if scene >= crate::custom::FIRST && self.canvas.custom.is_some() {
                atlas.colored_row(&mut mesh, line, origin, pitch, |col, k| {
                    self.canvas.color(col, row, k)
                });
            } else {
                atlas.row(&mut mesh, line, origin, pitch, color);
            }
        }
        if effect == 2 {
            mesh.rotate(Rot2::from_angle(phase), r.center());
        }
        let mesh = Arc::new(mesh);
        p.add(mesh.clone());
        self.still = Some((layout, mesh));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;
    #[test]
    fn masks() {
        assert_eq!(braille([false; 8]), '\u{2800}');
        assert_eq!(braille([true; 8]), '\u{28ff}');
        assert_eq!(
            braille([true, false, false, false, false, false, false, false]),
            '\u{2801}'
        );
    }
    #[test]
    fn paused_and_disabled_motion_is_stationary() {
        let mut a = Animation::default();
        for mode in [1, 2] {
            assert!(a.advance(a.last + 0.05, mode, true, 0., 1.));
            let phase = a.phase;
            assert!(!a.advance(a.last + 90., mode, false, 1., 1.));
            assert!(!a.advance(a.last + 20., 0, true, 1., 1.));
            assert_eq!(a.phase, phase);
        }
    }
    #[test]
    fn mouse_settles_without_a_permanent_repaint_loop() {
        let mut a = Animation::default();
        for x in [-1., 1., 0.] {
            for _ in 0..60 {
                a.advance(a.last + 0.016, 3, false, x, 1.);
            }
            assert_eq!(a.mouse, x);
            assert!(!a.advance(a.last + 0.016, 3, false, x, 1.));
        }
    }
    #[test]
    fn detail_increases_resolution_and_rotation_fits() {
        let rect = Rect::from_min_max(pos2(0., 0.), pos2(430., 355.));
        for ratio in [0.6, 1., 1.67] {
            let mut previous = 0;
            for ch in SIZES {
                let (cols, rows, pitch) = grid_size(rect, ratio, ch, 2);
                assert!(cols > previous);
                previous = cols;
                assert!((cols as f32 * pitch.x).hypot(rows as f32 * pitch.y) <= rect.height());
            }
        }
    }
    #[test]
    fn reference_pitch_and_small_panel_density() {
        let fit = |w, h| {
            grid_size(
                Rect::from_min_max(pos2(0., 0.), pos2(w, h)),
                320. / 192.,
                12.,
                0,
            )
        };
        let (cols, rows, pitch) = fit(1200., 720.);
        assert_eq!((cols, rows), (160, 60));
        assert_eq!(pitch, vec2(7.5, 12.));
        let (cols, rows, _) = fit(400., 240.);
        assert!(cols > 85 && rows > 30);
    }
}
