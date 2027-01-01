//! Orthographic surfaces on the Braille dot lattice, with a per-dot depth test.
use super::Canvas;
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Default)]
struct V(f32, f32, f32);

impl V {
    fn cross(self, b: Self) -> Self {
        Self(
            self.1 * b.2 - self.2 * b.1,
            self.2 * b.0 - self.0 * b.2,
            self.0 * b.1 - self.1 * b.0,
        )
    }
    fn unit(self) -> Self {
        let n = (self.0 * self.0 + self.1 * self.1 + self.2 * self.2)
            .sqrt()
            .max(1e-8);
        Self(self.0 / n, self.1 / n, self.2 / n)
    }
}
impl std::ops::Sub for V {
    type Output = V;
    fn sub(self, b: Self) -> Self {
        Self(self.0 - b.0, self.1 - b.1, self.2 - b.2)
    }
}

// Each section is sampled in its own local frame. Both non-orientable
// surfaces close by identifying the last ring with the first in reverse.
fn surface(scene: u8, u: f32, v: f32) -> V {
    let a = u * TAU;
    let (sa, ca) = a.sin_cos();
    let b = v * TAU;
    let (sb, cb) = b.sin_cos();
    match scene {
        0 => {
            let w = (v - 0.5) * 1.06;
            let (s, c) = (0.5 * a).sin_cos();
            let r = 1. + w * c;
            V(r * ca, r * sa, w * s)
        }
        1 => {
            let (s2, c2) = (2. * a).sin_cos();
            let (s3, c3) = (3. * a).sin_cos();
            let tangent = V(ca + 4. * c2, -sa + 4. * s2, -3. * c3).unit();
            let n = V(-tangent.1, tangent.0, 0.).unit();
            let binormal = tangent.cross(n);
            let r = 0.52;
            V(
                sa + 2. * s2 + r * (n.0 * cb + binormal.0 * sb),
                ca - 2. * c2 + r * (n.1 * cb + binormal.1 * sb),
                -s3 + r * binormal.2 * sb,
            )
        }
        2 => {
            // Revolve the mouth and belly, sweep the neck over the top, then
            // pass it back through the side to meet the inner lip.
            let s = 4. * u;
            if s < 1. {
                let (y, x) = (s * PI).sin_cos();
                let r = 0.77 - 0.45 * x;
                V(cb * r, 1.28 + 0.45 * y, sb * r)
            } else if s < 2. {
                let k = s - 1.;
                let r = 1.22 - 0.90 * k * k * (3. - 2. * k);
                V(cb * r, 1.28 - 2.13 * k, sb * r)
            } else if s < 3. {
                let (y, x) = ((s - 2.) * PI).sin_cos();
                let r = 0.83 - 0.32 * cb;
                V(0.83 - r * x, -0.85 - r * y, 0.32 * sb)
            } else {
                let k = s - 3.;
                let n = V(-2.13, -9.96 * k * (1. - k), 0.).unit();
                V(
                    1.66 * (1. - k * k * (3. - 2. * k)) + 0.32 * cb * n.0,
                    -0.85 + 2.13 * k + 0.32 * cb * n.1,
                    0.32 * sb,
                )
            }
        }
        _ => {
            let r = 0.39 + 0.11 * (3. * b).cos();
            let (s, c) = (b + 2. * a).sin_cos();
            V((1. + r * c) * ca, (1. + r * c) * sa, r * s)
        }
    }
}

// Project a mesh once, outside the triangle loop. Fit in physical scene
// coordinates so a circle stays round at every dot resolution.
fn project(vertices: &mut [V], scene: u8, t: f32, c: &Canvas) {
    let (roll, pitch, yaw) = match scene {
        0 => (
            t * 0.49,
            0.92 + 0.31 * (t * 0.56).sin(),
            0.20 * (t * 0.35).cos(),
        ),
        1 => (t * 0.37, 0.29 * (t * 0.63).sin(), 0.38 * (t * 0.45).cos()),
        2 => (
            0.12 * (t * 0.4).sin(),
            0.25 * (t * 0.6).cos(),
            0.89 * (t * 0.49 + 0.38).sin(),
        ),
        3 => (
            t * 0.31,
            0.84 + 0.31 * (t * 0.57).sin(),
            0.27 * (t * 0.32).cos(),
        ),
        _ => (t * 0.23, t * 0.34 + 0.4, t * 0.43),
    };
    let (sr, cr) = roll.sin_cos();
    let (sp, cp) = pitch.sin_cos();
    let (sy, cy) = yaw.sin_cos();
    let mut min = V(f32::MAX, f32::MAX, f32::MAX);
    let mut max = V(f32::MIN, f32::MIN, f32::MIN);
    for v in vertices.iter_mut() {
        let V(x, y, z) = *v;
        let (x, y) = (x * cr - y * sr, x * sr + y * cr);
        let (y, z) = (y * cp - z * sp, y * sp + z * cp);
        *v = V(x * cy + z * sy, y, z * cy - x * sy);
        min = V(min.0.min(v.0), min.1.min(v.1), min.2.min(v.2));
        max = V(max.0.max(v.0), max.1.max(v.1), max.2.max(v.2));
    }
    let extent = max - min;
    let scale = (292. / extent.0).min(171. / extent.1);
    for v in vertices {
        v.0 = (160. + (v.0 - (max.0 + min.0) * 0.5) * scale) * c.w as f32 / 320.;
        v.1 = (96. + (v.1 - (max.1 + min.1) * 0.5) * scale) * c.h as f32 / 192.;
        v.2 *= scale * c.h as f32 / 192.;
    }
}

struct Raster<'a> {
    c: &'a mut Canvas,
    depth: Vec<f32>,
}

impl Raster<'_> {
    // The three edge weights refer to the sides opposite a, b and d.
    // Zero weight hides the triangulation diagonals between grid lines.
    fn face(&mut self, a: V, b: V, d: V, ink: [f32; 3], crystal: bool) {
        let ab = b - a;
        let ad = d - a;
        let normal = ab.cross(ad);
        let area = normal.2;
        if area.abs() < 0.0001 {
            return;
        }
        let n = normal.unit();
        let diffuse = ((-0.46 * n.0 - 0.69 * n.1 + 0.54 * n.2) * area.signum()).max(0.);
        let rim = (1. - n.2.abs()).powi(3);
        let fill = 0.048 + 0.37 * diffuse + 0.33 * rim + 0.24 * diffuse.powi(10);
        let width = self.c.w;
        let x0 = a.0.min(b.0).min(d.0) as usize;
        let x1 = (a.0.max(b.0).max(d.0).ceil() as usize).min(width);
        let y0 = a.1.min(b.1).min(d.1) as usize;
        let y1 = (a.1.max(b.1).max(d.1).ceil() as usize).min(self.c.h);
        // Gradients of the barycentric coordinates are constant across a triangle.
        let (ux, uy) = (ad.1 / area, -ad.0 / area);
        let (vx, vy) = (-ab.1 / area, ab.0 / area);
        let half = if crystal { 0.95 } else { 0.64 };
        let w = |x: f32, y: f32| half * (x * x + y * y).sqrt();
        let edge = [w(ux + vx, uy + vy), w(ux, uy), w(vx, vy)];
        for y in y0..y1 {
            let dx = x0 as f32 + 0.5 - a.0;
            let dy = y as f32 + 0.5 - a.1;
            let mut u = ux * dx + uy * dy;
            let mut v = vx * dx + vy * dy;
            for x in x0..x1 {
                let q = 1. - u - v;
                if q >= -0.0001 && u >= -0.0001 && v >= -0.0001 {
                    let z = a.2 + ab.2 * u + ad.2 * v;
                    let index = y * width + x;
                    if z > self.depth[index] {
                        let mut l = fill;
                        if q < edge[0] {
                            l = l.max(ink[0])
                        }
                        if u < edge[1] {
                            l = l.max(ink[1])
                        }
                        if v < edge[2] {
                            l = l.max(ink[2])
                        }
                        if crystal {
                            let inset = q.min(u).min(v);
                            let stroke = edge[0].min(edge[1]).min(edge[2]) * 0.55;
                            if (inset - 0.085).abs() < stroke {
                                l = 0.02
                            }
                            if (inset - 0.16).abs() < stroke {
                                l = 0.83
                            }
                            if inset > 0.288 {
                                l = 1.
                            }
                        }
                        self.depth[index] = z;
                        self.c.pixel(x, y, l.min(1.));
                    }
                }
                u += ux;
                v += vx;
            }
        }
    }

    fn icosahedron(&mut self, t: f32) {
        let mut v = [V::default(); 12];
        let s = 1. / 5f32.sqrt();
        for i in 0..10 {
            let (y, x) = (i as f32 * TAU / 10.).sin_cos();
            v[i + 1] = V(2. * s * x, 2. * s * y, if i % 2 == 0 { s } else { -s });
        }
        v[0] = V(0., 0., 1.);
        v[11] = V(0., 0., -1.);
        project(&mut v, 4, t, self.c);
        for i in 0..10 {
            let a = v[i + 1];
            let b = v[(i + 1) % 10 + 1];
            let d = v[(i + 2) % 10 + 1];
            let pole = if i % 2 == 0 { v[0] } else { v[11] };
            self.face(a, b, d, [1.; 3], true);
            self.face(a, d, pole, [1.; 3], true);
        }
    }
}

pub fn draw(c: &mut Canvas, scene: u8, time: f32) {
    if c.w == 0 || c.h == 0 {
        return;
    }
    let depth = vec![f32::NEG_INFINITY; c.w * c.h];
    let mut raster = Raster { c, depth };
    if scene == 4 {
        raster.icosahedron(time);
        return;
    }
    let (steps, sides, spacing) = match raster.c.h {
        0..=60 => (48, 12, 8),
        61..=110 => (72, 12, 6),
        _ => (96, 24, 4),
    };
    let mut vertices = Vec::with_capacity((steps + 1) * (sides + 1));
    for i in 0..=steps {
        for j in 0..=sides {
            vertices.push(surface(
                scene,
                i as f32 / steps as f32,
                j as f32 / sides as f32,
            ));
        }
    }
    project(&mut vertices, scene, time, raster.c);
    let ring = |i: usize| if i.is_multiple_of(spacing) { 0.89 } else { 0. };
    let strand = |j: usize| {
        if scene == 0 && (j == 0 || j == sides) {
            1.
        } else if j.is_multiple_of(if sides == 24 { 3 } else { 4 }) {
            0.80
        } else {
            0.
        }
    };
    for i in 0..steps {
        for j in 0..sides {
            let k = i * (sides + 1) + j;
            let (a, b) = (vertices[k], vertices[k + 1]);
            let (d, e) = (vertices[k + sides + 1], vertices[k + sides + 2]);
            raster.face(a, b, d, [0., strand(j), ring(i)], false);
            raster.face(e, d, b, [0., strand(j + 1), ring(i + 1)], false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn seams_match() {
        for scene in 0..4 {
            for j in 0..24 {
                let v = j as f32 / 24.;
                let end = match scene {
                    0 => 1. - v,
                    2 => 0.5 - v,
                    _ => v,
                };
                let V(x, y, z) = surface(scene, 0., v) - surface(scene, 1., end);
                assert!(x.abs() + y.abs() + z.abs() < 0.0001);
            }
        }
    }
}
