// The map's ground: photographed surfaces (grass, soil, sand…) tiled in world space and
// lit by the sun through their normal maps.
//
// Same vertices, instances and frame as the scenery (shaders/props.wgsl). Group 2 holds
// up to eight surface layers in texture arrays: color (sRGB albedo, occlusion baked in)
// and normal (OpenGL convention, green up the image; alpha: a height for blending), each
// layer with its own repeat size. Two weight maps over the map (an array, four layers per
// RGBA texel) say how much of each layer lies where; where they sum to zero (water) the
// ground's painted texture (group 1) shows, as before. A shade map over the same area as
// the painted texture darkens the ground under props (baked contact shadows). A layer
// may glow in its lowest places (lava in the cracks between stones), unlit by the sun.
//
// Tiling: each layer is sampled on a triangle grid (hex tiling, after Heitz & Neyret
// 2018): the three corners of the triangle around a point each show the texture shifted
// and turned at random, blended by closeness, so no repeat ever lines up. Each normal is
// turned back with its sample. Where layers meet, the higher surface wins (weight plus
// height), so stones poke through grass instead of fading into it.
//
// Cost: each pixel draws its two heaviest layers only, the second only where it lies at
// all (most of a meadow is one layer), each on one plane or, on steep slopes, two (see
// Relief below). Each of the two layers fades out as its weight nears the
// third heaviest, the same way for both, so no seam shows where any two trade places
// (except where all three weigh alike). A layer's reads
// are never split by branches: reads in separate branches wait for each other, which
// on a small integrated GPU made the ground three times slower.
//
// Relief: the ground mesh rises and falls (src/game/world/relief.rs). The photos are laid
// on the two of the world's planes (ground, x = const, z = const) the surface faces most,
// blended by how much it faces each (biplanar mapping, after Inigo Quilez): the ground
// plane alone wherever the slope is gentler than about 35° (most of the map), so the
// cost doubles on steep slopes only. Laid straight down, a steep slope stretched the
// photos into streaks; laid along the line of sight, they slid over the slopes as the
// camera turned. Each plane's normal map tilts the surface's own normal (whiteout
// blend), so slopes are lit by the sun. The weight and shade maps stay on the surface.
// The hovered tile's frame is drawn here too: the flat square at the height of the
// tile's middle where it shows along the line of sight, over whatever ground shows
// there, so its shape never changes on a slope.
//
// Cache: the ground's look (`fs_main`) costs far more than the rest of the 3D layer
// (on a small integrated GPU, kept busy every frame, it ran hot and slowed down), yet
// stays the same while the camera and the lands do. So it is drawn into the ground's
// cache only when they change, and each frame the ground's mesh is drawn with
// `fs_cover`, which takes its look from the cache and adds what does change over it
// (the hovered tile's frame, the ring, the faded rim, the fog of war; see `overlay`).
// A pan of the (orthographic) camera moves the whole picture by whole pixels (the
// camera snaps to them), so `fs_shift` moves the cache's picture into its other page
// and `fs_main` draws only the bands at the edge that it does not reach. Any other
// change (a zoom, a turn, spreading lands) is drawn at a third of the size (a draft, a
// ninth of the cost) while it goes on; once it stops, the full picture is drawn a band
// of rows a frame, and shown once whole.
//
// Spaces: each plane has its (u, v) along two world axes and its up along the third:
// the ground plane (x, z; up y), the x plane (z, y; up x), the z plane (x, y; up z). A
// normal map's (x, y) point along +u and up the image (-v); in (u, v, up) terms that is
// (x, -y, z). A point at height y lies on the line of sight through the plain point
// world.xz - sight.xy * y.

const MAX_LAYERS: i32 = 8;
// Triangle grid corners per texture repeat, and how sharply their samples blend.
const GRID_SCALE: f32 = 2.0;
const GRID_SHARPNESS: f32 = 3.0;
// Where layers meet: how much height counts against weight, and how soft the edge is.
const HEIGHT_SHARE: f32 = 0.5;
const BLEND_SOFTNESS: f32 = 0.1;
// A drawn layer fades in over this much weight above the third heaviest.
const THIRD_FADE: f32 = 0.15;
// Biplanar mapping: a plane counts once the surface faces it more than it faces all
// three alike (1/√3), and how sharply the two planes blend.
const PLANE_FLOOR: f32 = 0.57735027;
const PLANE_SHARPNESS: f32 = 2.0;
// No local arrays below: indexed by a variable, some drivers keep them in slow memory.

struct Frame {
    clip_from_world: mat4x4<f32>,
    light_from_world: mat4x4<f32>,
    // xyz: unit vector towards the light, in the lighting frame; w: ambient level.
    light: vec4<f32>,
    surface: vec4<f32>,
    // x, y: the map's size along world x and z; z: fade width; w: 1 to darken what the
    // sight map has not seen.
    map: vec4<f32>,
    // A square frame on the ground: x, y its corner (world x, z), z its side, w its line
    // width; square_color: rgb (linear, unlit), a 1 when shown.
    square: vec4<f32>,
    square_color: vec4<f32>,
    // x, y: the line of sight's world (x, z) step per unit of height, towards the eye
    // (see Spaces above); z: the height of the square's plane.
    sight: vec4<f32>,
    // The wind (see shaders/props.wgsl); the ground does not sway.
    wind: vec4<f32>,
    // A ring painted on the ground (see ring_paint): x, y its middle (world x, z), z its
    // outer radius, w its turn (radians); ring_color: its gold (linear, unlit), a 1 when
    // shown.
    ring: vec4<f32>,
    ring_color: vec4<f32>,
}

// The ring: marks per turn on its band, and points outwards and inwards; the band's
// dark red, and how much of the ground shows through it.
const TAU: f32 = 6.2831853;
const RING_RUNES: f32 = 16.0;
const RING_POINTS: f32 = 8.0;
const RING_BAND_COLOR: vec3<f32> = vec3<f32>(0.30, 0.03, 0.02);
const RING_BAND_COVER: f32 = 0.85;

struct RingPaint {
    gold: f32,
    band: f32,
}

// 1 between `lo` and `hi`, easing over `aa` at each side.
fn between(x: f32, lo: f32, hi: f32, aa: f32) -> f32 {
    return smoothstep(lo - aa, lo + aa, x) * (1.0 - smoothstep(hi - aa, hi + aa, x));
}

// The ring's gold and band cover at `offset` (world x, z) from its middle; `pixel` is a
// screen pixel's size there, for smooth edges. Measured in radii, polar about the
// middle: rims at 0.72-0.76 and 0.88-0.92 around a band of runes (a stroke across it in
// each of RING_RUNES cells, with a tick near alternate ends), RING_POINTS points from
// the outer rim to 1.04, and as many from the inner rim in to 0.56. The outer part turns
// by `angle`, the inner points the other way, a little faster.
fn ring_paint(offset: vec2<f32>, radius: f32, angle: f32, pixel: f32) -> RingPaint {
    let r = length(offset) / radius;
    if (r > 1.1 || r < 0.5) {
        return RingPaint(0.0, 0.0);
    }
    let aa = pixel / radius;
    let theta = atan2(offset.y, offset.x);
    let outer = fract((theta + angle) / TAU);
    let inner = fract((theta - angle * 1.5) / TAU);
    let band = between(r, 0.74, 0.90, aa);
    let rims = between(r, 0.72, 0.76, aa) + between(r, 0.88, 0.92, aa);
    // A pixel along the circle, in cells of each kind.
    let rune_aa = aa * RING_RUNES / (TAU * r);
    let point_aa = aa * RING_POINTS / (TAU * r);
    let cell = fract(outer * RING_RUNES);
    let index = floor(outer * RING_RUNES);
    let stroke = between(cell, 0.44, 0.56, rune_aa) * between(r, 0.775, 0.865, aa);
    let tick_at = select(0.845, 0.795, index % 2.0 < 1.0);
    let tick = between(cell, 0.3, 0.7, rune_aa) * between(r, tick_at - 0.012, tick_at + 0.012, aa);
    let p = abs(fract(outer * RING_POINTS) - 0.5);
    let out_half = 0.2 * (1.0 - clamp((r - 0.9) / 0.14, 0.0, 1.0));
    let points = (1.0 - smoothstep(out_half - point_aa, out_half + point_aa, p))
        * between(r, 0.9, 1.04, aa);
    let q = abs(fract(inner * RING_POINTS) - 0.5);
    let in_half = 0.14 * (1.0 - clamp((0.74 - r) / 0.18, 0.0, 1.0));
    let inner_points = (1.0 - smoothstep(in_half - point_aa, in_half + point_aa, q))
        * between(r, 0.56, 0.74, aa);
    return RingPaint(clamp(rims + stroke + tick + points + inner_points, 0.0, 1.0), band);
}

struct Detail {
    // World units per repeat: layer i in sizes[i / 4][i % 4].
    sizes: array<vec4<f32>, 2>,
    // x: layer count; y: brightness; z: relief (scales the normals' slopes).
    params: vec4<f32>,
    // Layer i's glow in glows[i]: rgb its color (linear), a the height below which it
    // glows, the more the lower.
    glows: array<vec4<f32>, 8>,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var sight: texture_2d<f32>;
@group(0) @binding(2) var sight_sampler: sampler;

// What the player has not seen keeps this much of its light (see `sight` below).
const UNSEEN_LIGHT: f32 = 0.1;

// How much of its light a point keeps under the fog of war: the sight map holds a byte
// a tile, sampled between tile middles; the edge eases in over about a tile. Sampled at
// level 0, as the map has no mips, so it may run in non-uniform control flow too.
fn sight_light(at: vec2<f32>) -> f32 {
    if (frame.map.w < 0.5 || frame.map.x <= 0.0 || frame.map.y <= 0.0) {
        return 1.0;
    }
    let seen = textureSampleLevel(sight, sight_sampler, at / frame.map.xy, 0.0).r;
    return mix(UNSEEN_LIGHT, 1.0, smoothstep(0.0, 1.0, seen));
}
@group(1) @binding(0) var paint: texture_2d<f32>;
@group(1) @binding(1) var paint_sampler: sampler;
@group(2) @binding(0) var weights: texture_2d_array<f32>;
@group(2) @binding(1) var map_sampler: sampler;
@group(2) @binding(2) var colors: texture_2d_array<f32>;
@group(2) @binding(3) var normals: texture_2d_array<f32>;
@group(2) @binding(4) var surface_sampler: sampler;
@group(2) @binding(5) var shade: texture_2d<f32>;
@group(2) @binding(6) var<uniform> detail: Detail;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) texture_weight: f32,
    @location(5) model_0: vec4<f32>,
    @location(6) model_1: vec4<f32>,
    @location(7) model_2: vec4<f32>,
    @location(8) model_3: vec4<f32>,
    @location(9) tint: vec4<f32>,
}

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) world: vec3<f32>,
    @location(2) tint: vec3<f32>,
    @location(3) normal: vec3<f32>,
}

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    let world_from_model = mat4x4<f32>(input.model_0, input.model_1, input.model_2, input.model_3);
    let world = world_from_model * vec4<f32>(input.position, 1.0);
    var output: VertexOutput;
    output.clip = frame.clip_from_world * world;
    output.uv = input.uv;
    output.world = world.xyz;
    output.tint = input.color * input.tint.rgb;
    output.normal = (world_from_model * vec4<f32>(input.normal, 0.0)).xyz;
    return output;
}

/// A well-mixed 32-bit number from a grid point and a seed (integer hash: the same on
/// every GPU).
fn hash_bits(point: vec2<i32>, seed: u32) -> u32 {
    var h = bitcast<u32>(point.x) * 1597334673u ^ bitcast<u32>(point.y) * 3812015801u
        ^ seed * 2798796415u;
    h = (h ^ (h >> 16u)) * 2246822519u;
    h = (h ^ (h >> 13u)) * 3266489917u;
    return h ^ (h >> 16u);
}

/// Two numbers in 0..1 from a grid point and a seed.
fn hash(point: vec2<i32>, seed: u32) -> vec2<f32> {
    let h = hash_bits(point, seed);
    return vec2<f32>(f32(h & 0xffffu), f32(h >> 16u)) / 65535.0;
}

/// Smooth noise in 0..1, one feature per unit.
fn value_noise(p: vec2<f32>, seed: u32) -> f32 {
    let cell = vec2<i32>(floor(p));
    let f = fract(p);
    let s = f * f * (3.0 - 2.0 * f);
    let a = hash(cell, seed).x;
    let b = hash(cell + vec2<i32>(1, 0), seed).x;
    let c = hash(cell + vec2<i32>(0, 1), seed).x;
    let d = hash(cell + vec2<i32>(1, 1), seed).x;
    return mix(mix(a, b, s.x), mix(c, d, s.x), s.y);
}

struct Surface {
    color: vec3<f32>,
    // (u, v, up) from `sample_layer`, world from `sample_planes`; not normalized.
    normal: vec3<f32>,
    height: f32,
}

/// One tap of a layer for one grid corner: the texture turned and shifted at random
/// (the corner decides), `share` of the blend.
fn tap(
    layer: i32,
    corner: vec2<i32>,
    uv: vec2<f32>,
    gx: vec2<f32>,
    gy: vec2<f32>,
    share: f32,
) -> Surface {
    // One hash: 10 bits of turn, 11 bits each of shift.
    let bits = hash_bits(corner, u32(layer) * 2u + 1u);
    let angle = f32(bits & 0x3ffu) * (6.2831853 / 1024.0);
    let shift = vec2<f32>(f32((bits >> 10u) & 0x7ffu), f32(bits >> 21u)) / 2048.0;
    let c = cos(angle);
    let s = sin(angle);
    // Turns uv by `angle`; its transpose turns back.
    let turn = mat2x2<f32>(c, s, -s, c);
    let at = turn * uv + shift;
    let ddx = turn * gx;
    let ddy = turn * gy;
    let color = textureSampleGrad(colors, surface_sampler, at, layer, ddx, ddy).rgb;
    let texel = textureSampleGrad(normals, surface_sampler, at, layer, ddx, ddy);
    // The map's (x, up the image) in the turned (u, v) frame, turned back.
    let slope = transpose(turn) * vec2<f32>(texel.x * 2.0 - 1.0, 1.0 - texel.y * 2.0);
    return Surface(
        color * share,
        vec3<f32>(slope * detail.params.z, texel.z * 2.0 - 1.0) * share,
        texel.a * share,
    );
}

fn add(a: Surface, b: Surface) -> Surface {
    return Surface(a.color + b.color, a.normal + b.normal, a.height + b.height);
}

/// One layer at world point `world` (x, z), hex-tiled; `dx`, `dy`: the point's change
/// to the next pixel across and down (for mip selection inside non-uniform branches).
fn sample_layer(layer: i32, world: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>) -> Surface {
    let size = max(detail.sizes[layer / 4][layer % 4], 1e-3);
    let uv = world / size;
    let gx = dx / size;
    let gy = dy / size;

    // The triangle of the skewed grid around uv: its corners and their closeness.
    let skewed = mat2x2<f32>(1.0, 0.0, -0.57735027, 1.15470054) * (uv * GRID_SCALE);
    let base = vec2<i32>(floor(skewed));
    let f = fract(skewed);
    let rest = 1.0 - f.x - f.y;
    let upper = rest <= 0.0;
    let c0 = select(base, base + vec2<i32>(1, 1), upper);
    let c1 = select(base + vec2<i32>(0, 1), base + vec2<i32>(1, 0), upper);
    let c2 = select(base + vec2<i32>(1, 0), base + vec2<i32>(0, 1), upper);
    let closeness = select(
        vec3<f32>(rest, f.y, f.x),
        vec3<f32>(-rest, 1.0 - f.y, 1.0 - f.x),
        upper,
    );
    // A plain average of three samples looks washed out: favor the nearest corner.
    var blend = pow(closeness, vec3<f32>(GRID_SHARPNESS));
    blend = blend / (blend.x + blend.y + blend.z);
    let a = tap(layer, c0, uv, gx, gy, blend.x);
    let b = tap(layer, c1, uv, gx, gy, blend.y);
    let c = tap(layer, c2, uv, gx, gy, blend.z);
    return add(add(a, b), c);
}

/// A world vector in a plane's (u, v, up) terms (see Spaces above), plane 0 being
/// x = const, 1 the ground and 2 z = const; the swap is its own inverse, so it also
/// turns a plane's (u, v, up) back into world terms.
fn plane_swizzle(v: vec3<f32>, plane: i32) -> vec3<f32> {
    return select(select(v.xyz, v.xzy, plane == 1), v.zyx, plane == 0);
}

/// The two planes a surface faces most, and their shares (summing to 1).
struct Planes {
    first: i32,
    second: i32,
    // The second's share is 0 where the first is enough (gentle slopes).
    shares: vec2<f32>,
}

/// The planes for a surface of unit normal `n`: the one it faces most and the next; the
/// one it faces least never counts (it faces it less than all three alike), so dropping
/// it leaves no seam.
fn pick_planes(n: vec3<f32>) -> Planes {
    let a = abs(n);
    let first = select(select(2, 1, a.y >= a.z), 0, a.x > a.y && a.x > a.z);
    let last = select(select(2, 1, a.y < a.z), 0, a.x <= a.y && a.x <= a.z);
    let second = 3 - first - last;
    let faced = vec2<f32>(a[first], a[second]);
    var w = clamp((faced - PLANE_FLOOR) / (1.0 - PLANE_FLOOR), vec2<f32>(0.0), vec2<f32>(1.0));
    w = pow(w, vec2<f32>(PLANE_SHARPNESS));
    w.x = max(w.x, 1e-4);
    return Planes(first, second, w / (w.x + w.y));
}

/// One layer laid on `plane` at world point `world` (`wx`, `wy`: its change to the next
/// pixel across and down), `share` of the blend; its normal tilts the surface normal
/// `n` (whiteout blend in the plane's terms) and comes back in world terms.
fn on_plane(
    layer: i32,
    plane: i32,
    world: vec3<f32>,
    wx: vec3<f32>,
    wy: vec3<f32>,
    n: vec3<f32>,
    share: f32,
) -> Surface {
    let at = plane_swizzle(world, plane).xy;
    let s = sample_layer(layer, at, plane_swizzle(wx, plane).xy, plane_swizzle(wy, plane).xy);
    let bumps = normalize(s.normal + vec3<f32>(0.0, 0.0, 1e-4));
    let up = plane_swizzle(n, plane);
    let tilted = normalize(vec3<f32>(bumps.xy + up.xy, abs(bumps.z) * up.z));
    return Surface(s.color * share, plane_swizzle(tilted, plane) * share, s.height * share);
}

/// One layer on the planes of `planes` (see `on_plane`), its normal in world terms.
fn sample_planes(
    layer: i32,
    planes: Planes,
    world: vec3<f32>,
    wx: vec3<f32>,
    wy: vec3<f32>,
    n: vec3<f32>,
) -> Surface {
    var surface = on_plane(layer, planes.first, world, wx, wy, n, planes.shares.x);
    if (planes.shares.y > 0.0) {
        surface = add(surface, on_plane(layer, planes.second, world, wx, wy, n, planes.shares.y));
    }
    return surface;
}

struct Pick {
    first: i32,
    second: i32,
    // The three heaviest weights, heaviest first.
    weights: vec3<f32>,
}

/// The two heaviest of the first `count` layers in `low` (layers 0..4) and `high`
/// (4..8).
fn heaviest_two(low: vec4<f32>, high: vec4<f32>, count: i32) -> Pick {
    var first = vec2<f32>(0.0, 0.0);
    var second = vec2<f32>(0.0, 0.0);
    var third = 0.0;
    for (var layer = 0; layer < MAX_LAYERS; layer++) {
        let w = select(high[layer & 3], low[layer & 3], layer < 4) * f32(layer < count);
        let candidate = vec2<f32>(f32(layer), w);
        if (w > first.y) {
            third = second.y;
            second = first;
            first = candidate;
        } else if (w > second.y) {
            third = second.y;
            second = candidate;
        } else if (w > third) {
            third = w;
        }
    }
    return Pick(i32(first.x), i32(second.x), vec3<f32>(first.y, second.y, third));
}

// The ground's own look (photos, sunlight, glow), which stays the same from frame to
// frame while the camera and the lands do: drawn into the ground's cache (see Cache
// above); the overlays come over it in `fs_cover`.
@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let painted = textureSample(paint, paint_sampler, input.uv).rgb * input.tint;
    let map_size = max(frame.map.xy, vec2<f32>(1.0));
    let map_uv = input.world.xz / map_size;
    let low = textureSample(weights, map_sampler, map_uv, 0);
    let high = textureSample(weights, map_sampler, map_uv, 1);
    let shadow = textureSample(shade, map_sampler, input.uv).r;
    // The surface's own normal and the planes the photos lie on (see Relief above).
    let n_surface = normalize(input.normal + vec3<f32>(0.0, 1e-4, 0.0));
    let planes = pick_planes(n_surface);
    let wx = dpdx(input.world);
    let wy = dpdy(input.world);

    let count = min(i32(detail.params.x), MAX_LAYERS);
    let coverage = clamp(dot(low, vec4<f32>(1.0)) + dot(high, vec4<f32>(1.0)), 0.0, 1.0);
    let pick = heaviest_two(low, high, count);
    let fade_a = max(smoothstep(0.0, THIRD_FADE, pick.weights.x - pick.weights.z), 1e-4);
    let fade_b = smoothstep(0.0, THIRD_FADE, pick.weights.y - pick.weights.z);
    let a = sample_planes(pick.first, planes, input.world, wx, wy, n_surface);
    var b = a;
    if (fade_b > 0.0) {
        b = sample_planes(pick.second, planes, input.world, wx, wy, n_surface);
    }
    // Weight plus height decides, softly: b's share is fade_b·e^score_b over the sum of
    // both such terms (a layer that is not here takes no part).
    let score_a = (pick.weights.x + HEIGHT_SHARE * a.height) / BLEND_SOFTNESS;
    let score_b = (pick.weights.y + HEIGHT_SHARE * b.height) / BLEND_SOFTNESS;
    let share_b = fade_b / (fade_b + fade_a * exp(score_a - score_b));
    let color = mix(a.color, b.color, share_b);
    let normal = mix(a.normal, b.normal, share_b);
    let glow_a = detail.glows[pick.first];
    let glow_b = detail.glows[pick.second];
    let lava_a = glow_a.rgb * (1.0 - smoothstep(0.0, glow_a.a, a.height));
    let lava_b = glow_b.rgb * (1.0 - smoothstep(0.0, glow_b.a, b.height));
    let glow = mix(lava_a, lava_b, share_b);

    var shaded = painted;
    if (coverage > 0.0) {
        // The surface's normal tilted by the photos' bumps, already in world terms.
        let world_normal = normalize(normal + n_surface * 1e-4);
        let n = normalize((frame.light_from_world * vec4<f32>(world_normal, 0.0)).xyz);
        let ambient = frame.light.w;
        let lit = ambient + (1.0 - ambient) * max(dot(n, frame.light.xyz), 0.0);
        // Slow, broad changes of brightness, so a wide meadow does not look printed.
        let spot = input.world.xz;
        let broad = value_noise(spot / 7.0, 7u) * 0.65 + value_noise(spot / 2.3, 13u) * 0.35;
        let variation = mix(0.82, 1.15, broad);
        let ground = color * lit * variation * shadow * detail.params.y + glow;
        shaded = mix(painted, ground, coverage);
    }
    return vec4<f32>(shaded, 1.0);
}

/// What changes from frame to frame over the ground's look `ground` at `world`: the
/// hovered tile's frame, the ring under the selected figure, the faded rim of the map
/// and the fog of war. Calls derivatives: uniform control flow only.
fn overlay(ground: vec3<f32>, world: vec3<f32>) -> vec3<f32> {
    var shaded = ground;
    // The frame: lines along the square's inside edges, a pixel of smoothing; this
    // pixel's point on the square's plane along the line of sight (the plain point).
    let plain = world.xz - frame.sight.xy * world.y;
    let pixel = max(length(dpdx(plain)), length(dpdy(plain)));
    let local = plain + frame.sight.xy * frame.sight.z - frame.square.xy;
    let side = frame.square.z;
    let within = all(local >= vec2<f32>(0.0)) && all(local <= vec2<f32>(side));
    let edge = min(min(local.x, local.y), min(side - local.x, side - local.y));
    let line = (1.0 - smoothstep(frame.square.w, frame.square.w + pixel, edge))
        * f32(within) * frame.square_color.a;
    shaded = mix(shaded, frame.square_color.rgb, line);

    // The ring under the selected figure, painted straight down onto the ground (it
    // follows the slopes; what stands on it hides it).
    let ground_pixel = max(length(dpdx(world.xz)), length(dpdy(world.xz)));
    if (frame.ring_color.a > 0.0) {
        let paint = ring_paint(world.xz - frame.ring.xy, frame.ring.z, frame.ring.w, ground_pixel);
        shaded = mix(shaded, RING_BAND_COLOR, paint.band * RING_BAND_COVER);
        shaded = mix(shaded, frame.ring_color.rgb, paint.gold);
    }

    var fade = 1.0;
    if (frame.map.x > 0.0 && frame.map.z > 0.0) {
        let inside = min(
            min(world.x, world.z),
            min(frame.map.x - world.x, frame.map.y - world.z),
        );
        fade = smoothstep(0.0, frame.map.z, inside);
    }
    return shaded * fade * sight_light(world.xz);
}

// A page of the ground's cache, as the last `fs_main` pass left it: its color, resolved
// from all the samples, so at its rim premultiplied by how much of each pixel the ground
// covered. Group 1 bindings 7 to 9, clear of the ground pipeline's own group 1.
@group(1) @binding(7) var cached_color: texture_2d<f32>;

struct Page {
    // The camera's pan since the page was drawn (`fs_shift` only): x, y the whole pixels
    // the picture moved right and down.
    shift: vec4<f32>,
    // x, y: the 3D layer's size (pixels); a draft page is a third as big.
    layer: vec4<f32>,
}

@group(1) @binding(8) var<uniform> page: Page;
@group(1) @binding(9) var cached_sampler: sampler;

// The ground's mesh with its look from the cache and this frame's overlays. The mesh
// gives the depth, exact at every sample, so the scenery and the figures stand in the
// ground as if it were drawn in full, and the world point under the pixel for the
// overlays. A pixel takes the cache's color at its middle (a draft's blended), turned
// back to straight color at the cache's rim: the mesh's own samples cover the pixel.
@fragment
fn fs_cover(input: VertexOutput) -> @location(0) vec4<f32> {
    let across = input.clip.xy / page.layer.xy;
    let cached = textureSampleLevel(cached_color, cached_sampler, across, 0.0);
    let ground = cached.rgb / max(cached.a, 1e-3);
    return vec4<f32>(overlay(ground, input.world), 1.0);
}

// A triangle over the whole target.
@vertex
fn vs_cover(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(corner * 2.0 - 1.0, 0.0, 1.0);
}

// A full page moved by its `shift` into the other: each pixel shows what the page showed
// `shift` pixels back. Those it does not reach stay clear, for `fs_main` to draw (see
// Cache above); the ground drawn there needs no depth from the moved picture, as it
// stays within its bands.
@fragment
fn fs_shift(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let size = vec2<i32>(textureDimensions(cached_color));
    let earlier = vec2<i32>(position.xy) - vec2<i32>(round(page.shift.xy));
    if (any(earlier < vec2<i32>(0)) || any(earlier >= size)) {
        return vec4<f32>(0.0);
    }
    return textureLoad(cached_color, earlier, 0);
}
