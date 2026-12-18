//! Orthographic projection in millimetres, also used for volume rays.
use bevy::{prelude::*, sprite::Anchor};
use medimg_core::{Surface, Volume, marching_cubes};

use crate::{View, board::frame, canvas::*};

#[derive(Clone, Copy, PartialEq)]
pub struct Orbit {
    pub yaw: f32,
    pub pitch: f32,
    pub zoom: f32,
}

impl Orbit {
    /// At zero rotation: screen right = L, down = I, depth = P.
    pub fn basis(self) -> Mat3 {
        let (s, c) = self.yaw.sin_cos();
        let (t, u) = self.pitch.sin_cos();
        let right = vec3(c, s, 0.);
        let forward = vec3(-s * u, c * u, -t);
        Mat3::from_cols(right, forward.cross(right), forward)
    }

    pub fn span_mm<T>(self, v: &Volume<T>) -> f32 {
        let steps = v.geometry().spacing();
        let size = v.dims();
        (0..3)
            .map(|a| (steps[a] * size[a] as f64) as f32)
            .fold(0., f32::max)
            * 1.15
            / self.zoom
    }

    pub fn adjust(&mut self, delta: Vec2, scroll: isize) {
        self.yaw -= delta.x * 0.009;
        self.pitch = (self.pitch + delta.y * 0.009).clamp(-1.56, 1.56);
        self.zoom = (self.zoom * 1.1_f32.powf(scroll as f32)).clamp(0.5, 4.);
    }

    pub fn compass(self, c: &mut Canvas, cell: Rect) {
        let centre = cell.min + vec2(43., 73.);
        let to_camera = self.basis().transpose();
        for (label, axis, color) in [
            ("L", Vec3::X, PINK),
            ("P", Vec3::Y, MINT),
            ("S", Vec3::Z, BLUE),
        ] {
            let dir = (to_camera * axis).truncate();
            if dir.length() > 0.18 {
                c.line(centre, centre + dir * 23., color);
                c.label(
                    centre + dir * 23. + dir.normalize() * 9.,
                    Anchor::CENTER,
                    12.,
                    color,
                    label,
                );
            }
        }
    }
}

pub fn viewport(cell: Rect) -> Rect {
    let side = (cell.height() - 72.).min(cell.width() - 20.).floor();
    Rect::from_center_size(cell.center(), Vec2::splat(side))
}

struct Cut {
    layer: usize,
    segments: Vec<[[f64; 3]; 2]>,
}

pub struct Model {
    mesh: Surface,
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    measurements: String,
    cuts: [Option<Cut>; 3],
    image: Option<(Orbit, usize, Vec<Ink>)>,
}

impl Model {
    pub fn new(labels: &Volume<u8>) -> Self {
        let mesh = marching_cubes(labels);
        let measurements = match mesh.dimensions_mm() {
            Some([x, y, z]) => format!(
                "{x:.1} x {y:.1} x {z:.1} mm  /  {:.2} mL",
                mesh.volume_mm3() / 1000.
            ),
            None => "Empty mask".into(),
        };
        let mid = labels.dims().map(|n| (n - 1) as f64 / 2.);
        let center = labels.geometry().physical(mid);
        let positions: Vec<_> = mesh
            .vertices
            .iter()
            .map(|p| Vec3::from_array(std::array::from_fn(|a| (p[a] - center[a]) as f32)))
            .collect();
        let mut normals = vec![Vec3::ZERO; positions.len()];
        for &[i, j, k] in &mesh.triangles {
            let face = (positions[j] - positions[i]).cross(positions[k] - positions[i]);
            for v in [i, j, k] {
                normals[v] += face;
            }
        }
        // Smooth only the lighting. Geometry, measurements and cuts are unchanged.
        for n in &mut normals {
            *n = n.normalize_or_zero();
        }
        Self {
            mesh,
            positions,
            normals,
            measurements,
            cuts: [const { None }; 3],
            image: None,
        }
    }

    pub fn update_cuts(&mut self, point: [usize; 3]) {
        for (axis, layer) in point.into_iter().enumerate() {
            if self.cuts[axis]
                .as_ref()
                .is_none_or(|cut| cut.layer != layer)
            {
                self.cuts[axis] = Some(Cut {
                    layer,
                    segments: self.mesh.slice_segments(axis, layer),
                });
            }
        }
    }

    pub fn cut(&self, axis: usize) -> &[[[f64; 3]; 2]] {
        self.cuts[axis].as_ref().map_or(&[], |cut| &cut.segments)
    }

    pub fn show(&mut self, c: &mut Canvas, cell: Rect, view: &View, labels: &Volume<u8>) {
        frame(
            c,
            cell,
            "04   SURFACE",
            &format!("{} TRI", self.mesh.triangles.len()),
            GOLD,
        );
        let rect = viewport(cell);
        let n = rect.width() as usize;
        if self
            .image
            .as_ref()
            .is_none_or(|(pose, size, _)| *pose != view.orbit || *size != n)
        {
            let image = self.rasterize(view.orbit, n, view.orbit.span_mm(labels));
            self.image = Some((view.orbit, n, image));
        }
        if let Some((_, _, image)) = &self.image {
            c.image(rect, |uv| {
                let p = (uv * n as f32).as_uvec2();
                image[p.x as usize + p.y as usize * n]
            });
        }
        view.orbit.compass(c, cell);
        c.label(
            vec2(cell.center().x, cell.max.y - 17.),
            Anchor::CENTER,
            13.,
            GOLD,
            &self.measurements,
        );
    }

    /// A small software z-buffer, not a second geometric reconstruction.
    fn rasterize(&self, orbit: Orbit, n: usize, span: f32) -> Vec<Ink> {
        let mut image = vec![FILM; n * n];
        let mut depth = vec![f32::INFINITY; n * n];
        let transform = orbit.basis().transpose();
        let scale = n as f32 / span;
        let light = vec3(-0.5, -0.7, -0.9).normalize();
        let vertices: Vec<_> = self
            .positions
            .iter()
            .zip(&self.normals)
            .map(|(&p, &normal)| {
                let projected = transform * p * scale + Vec3::splat(n as f32 * 0.5 - 0.5);
                let normal = transform * normal;
                let shade =
                    (0.23 + 0.67 * normal.dot(light).max(0.) + 0.1 * (1. - normal.z.abs())).min(1.);
                (projected, shade)
            })
            .collect();
        for t in &self.mesh.triangles {
            let [(a, la), (b, lb), (c, lc)] = t.map(|i| vertices[i]);
            let ab = (b - a).truncate();
            let ac = (c - a).truncate();
            let area = ab.perp_dot(ac);
            if area >= 0. {
                continue;
            }
            let lo = a.min(b).min(c).ceil().as_uvec3();
            let hi = a
                .max(b)
                .max(c)
                .floor()
                .as_uvec3()
                .min(UVec3::splat(n as u32 - 1));
            for y in lo.y..=hi.y {
                for x in lo.x..=hi.x {
                    let q = vec2(x as f32, y as f32) - a.truncate();
                    let u = q.perp_dot(ac) / area;
                    let v = ab.perp_dot(q) / area;
                    let w = 1. - u - v;
                    if u.min(v).min(w) < -1e-5 {
                        continue;
                    }
                    let i = y as usize * n + x as usize;
                    let z = w * a.z + u * b.z + v * c.z;
                    if z < depth[i] {
                        depth[i] = z;
                        let l = w * la + u * lb + v * lc;
                        image[i] = [(255. * l) as u8, (204. * l) as u8, (142. * l) as u8, 255];
                    }
                }
            }
        }
        image
    }
}
