use crate::{Geometry, Volume};
use std::{array, collections::BTreeMap, sync::LazyLock};

type Point = [f64; 3];

fn sub(a: Point, b: Point) -> Point {
    array::from_fn(|i| a[i] - b[i])
}

fn cross([x, y, z]: Point, [u, v, w]: Point) -> Point {
    [y * w - z * v, z * u - x * w, x * v - y * u]
}

fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// 物理坐标（mm）下的闭合网格。三角形共享顶点，右手法向从前景指向背景。
#[derive(Clone, Debug)]
pub struct Surface {
    pub vertices: Vec<[f64; 3]>,
    pub triangles: Vec<[usize; 3]>,
    geometry: Geometry,
}

impl Surface {
    /// 沿物理 X/Y/Z 轴的包围盒尺寸，空网格没有尺寸。
    pub fn dimensions_mm(&self) -> Option<[f64; 3]> {
        let mut low = *self.vertices.first()?;
        let mut high = low;
        for p in &self.vertices {
            for i in 0..3 {
                low[i] = low[i].min(p[i]);
                high[i] = high[i].max(p[i]);
            }
        }
        Some(sub(high, low))
    }

    pub fn area_mm2(&self) -> f64 {
        let mut area = 0.0;
        for t in &self.triangles {
            let [a, b, c] = t.map(|i| self.vertices[i]);
            let n = cross(sub(b, a), sub(c, a));
            area += dot(n, n).sqrt();
        }
        area / 2.0
    }

    /// 以网格上的一点为公共顶点，累加有向四面体体积，空腔自然扣除。
    pub fn volume_mm3(&self) -> f64 {
        let Some(&origin) = self.vertices.first() else {
            return 0.0;
        };
        let mut volume = 0.0;
        for t in &self.triangles {
            let [a, b, c] = t.map(|i| sub(self.vertices[i], origin));
            volume += dot(a, cross(b, c));
        }
        volume / 6.0
    }

    /// 与原体整数切片相交的线段，端点为连续索引坐标；轴号 0/1/2，越界返回空。
    pub fn slice_segments(&self, axis: usize, index: usize) -> Vec<[[f64; 3]; 2]> {
        let mut segments = Vec::new();
        if axis >= 3 {
            return segments;
        }
        // 顶点只在采样边中点，按半格舍入，消除物理坐标逆变换的浮点误差。
        let points: Vec<_> = self
            .vertices
            .iter()
            .map(|&p| self.geometry.continuous(p).map(|x| (2.0 * x).round() * 0.5))
            .collect();
        let plane = index as f64;
        for &[a, b, c] in &self.triangles {
            // 每个三角形局限在一个单元，整数截线必为公共边。只取正侧的那一份。
            for [i, j, k] in [[a, b, c], [b, c, a], [c, a, b]] {
                if points[i][axis] == plane && points[j][axis] == plane && points[k][axis] > plane {
                    segments.push([points[i], points[j]]);
                }
            }
        }
        segments
    }
}

// 角点编号为 x + 2y + 4z。一条被切过的边由前景端、背景端唯一确定。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Edge(usize, usize);

impl Edge {
    fn axis(self) -> usize {
        (self.0 ^ self.1).trailing_zeros() as usize
    }

    fn base(self) -> [usize; 3] {
        array::from_fn(|i| ((self.0 & self.1) >> i) & 1)
    }

    fn midpoint(self) -> Point {
        let mut p = self.base().map(|x| x as f64);
        p[self.axis()] = 0.5;
        p
    }
}

type Patch = Vec<[Edge; 3]>;

// 非平面环不能随意连成扇形。枚举以首尾为边的三角形，余下两条链分别剖分。
fn triangulate(ring: &[Edge]) -> Option<(f64, Patch)> {
    if ring.len() == 2 {
        return Some((0.0, vec![]));
    }
    let mut best = None;
    for i in 1..ring.len() - 1 {
        let triangle = [ring[0], ring[i], ring[ring.len() - 1]];
        let [a, b, c] = triangle.map(Edge::midpoint);
        let normal = cross(sub(b, a), sub(c, a));
        // 每个交点沿前景到背景的方向都必须穿出三角形，排除退化、翻面及贴面三角形。
        if !triangle.iter().all(|e| {
            let direction = if e.0 < e.1 { 1.0 } else { -1.0 };
            normal[e.axis()] * direction > 0.0
        }) {
            continue;
        }
        let Some((u, mut left)) = triangulate(&ring[..=i]) else {
            continue;
        };
        let Some((v, right)) = triangulate(&ring[i..]) else {
            continue;
        };
        // 边界相同，选择占用前景体积较小的解，避免环的起点影响体积。
        let cost = dot(a, normal) + u + v;
        if best.as_ref().is_none_or(|(old, _)| cost < *old) {
            left.extend(right);
            left.push(triangle);
            best = Some((cost, left));
        }
    }
    best
}

fn make_case(bits: usize) -> Patch {
    // 从外面看逆时针绕面，沿连续前景从进入边连到离开边；棋盘格的两个前景角分开。
    let faces = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    let inside = |v: usize| bits & (1 << v) != 0;
    let mut links = BTreeMap::new();
    for face in faces {
        for i in 0..4 {
            let (a, b) = (face[(i + 3) % 4], face[i]);
            if !inside(a) && inside(b) {
                let mut j = i;
                while inside(face[(j + 1) % 4]) {
                    j = (j + 1) % 4;
                }
                links.insert(Edge(b, a), Edge(face[j], face[(j + 1) % 4]));
            }
        }
    }
    let mut patch = vec![];
    #[expect(
        clippy::expect_used,
        reason = "固定 256 种二值构型的内部不变量，测试逐一穷举"
    )]
    while let Some((start, mut next)) = links.pop_first() {
        let mut ring = vec![start];
        while next != start {
            ring.push(next);
            next = links.remove(&next).expect("单元六面的有向线段应形成闭环");
        }
        patch.extend(triangulate(&ring).expect("二值单元的环应能朝外剖分").1);
    }
    patch
}

/// 二值 Marching Cubes：非零为前景，体外作背景，按 0.5 等值面重建。
pub fn marching_cubes(mask: &Volume<u8>) -> Surface {
    static CASES: LazyLock<[Patch; 256]> = LazyLock::new(|| array::from_fn(make_case));
    let cases = &*CASES;
    let geometry = mask.geometry();
    let [i, j, k] = geometry.axes();
    let reflected = dot(i, cross(j, k)) < 0.0;
    let mut mesh = Surface {
        vertices: vec![],
        triangles: vec![],
        geometry,
    };
    let [w, h, d] = mask.dims();
    // 补一圈零，不复制整份体数据；循环坐标 1 对应原体索引 0。
    let zero = vec![0; w];
    let row = |y: usize, z: usize| -> &[u8] {
        if y == 0 || y > h || z == 0 || z > d {
            return &zero;
        }
        let offset = ((z - 1) * h + y - 1) * w;
        &mask.data()[offset..offset + w]
    };
    // 按边的低端点和方向复用顶点，只缓存相邻两层。
    let empty = [usize::MAX; 3];
    let mut cache = [(); 2].map(|_| vec![empty; (w + 2) * (h + 2)]);
    for z in 0..=d {
        cache.swap(0, 1);
        cache[1].fill(empty);
        for y in 0..=h {
            let rows = [row(y, z), row(y + 1, z), row(y, z + 1), row(y + 1, z + 1)];
            let mut bits = 0;
            for x in 0..=w {
                // 前一单元的右面成为当前左面，只读四个新角点。
                bits = (bits & 0xaa) >> 1;
                if x < w {
                    let [a, b, c, d] = rows.map(|r| usize::from(r[x] != 0));
                    bits |= a << 1 | b << 3 | c << 5 | d << 7;
                }
                for triangle in &cases[bits] {
                    let mut ids = triangle.map(|edge| {
                        let [dx, dy, dz] = edge.base();
                        let slot = &mut cache[dz][(y + dy) * (w + 2) + x + dx][edge.axis()];
                        if *slot == usize::MAX {
                            *slot = mesh.vertices.len();
                            let p = edge.midpoint();
                            let q = array::from_fn(|i| [x, y, z][i] as f64 - 1.0 + p[i]);
                            mesh.vertices.push(geometry.physical(q));
                        }
                        *slot
                    });
                    if reflected {
                        ids.swap(1, 2);
                    }
                    mesh.triangles.push(ids);
                }
            }
        }
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn reflected_boundary_sample_is_an_octahedron() {
        let axes = [[0., 1., 0.], [1., 0., 0.], [0., 0., 1.]];
        let g = Geometry::new([10., 20., 30.], [2., 4., 6.], axes).unwrap();
        let mesh = marching_cubes(&Volume::new([2, 1, 1], g, vec![0, 1]).unwrap());
        // 中心 (10,22,30)，物理三轴半径 2、1、3。八个直角四面体，每个体积 2×1×3/6。
        assert_eq!(mesh.vertices.len(), 6);
        assert_eq!(mesh.triangles.len(), 8);
        assert!(mesh.vertices.contains(&[12., 22., 30.]));
        assert_eq!(mesh.dimensions_mm(), Some([4., 2., 6.]));
        assert_eq!(mesh.volume_mm3(), 8.);
        assert_eq!(mesh.area_mm2(), 28.);
        let segments = mesh.slice_segments(2, 0);
        assert_eq!(segments.len(), 4);
        for [a, b] in segments {
            assert!(a[2] == 0. && b[2] == 0.);
            assert_eq!((a[0] - b[0]).abs(), 0.5);
            assert_eq!((a[1] - b[1]).abs(), 0.5);
        }
        assert!(mesh.slice_segments(0, 0).is_empty());
    }

    #[test]
    fn all_binary_cells_close_without_degenerate_or_duplicate_edges() {
        let axes = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
        let g = Geometry::new([0.; 3], [1.; 3], axes).unwrap();
        for bits in 0..=255u8 {
            let data = (0..8).map(|i| (bits >> i) & 1).collect();
            let mesh = marching_cubes(&Volume::new([2; 3], g, data).unwrap());
            assert_eq!(mesh.dimensions_mm().is_none(), bits == 0);
            assert_eq!(mesh.volume_mm3() > 0., bits != 0);
            let mut edges = BTreeSet::new();
            for &[i, j, k] in &mesh.triangles {
                let [a, b, c] = [i, j, k].map(|v| mesh.vertices[v]);
                assert_ne!(cross(sub(b, a), sub(c, a)), [0.; 3]);
                for edge in [(i, j), (j, k), (k, i)] {
                    assert!(edges.insert(edge), "重复的有向边，构型 {bits}");
                }
            }
            assert!(
                edges.iter().all(|&(i, j)| edges.contains(&(j, i))),
                "裂缝，构型 {bits}"
            );
            if bits == 0b1001 {
                // 同一面上仅对角相邻的两点，截面应是两个不相连的菱形。
                let segments = mesh.slice_segments(2, 0);
                assert_eq!(segments.len(), 8);
                for [a, b] in segments {
                    assert_eq!(a[0] + a[1] < 1., b[0] + b[1] < 1.);
                }
            }
        }
    }
}
