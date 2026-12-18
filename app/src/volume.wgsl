// Matching reference: medimg_core::RayCaster. No hardware texture filtering:
// this path interpolates the same eight f32 samples, in the same order.
struct Grid {
    size: vec4f,        // nx, ny, nz, square output side
    right: vec4f,       // index delta per screen pixel, cutoff
    down: vec4f,        // index delta per screen pixel, transfer width
    forward: vec4f,     // index delta per mm, extinction multiplier
    steps: vec4f,       // step length in mm
}
@group(0) @binding(0) var<uniform> g: Grid;
@group(0) @binding(1) var<storage, read> voxels: array<f32>;
@group(0) @binding(2) var<storage, read_write> pixels: array<vec4f>;

fn intensity(index: vec3f) -> f32 {
    let p = clamp(index, vec3f(0.), g.size.xyz - 1.);
    let lo = vec3u(p);
    let hi = min(lo + 1u, vec3u(g.size.xyz) - 1u);
    let t = fract(p);
    let n = vec3u(g.size.xyz);
    let addr = lo.x + n.x * (lo.y + n.y * lo.z);
    let offset = (hi - lo) * vec3u(1u, n.x, n.x * n.y);
    let y = addr + offset.y;
    let z = addr + offset.z;
    let yz = y + offset.z;
    let a = mix(voxels[addr], voxels[addr + offset.x], t.x);
    let b = mix(voxels[y], voxels[y + offset.x], t.x);
    let c = mix(voxels[z], voxels[z + offset.x], t.x);
    let d = mix(voxels[yz], voxels[yz + offset.x], t.x);
    return mix(mix(a, b, t.y), mix(c, d, t.y), t.z);
}

fn march(pixel: vec2u) -> vec4f {
    let xy = vec2f(pixel) + 0.5 - 0.5 * g.size.w;
    let start = g.right.xyz * xy.x + g.down.xyz * xy.y;
    let dir = g.forward.xyz;
    let half_size = 0.5 * g.size.xyz;
    var near = -3.4e38;
    var far = 3.4e38;
    for (var axis = 0u; axis < 3u; axis++) {
        if dir[axis] == 0. {
            if start[axis] < -half_size[axis] || start[axis] >= half_size[axis] {
                return vec4f(0.);
            }
        } else {
            let a = (-half_size[axis] - start[axis]) / dir[axis];
            let b = (half_size[axis] - start[axis]) / dir[axis];
            near = max(near, min(a,b));
            far = min(far, max(a,b));
        }
    }
    if far <= near { return vec4f(0.); }
    let distance = far - near;
    let step_mm = g.steps.x;
    let count = min(u32(ceil(distance / step_mm)), 8192u);
    var rgba = vec4f(0.);
    for (var i = 0u; i < count; i++) {
        let travelled = f32(i) * step_mm;
        let ds = min(distance - travelled, step_mm);
        if ds <= 0. { break; }
        let index = start + dir * (near + travelled + 0.5 * ds) + (half_size - 0.5);
        let t = clamp((intensity(index) - g.right.w) / g.down.w, 0., 1.);
        let cool = vec3f(0.04, 0.40, 0.64);
        let warm = vec3f(1., 0.22, 0.05);
        let ivory = vec3f(1., 0.88, 0.66);
        let rgb = mix(mix(cool, warm, clamp((t - 0.16) / 0.44, 0., 1.)),
                      ivory, clamp((t - 0.65) / 0.35, 0., 1.));
        let sigma = g.forward.w * t * (0.032 + 0.42 * t * t);
        let weight = (1. - rgba.a) * (1. - exp(-sigma * ds));
        rgba += vec4f(rgb, 1.) * weight;
        if rgba.a >= 0.99999 { break; }
    }
    return rgba;
}

@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let side = u32(g.size.w);
    if id.x < side && id.y < side {
        pixels[id.x + id.y * side] = march(id.xy);
    }
}
