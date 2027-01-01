//! Match lit dots by spatial order so nearby dots travel in small groups.
use super::{MASK, dot_atlas::Atlas};
use eframe::egui::{Color32, Mesh, Pos2, Vec2, vec2};

fn spread(mut x: u32) -> u32 {
    x = (x | (x << 8)) & 0x00ff00ff;
    x = (x | (x << 4)) & 0x0f0f0f0f;
    x = (x | (x << 2)) & 0x33333333;
    (x | (x << 1)) & 0x55555555
}

pub(super) fn dots(lines: &[String]) -> Vec<Vec2> {
    let mut points = Vec::new();
    let w = lines.first().map_or(0, |s| s.chars().count()) * 2;
    let h = lines.len() * 4;
    for (row, line) in lines.iter().enumerate() {
        for (col, c) in line.chars().enumerate() {
            for (k, bit) in MASK.iter().enumerate() {
                if c as u8 & bit != 0 {
                    let x = 2 * col + k % 2;
                    let y = 4 * row + k / 2;
                    points.push((
                        spread(x as u32) | (spread(y as u32) << 1),
                        vec2((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32),
                    ));
                }
            }
        }
    }
    points.sort_unstable_by_key(|p| p.0);
    points.into_iter().map(|p| p.1).collect()
}

struct Flight {
    a: Vec2,
    b: Vec2,
    arc: Vec2,
    delay: f32,
    appears: bool,
    fades: bool,
}
pub(super) struct Transition {
    start: f64,
    duration: f64,
    particles: Vec<Flight>,
}
impl Transition {
    pub fn new(from: &[Vec2], to: &[Vec2], start: f64, duration: f32) -> Option<Self> {
        if from.is_empty() || to.is_empty() || duration <= 0. {
            return None;
        }
        let n = from.len().max(to.len());
        let particles = (0..n)
            .map(|i| {
                let a = from[i * from.len() / n];
                let b = to[i * to.len() / n];
                let noise = |k| super::scenes::noise((i as u32) * 7 + k);
                let arc = (b - a).rot90() * ((noise(1) - 0.5) * 0.45)
                    + vec2(noise(2) - 0.5, noise(3) - 0.5) * 0.14;
                let repeated = |len| i > 0 && i * len / n == (i - 1) * len / n;
                Flight {
                    a,
                    b,
                    arc,
                    delay: 0.11 * a.x + noise(4) * 0.14,
                    appears: repeated(from.len()),
                    fades: repeated(to.len()),
                }
            })
            .collect();
        Some(Self {
            start,
            duration: duration as f64,
            particles,
        })
    }

    pub fn render(
        &self,
        now: f64,
        atlas: &Atlas,
        start: Pos2,
        size: Vec2,
        pitch: Vec2,
        ink: Color32,
    ) -> Option<Mesh> {
        let t = ((now - self.start) / self.duration) as f32;
        if t >= 1. {
            return None;
        }
        let mut mesh = atlas.mesh();
        mesh.reserve_vertices(self.particles.len() * 4);
        mesh.reserve_triangles(self.particles.len() * 2);
        for f in &self.particles {
            let u = ((t - f.delay) / 0.75).clamp(0., 1.);
            let s = u * u * (3. - 2. * u);
            let lift = 4. * s * (1. - s);
            let p = f.a + (f.b - f.a) * s + f.arc * lift;
            let opacity = if f.appears {
                s
            } else if f.fades {
                1. - s
            } else {
                1.
            };
            if opacity > 0.01 {
                atlas.dot(
                    &mut mesh,
                    start + p * size,
                    pitch,
                    ink.gamma_multiply(opacity * (1. - 0.3 * lift)),
                );
            }
        }
        Some(mesh)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn morph_keeps_both_endpoints() {
        let a = dots(&["⡁".to_string()]);
        let b = dots(&["⣿".to_string()]);
        assert_eq!((a.len(), b.len()), (2, 8));
        for (start, end) in [(&a, &b), (&b, &a)] {
            let morph = Transition::new(start, end, 0., 1.).unwrap();
            assert_eq!(
                morph.particles.iter().filter(|p| !p.appears).count(),
                start.len()
            );
            assert_eq!(
                morph.particles.iter().filter(|p| !p.fades).count(),
                end.len()
            );
        }
    }
}
