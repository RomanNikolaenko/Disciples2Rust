// The map's ground: surfaces (grass, snow, crust, mud…) tiled in world space, with real
// depth, lit by the sun.
//
// Same vertices, instances and frame as the scenery (shaders/props.wgsl). Group 2 holds
// up to eight surface layers in texture arrays: color (sRGB albedo, occlusion baked in;
// alpha: how much of the color shines by itself, unlit: lava) and normal (OpenGL
// convention, green up the image; alpha: the height, 0 the layer's lowest place and 1 its
// highest), each layer with its own repeat size and depth. Two weight maps over the map
// (an array, four layers per RGBA texel) say how much of each layer lies where; where
// they sum to zero (water) the ground's painted texture (group 1) shows, as before. A
// shade map over the same area as the painted texture darkens the ground under props
// (baked contact shadows).
//
// Depth: the ground's mesh is flat, but each pixel follows its line of sight down through
// the layer's heights to where it first meets them (`march`), so stones stand out, cracks
// sink in and what is behind a blade of grass is hidden by it, from any side the camera
// turns to; from there it looks towards the sun (`sunlit`), so what sticks out casts
// shadows. The steps are as many as the pixels the depth spans on screen: from afar
// it costs little.
//
// Tiling: each layer is sampled on a triangle grid (hex tiling, after Heitz & Neyret
// 2018): the three corners of the triangle around a point each show the texture shifted
// and turned at random (turned less where the layer has a direction of its own, as snow
// carved by the wind), so no repeat ever lines up. Near one corner that corner alone
// shows; between corners the one standing higher wins, so plates and stones meet
// instead of fading through each other. Each normal is turned back with its sample.
// Where layers meet, the higher surface wins too (weight plus height).
//
// Close by: a surface's texture runs out of detail, so from there on two fine textures
// (blades of grass, and grain; the two layers of `normals` after the surfaces') lighten
// and darken it and tilt its normal, blades where the normal map's blue says grass grows
// (on snow, which it tells too, they are left out).
// Grass has no depth of its own, only the mounds it grows on: walls as thin as a blade,
// raised out of a height map, look like wax.
//
// Cost: each pixel draws its two heaviest layers only, the second only where it lies at
// all (most of a land is one layer), each on one plane or, on steep slopes, two (see
// Relief below; there without depth). Each of the two layers fades out as its weight
// nears the third heaviest, the same way for both, so no seam shows where any two trade
// places (except where all three weigh alike).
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
// (the breathing lava, the wind's snow and the mist, see `alive`; the hovered tile's frame,
// the reach, the ring, the faded rim, the fog of war, see `overlay`).
// A pan of the (orthographic) camera moves the whole picture by whole pixels (the
// camera snaps to them), so `fs_shift` moves the cache's picture into its other page
// and `fs_main` draws only the bands at the edge that it does not reach. While anything
// else changes (a zoom, a turn, spreading lands) the last sharp picture stays, laid on
// the ground where it was drawn: under an orthographic camera a point of the ground looks
// alike at any zoom. Meanwhile the next is drawn a band of rows a frame, and takes its
// place once whole. It is drawn for the camera the frame is heading for, not for the one
// it is at. Where the sharp picture does not reach yet, as the camera zooms out or turns,
// one of the ground around the view shows, drawn at rest: twice as much of it each way in as
// many pixels, so as sharp as the screen when the camera has zoomed out that far.
//
// Spaces: each plane has its (u, v) along two world axes and its up along the third:
// the ground plane (x, z; up y), the x plane (z, y; up x), the z plane (x, y; up z). A
// normal map's (x, y) point along +u and up the image (-v); in (u, v, up) terms that is
// (x, -y, z). A point at height y lies on the line of sight through the plain point
// world.xz - sight.xy * y.

const MAX_LAYERS: i32 = 8;
// Triangle grid corners per texture repeat, and how sharply their samples blend.
const GRID_SCALE: f32 = 1.0;
const GRID_SHARPNESS: f32 = 2.0;
// Where two corners meet the higher wins: how much the height (0..1) counts against
// closeness (0..1), and over how much of both they blend. Height counts for less than half,
// so a corner is well out of it before the triangle gives way to the next.
const CORNER_HEIGHT: f32 = 0.38;
const CORNER_BLEND: f32 = 0.05;
// Their heights blend over more than their colors: a sheer step between two corners would
// show the picture stretched down it.
const CORNER_SLOPE: f32 = 0.18;
// The height (0..1) of a layer's surface that lies at the mesh's own height.
const REST: f32 = 0.5;
// Most steps along the line of sight and towards the sun, the pixels a step spans (where
// between two of them the surface is met is told by their heights, so finer ones cost much
// and show nothing more), how dark a shadow is, and how sharp its edge.
const MARCH_STEPS: f32 = 20.0;
const SHADOW_STEPS: f32 = 7.0;
const STEP_PIXELS: f32 = 3.0;
const SHADOW_DEPTH: f32 = 0.8;
const SHADOW_SHARPNESS: f32 = 7.0;
// The fine textures fade in between these many pixels a tile; how much they tilt the
// normals, and the tiles one repeat of the grain covers.
const FINE_FROM: f32 = 90.0;
const FINE_FULL: f32 = 260.0;
const FINE_SLOPE: f32 = 0.8;
const GRAIN_SPAN: f32 = 1.4;
// Where layers meet: how much height counts against weight, and how soft the edge is.
const HEIGHT_SHARE: f32 = 0.6;
const BLEND_SOFTNESS: f32 = 0.05;
// How far (in weight) the seam between two lands frays, in tufts about FRAY_SPAN tiles
// across and finer ones in them.
const FRAY: f32 = 0.9;
const FRAY_SPAN: f32 = 0.30;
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
    // (see Spaces above); z: the height of the square's plane; w: 1 to show the reach.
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
    // x: layer count; y: brightness; z: relief (scales the normals' slopes); w: 1 with
    // fine textures.
    params: vec4<f32>,
    // Layer i: x the world units one repeat covers; y its depth (world units from its
    // lowest place to its highest); z how far its tiling may turn it (0..1: any way);
    // w how strongly it shines where its color's alpha says so.
    layers: array<vec4<f32>, 8>,
    // How much snow the wind blows over layer i, and how much mist lies on it:
    // [i / 4][i % 4].
    drifts: array<vec4<f32>, 2>,
    mists: array<vec4<f32>, 2>,
    // Layer i: x the world units one repeat of the fine blades covers on its grass (0:
    // none), y how strongly the fine grain shows on the rest of it.
    fines: array<vec4<f32>, 8>,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var sight: texture_2d<f32>;
@group(0) @binding(2) var sight_sampler: sampler;

// What the player has not seen keeps this much of its light (see `sight` below).
const UNSEEN_LIGHT: f32 = 0.1;

// How much of its light a point keeps under the fog of war: the sight map's first byte
// of each tile, sampled between tile middles; the edge eases in over about a tile. Sampled at
// level 0, as the map has no mips, so it may run in non-uniform control flow too.
fn sight_light(at: vec2<f32>) -> f32 {
    if (frame.map.w < 0.5 || frame.map.x <= 0.0 || frame.map.y <= 0.0) {
        return 1.0;
    }
    let seen = textureSampleLevel(sight, sight_sampler, at / frame.map.xy, 0.0).r;
    return mix(UNSEEN_LIGHT, 1.0, smoothstep(0.0, 1.0, seen));
}

// What is within the selected figure's reach this turn: the sight map's second byte of
// each tile. A faint light over it, stronger towards its edge (over `REACH_FEATHER` tiles), a
// line `REACH_LINE` tiles wide along the edge and a dark one outside it. The colors are
// linear and unlit.
const REACH_COLOR: vec3<f32> = vec3<f32>(1.0, 0.72, 0.30);
const REACH_SHADE: vec3<f32> = vec3<f32>(0.03, 0.02, 0.01);
const REACH_FILL: f32 = 0.03;
const REACH_GLOW: f32 = 0.14;
const REACH_FEATHER: f32 = 0.6;
const REACH_LINE: f32 = 0.05;
const REACH_EDGE: f32 = 0.7;

fn within_reach(tile: vec2<i32>) -> bool {
    let size = vec2<i32>(textureDimensions(sight));
    if (any(tile < vec2<i32>(0)) || any(tile >= size)) {
        return false;
    }
    return textureLoad(sight, tile, 0).g > 0.5;
}

// How far (tiles, up to 1) `at` lies from the edge of what is within reach: x inside it,
// y outside it; the other is 0.
fn reach_depth(at: vec2<f32>) -> vec2<f32> {
    let tile = vec2<i32>(floor(at));
    let inside = within_reach(tile);
    let local = at - floor(at);
    var nearest = 1.0;
    for (var dy = -1; dy <= 1; dy++) {
        for (var dx = -1; dx <= 1; dx++) {
            if (within_reach(tile + vec2<i32>(dx, dy)) != inside) {
                // To that tile's square, from this one's unit square.
                let step = vec2<f32>(f32(dx), f32(dy));
                let gap = max(max(step - local, local - step - 1.0), vec2<f32>(0.0));
                nearest = min(nearest, length(gap));
            }
        }
    }
    return select(vec2<f32>(0.0, nearest), vec2<f32>(nearest, 0.0), inside);
}

// The ground's look `shaded` at `at` (world x, z) with the reach over it; `pixel` is a
// pixel's size there.
fn reach_paint(shaded: vec3<f32>, at: vec2<f32>, pixel: f32) -> vec3<f32> {
    let depth = reach_depth(at);
    if (depth.x > 0.0) {
        let glow = REACH_FILL + REACH_GLOW * (1.0 - smoothstep(0.0, REACH_FEATHER, depth.x));
        let line = 1.0 - smoothstep(REACH_LINE, REACH_LINE + pixel, depth.x);
        return mix(shaded, REACH_COLOR, max(glow, line * REACH_EDGE));
    }
    let shade = 1.0 - smoothstep(REACH_LINE, REACH_LINE + pixel, depth.y);
    // Only next to the edge: farther off no tile within reach was found.
    return mix(shaded, REACH_SHADE, shade * f32(depth.y < 1.0) * REACH_EDGE);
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
    // World terms (from `on_plane`); not normalized.
    normal: vec3<f32>,
    height: f32,
    // How much of the color shines by itself (0..1), times the layer's strength in y.
    shine: vec2<f32>,
    // How much sun reaches it past what stands around it.
    sun: f32,
}

/// A layer's tiling about a point: for each corner of the triangle around it how its
/// texture is turned (x, y: cosine, sine) and shifted (z, w), and its share of the blend.
struct Tiling {
    a: vec4<f32>,
    b: vec4<f32>,
    c: vec4<f32>,
    shares: vec3<f32>,
}

/// How the texture is turned and shifted at a grid corner, at random, by up to `turn` of
/// a full turn.
fn corner_placement(layer: i32, corner: vec2<i32>, turn: f32) -> vec4<f32> {
    // One hash: 10 bits of turn, 11 bits each of shift.
    let bits = hash_bits(corner, u32(layer) * 2u + 1u);
    let angle = (f32(bits & 0x3ffu) / 1024.0 - 0.5) * TAU * turn;
    let shift = vec2<f32>(f32((bits >> 10u) & 0x7ffu), f32(bits >> 21u)) / 2048.0;
    return vec4<f32>(cos(angle), sin(angle), shift);
}

/// The tiling of `layer` around `uv` (in repeats).
fn tiling(layer: i32, uv: vec2<f32>) -> Tiling {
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
    var shares = pow(closeness, vec3<f32>(GRID_SHARPNESS));
    shares = shares / (shares.x + shares.y + shares.z);
    // Those too far to win however high they stand are not read at all.
    let nearest = max(shares.x, max(shares.y, shares.z));
    shares = select(
        vec3<f32>(0.0),
        shares,
        shares > vec3<f32>(nearest - CORNER_HEIGHT - CORNER_SLOPE),
    );
    let turn = detail.layers[layer].z;
    return Tiling(
        corner_placement(layer, c0, turn),
        corner_placement(layer, c1, turn),
        corner_placement(layer, c2, turn),
        shares,
    );
}

/// `uv` as a corner places it.
fn placed(corner: vec4<f32>, uv: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(corner.x * uv.x - corner.y * uv.y, corner.y * uv.x + corner.x * uv.y)
        + corner.zw;
}

/// The corners' shares with their heights there: the higher wins, blending over `blend`.
fn weighed(shares: vec3<f32>, heights: vec3<f32>, blend: f32) -> vec3<f32> {
    let score = shares + heights * CORNER_HEIGHT;
    let there = vec3<f32>(shares > vec3<f32>(0.0));
    let reach = score * there;
    let best = max(reach.x, max(reach.y, reach.z));
    let w = max(score - best + blend, vec3<f32>(0.0)) * there;
    return w / max(w.x + w.y + w.z, 1e-6);
}

/// The layer's height at `uv`, from its mip `lod`.
fn height_at(layer: i32, tiles: Tiling, uv: vec2<f32>, lod: f32) -> f32 {
    var h = vec3<f32>(0.0);
    if (tiles.shares.x > 0.0) {
        h.x = textureSampleLevel(normals, surface_sampler, placed(tiles.a, uv), layer, lod).a;
    }
    if (tiles.shares.y > 0.0) {
        h.y = textureSampleLevel(normals, surface_sampler, placed(tiles.b, uv), layer, lod).a;
    }
    if (tiles.shares.z > 0.0) {
        h.z = textureSampleLevel(normals, surface_sampler, placed(tiles.c, uv), layer, lod).a;
    }
    return dot(h, weighed(tiles.shares, h, CORNER_SLOPE));
}

/// Where the line of sight through `uv` (at the mesh's own height) first meets the
/// layer: xy the step there in uv, z the height it meets (0..1). `slant` is the step in
/// uv towards the eye over the layer's whole depth, `steps` how many to take.
fn march(
    layer: i32,
    tiles: Tiling,
    uv: vec2<f32>,
    lod: f32,
    slant: vec2<f32>,
    steps: f32,
) -> vec3<f32> {
    var level = 1.0;
    var above = 1.0 - height_at(layer, tiles, uv + slant * (1.0 - REST), lod);
    var met = 1.0;
    let count = i32(steps);
    for (var step = 1; step <= count; step++) {
        if (above <= 0.0) {
            break;
        }
        let next = 1.0 - f32(step) / steps;
        let gap = next - height_at(layer, tiles, uv + slant * (next - REST), lod);
        if (gap <= 0.0) {
            // Between the two steps, where a straight line between their heights is met.
            met = mix(level, next, above / max(above - gap, 1e-5));
            above = gap;
        } else {
            level = next;
            above = gap;
            met = next;
        }
    }
    return vec3<f32>(slant * (met - REST), met);
}

/// How much sun (0..1) reaches height `from` of the layer at `uv`: `slant` is the step in
/// uv towards the sun over the layer's whole depth.
fn sunlit(
    layer: i32,
    tiles: Tiling,
    uv: vec2<f32>,
    from_height: f32,
    lod: f32,
    slant: vec2<f32>,
    steps: f32,
) -> f32 {
    var hidden = 0.0;
    let count = i32(steps);
    for (var step = 1; step <= count; step++) {
        let up = (1.0 - from_height) * (f32(step) - 0.5) / steps;
        let over = height_at(layer, tiles, uv + slant * up, lod) - (from_height + up);
        // Near what casts it a shadow is sharp, farther off it softens.
        hidden = max(hidden, over * SHADOW_SHARPNESS / (0.35 + 2.0 * up));
    }
    return 1.0 - SHADOW_DEPTH * clamp(hidden, 0.0, 1.0);
}

/// One corner at `uv`: its color (alpha: shine) and its normal's u and v, how much of it
/// is grass or snow and its height.
struct Tap {
    color: vec4<f32>,
    normal: vec4<f32>,
}

fn tap(layer: i32, corner: vec4<f32>, uv: vec2<f32>, gx: vec2<f32>, gy: vec2<f32>) -> Tap {
    let at = placed(corner, uv);
    let still = vec4<f32>(corner.xy, 0.0, 0.0);
    let ddx = placed(still, gx);
    let ddy = placed(still, gy);
    let color = textureSampleGrad(colors, surface_sampler, at, layer, ddx, ddy);
    let texel = textureSampleGrad(normals, surface_sampler, at, layer, ddx, ddy);
    // The map's (x, up the image) in the turned (u, v) frame, turned back.
    let slope = placed(
        vec4<f32>(corner.x, -corner.y, 0.0, 0.0),
        vec2<f32>(texel.x * 2.0 - 1.0, 1.0 - texel.y * 2.0),
    );
    return Tap(color, vec4<f32>(slope, texel.b, texel.a));
}

/// One layer at point `at` of a plane; `dx`, `dy`: the point's change to the next pixel
/// across and down (for mip selection inside non-uniform branches). With `deep`, on the
/// ground plane, it is followed into its depth. Its normal is in the plane's (u, v, up).
fn sample_layer(
    layer: i32,
    at: vec2<f32>,
    dx: vec2<f32>,
    dy: vec2<f32>,
    deep: bool,
) -> Surface {
    let size = max(detail.layers[layer].x, 1e-3);
    let depth = detail.layers[layer].y;
    var uv = at / size;
    let gx = dx / size;
    let gy = dy / size;
    let tiles = tiling(layer, uv);
    var sun = 1.0;
    let pixel = max(min(length(dx), length(dy)), 1e-6);
    let light = transpose(mat3x3<f32>(
        frame.light_from_world[0].xyz,
        frame.light_from_world[1].xyz,
        frame.light_from_world[2].xyz,
    )) * frame.light.xyz;
    let sunward = light.xz / max(light.y, 0.2);
    if (deep && depth > 0.0) {
        let texels = f32(textureDimensions(normals).x);
        let lod = max(log2(pixel / size * texels), 0.0);
        let eye = frame.sight.xy * depth;
        let to_sun = sunward * depth;
        let across = length(eye) / pixel;
        // Under a pixel of depth there is nothing to see.
        if (across > 1.0) {
            let steps = clamp(ceil(across / STEP_PIXELS), 2.0, MARCH_STEPS);
            let hit = march(layer, tiles, uv, lod, eye / size, steps);
            uv += hit.xy;
            let toward = clamp(ceil(length(to_sun) / pixel / STEP_PIXELS), 2.0, SHADOW_STEPS);
            sun = sunlit(layer, tiles, uv, hit.z, lod, to_sun / size, toward);
        }
    }
    var a = Tap(vec4<f32>(0.0), vec4<f32>(0.0));
    var b = a;
    var c = a;
    if (tiles.shares.x > 0.0) {
        a = tap(layer, tiles.a, uv, gx, gy);
    }
    if (tiles.shares.y > 0.0) {
        b = tap(layer, tiles.b, uv, gx, gy);
    }
    if (tiles.shares.z > 0.0) {
        c = tap(layer, tiles.c, uv, gx, gy);
    }
    let heights = vec3<f32>(a.normal.w, b.normal.w, c.normal.w);
    let w = weighed(tiles.shares, heights, CORNER_BLEND);
    var color = a.color * w.x + b.color * w.y + c.color * w.z;
    let normal = a.normal * w.x + b.normal * w.y + c.normal * w.z;
    var slope = normal.xy;
    let strength = detail.layers[layer].w;
    let shine = color.a * f32(strength > 0.0);
    let close = smoothstep(FINE_FROM, FINE_FULL, 1.0 / pixel) * detail.params.w;
    if (close > 0.0) {
        let spot = uv * size;
        let first = i32(detail.params.x);
        let fine = detail.fines[layer];
        var blades = vec3<f32>(0.5);
        if (fine.x > 0.0) {
            let gx = dx / fine.x;
            let gy = dy / fine.x;
            blades = textureSampleGrad(normals, surface_sampler, spot / fine.x, first, gx, gy).rgb;
        }
        let grain = textureSampleGrad(
            normals,
            surface_sampler,
            spot / GRAIN_SPAN,
            first + 1,
            dx / GRAIN_SPAN,
            dy / GRAIN_SPAN,
        ).rgb;
        let much = close * (1.0 - shine);
        let seen = mix(vec3<f32>(0.5), grain, fine.y * (1.0 - normal.z)) + (blades - 0.5) * normal.z;
        color = vec4<f32>(color.rgb * mix(1.0, seen.r * 2.0, much), color.a);
        slope += (seen.gb - 0.5) * vec2<f32>(2.0, -2.0) * FINE_SLOPE * much;
    }
    let up = sqrt(max(1.0 - dot(slope, slope), 0.04));
    return Surface(
        color.rgb,
        vec3<f32>(slope * detail.params.z, up),
        normal.w,
        vec2<f32>(shine, shine * strength),
        sun,
    );
}

fn scaled(a: Surface, by: f32) -> Surface {
    return Surface(a.color * by, a.normal * by, a.height * by, a.shine * by, a.sun * by);
}

fn add(a: Surface, b: Surface) -> Surface {
    return Surface(
        a.color + b.color,
        a.normal + b.normal,
        a.height + b.height,
        a.shine + b.shine,
        a.sun + b.sun,
    );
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
    // Steep slopes show two planes at once: there depth would tear them apart.
    let deep = plane == 1 && share > 0.999;
    let dx = plane_swizzle(wx, plane).xy;
    let dy = plane_swizzle(wy, plane).xy;
    var s = sample_layer(layer, at, dx, dy, deep);
    let bumps = normalize(s.normal + vec3<f32>(0.0, 0.0, 1e-4));
    let up = plane_swizzle(n, plane);
    let tilted = normalize(vec3<f32>(bumps.xy + up.xy, abs(bumps.z) * up.z));
    s.normal = plane_swizzle(tilted, plane);
    return scaled(s, share);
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

// The cache keeps in its alpha how much a pixel shines by itself: 1 not at all, this
// much less all of it.
const SHINE_ALPHA: f32 = 0.5;

// The ground's own look (surfaces, sunlight, glow), which stays the same from frame to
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
    // The seam frays: tufts of one reach into the other, the same whichever is heavier.
    let tufts = value_noise(input.world.xz / FRAY_SPAN, 17u) * 0.6
        + value_noise(input.world.xz / (FRAY_SPAN * 0.37), 19u) * 0.4 - 0.5;
    let fray = select(-FRAY, FRAY, pick.first < pick.second) * tufts
        * smoothstep(0.0, 0.25, pick.weights.y);
    let score_a = (pick.weights.x + HEIGHT_SHARE * a.height + fray) / BLEND_SOFTNESS;
    let score_b = (pick.weights.y + HEIGHT_SHARE * b.height) / BLEND_SOFTNESS;
    let share_b = fade_b / (fade_b + fade_a * exp(score_a - score_b));
    let ground = add(scaled(a, 1.0 - share_b), scaled(b, share_b));

    var shaded = painted;
    if (coverage > 0.0) {
        // The surface's normal tilted by the photos' bumps, already in world terms.
        let world_normal = normalize(ground.normal + n_surface * 1e-4);
        let n = normalize((frame.light_from_world * vec4<f32>(world_normal, 0.0)).xyz);
        // The open sky lights what faces up more than the sides.
        let ambient = frame.light.w * (0.7 + 0.3 * clamp(world_normal.y, 0.0, 1.0));
        let lit = ambient + (1.0 - frame.light.w) * max(dot(n, frame.light.xyz), 0.0) * ground.sun;
        // Slow, broad changes of brightness, so a wide meadow does not look printed.
        let spot = input.world.xz;
        let broad = value_noise(spot / 7.0, 7u) * 0.65 + value_noise(spot / 2.3, 13u) * 0.35;
        let variation = mix(0.82, 1.15, broad);
        let light = lit * variation * shadow * detail.params.y;
        // What shines by itself needs no light: `shine` is how much of it does.
        let seen = ground.color * (light * (1.0 - ground.shine.x) + ground.shine.y);
        shaded = mix(painted, seen, coverage);
    }
    // Alpha tells `fs_cover` what shines (see SHINE_ALPHA).
    return vec4<f32>(shaded, 1.0 - SHINE_ALPHA * ground.shine.x * coverage);
}

// The ground's own life: how wide (tiles) the spots of lava are that brighten and dim
// each in their own time, and how many seconds a change takes; the wind's gusts over the
// snow (tiles across, and tiles a second) and the wisps in them (tiles along and across);
// the banks of mist (tiles across), their drift (tiles a second) and the seconds in which
// they form and dissolve.
const LAVA_SPOT: f32 = 0.9;
const LAVA_TIME: f32 = 2.6;
const GUST_SPAN: f32 = 7.0;
const GUST_SPEED: f32 = 2.2;
const WISP: vec2<f32> = vec2<f32>(2.2, 0.34);
const SNOW_POWDER: vec3<f32> = vec3<f32>(0.74, 0.77, 0.82);
const POWDER_COVER: f32 = 0.6;
const POWDER_SHADE: f32 = 0.22;
const MIST_SPAN: f32 = 3.4;
const MIST_SPEED: f32 = 0.16;
const MIST_TIME: f32 = 7.0;
const MIST_COLOR: vec3<f32> = vec3<f32>(0.105, 0.115, 0.095);

/// Smooth noise (0..1) over a plane that changes in time, one feature a unit of each.
fn moving_noise(p: vec2<f32>, t: f32, seed: u32) -> f32 {
    let slice = floor(t);
    let f = fract(t);
    let from_noise = value_noise(p, seed + u32(slice) * 7919u);
    let to_noise = value_noise(p, seed + u32(slice + 1.0) * 7919u);
    return mix(from_noise, to_noise, f * f * (3.0 - 2.0 * f));
}

/// The ground's look `ground` at `at` (world x, z), `shine` of it shining by itself, with
/// what moves on it: the lava's breath, snow on the wind and mist. Each is local and
/// comes and goes: never the whole land at once.
fn alive(ground: vec3<f32>, at: vec2<f32>, shine: f32) -> vec3<f32> {
    var seen = ground;
    let t = frame.wind.z;
    if (shine > 0.01) {
        let spot = moving_noise(at / LAVA_SPOT, t / LAVA_TIME, 71u);
        let ripple = moving_noise(at / (LAVA_SPOT * 0.22), t / (LAVA_TIME * 0.35), 73u);
        // What cools grows redder as well as darker.
        let heat = 0.45 + 0.85 * smoothstep(0.2, 0.8, spot) + 0.35 * (ripple - 0.5);
        seen *= mix(vec3<f32>(1.0), pow(vec3<f32>(heat), vec3<f32>(1.0, 1.35, 1.7)), shine);
    }
    let map_uv = at / max(frame.map.xy, vec2<f32>(1.0));
    let low = textureSampleLevel(weights, map_sampler, map_uv, 0, 0.0);
    let high = textureSampleLevel(weights, map_sampler, map_uv, 1, 0.0);
    let drift = dot(low, detail.drifts[0]) + dot(high, detail.drifts[1]);
    if (drift > 0.01) {
        // Along the wind and across it, the wisps snaking a little.
        let along = dot(at, frame.wind.xy);
        let across = dot(at, vec2<f32>(-frame.wind.y, frame.wind.x));
        let blown = along - t * GUST_SPEED;
        let gust = smoothstep(0.55, 0.85, value_noise(vec2<f32>(blown, across) / GUST_SPAN, 81u));
        let snake = (value_noise(vec2<f32>(blown * 0.6, across * 0.5), 83u) - 0.5) * 0.9;
        let wisp = value_noise(vec2<f32>(along - t * GUST_SPEED * 1.7, across + snake) / WISP, 85u);
        let fine = value_noise(vec2<f32>(along - t * GUST_SPEED * 2.1, across + snake) / (WISP * 0.45), 87u);
        // On the snow itself a gust shows by the soft shade that runs between its wisps.
        seen *= 1.0 - POWDER_SHADE * min(drift, 1.0) * gust * smoothstep(0.65, 0.25, wisp);
        let powder = gust * smoothstep(0.45, 0.95, wisp * 0.7 + fine * 0.3);
        seen = mix(seen, SNOW_POWDER, clamp(powder * drift, 0.0, 1.0) * POWDER_COVER);
    }
    let mist = dot(low, detail.mists[0]) + dot(high, detail.mists[1]);
    if (mist > 0.01) {
        let p = at - frame.wind.xy * (t * MIST_SPEED);
        let bank = moving_noise(p / MIST_SPAN, t / MIST_TIME, 91u) * 0.62
            + moving_noise(p / (MIST_SPAN * 0.42), t / (MIST_TIME * 0.7), 93u) * 0.26
            + moving_noise(p / (MIST_SPAN * 0.17), t / (MIST_TIME * 0.5), 95u) * 0.12;
        seen = mix(seen, MIST_COLOR, clamp(smoothstep(0.46, 0.78, bank) * mist, 0.0, 1.0));
    }
    return seen;
}

/// What the game shows over the ground's look `ground` at `world`: the
/// hovered tile's frame, what is within reach, the ring under the selected figure, the
/// faded rim of the map and the fog of war. Calls derivatives: uniform control flow only.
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
    if (frame.sight.w > 0.5) {
        shaded = reach_paint(shaded, world.xz, ground_pixel);
    }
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

// The ground's cache: the sharp page, as `fs_main` left it, its color resolved from all the
// samples (alpha: see SHINE_ALPHA), and the one around it. Group 1 bindings 7 to
// 10, clear of the ground pipeline's own group 1.
@group(1) @binding(7) var cached_color: texture_2d<f32>;

struct Page {
    // The cameras the sharp page and the one around it were drawn by.
    sharp_from_world: mat4x4<f32>,
    around_from_world: mat4x4<f32>,
    // x, y: the camera's pan since the sharp page was drawn (`fs_shift` only), the whole
    // pixels the picture moved right and down; z: 1 when there is a page around; w: the
    // sharp page's share where both show.
    shift: vec4<f32>,
    // x, y: the pages' and the 3D layer's size (pixels); z: 1 when the sharp page is this
    // frame's own, pixel for pixel.
    layer: vec4<f32>,
}

@group(1) @binding(8) var<uniform> page: Page;
@group(1) @binding(9) var cached_sampler: sampler;
@group(1) @binding(10) var around_color: texture_2d<f32>;

// The sharp page gives way to the one around it over this many of its pixels at its edges.
const PAGE_FEATHER: f32 = 16.0;

/// Where a page drawn by the camera `from_world` shows world point `world` (0..1 across
/// and down).
fn on_page(from_world: mat4x4<f32>, world: vec3<f32>) -> vec2<f32> {
    let clip = from_world * vec4<f32>(world, 1.0);
    return vec2<f32>(clip.x, -clip.y) * 0.5 + 0.5;
}

/// The ground's look at `world`, from the cache's pages.
fn from_pages(world: vec3<f32>) -> vec4<f32> {
    let at = on_page(page.sharp_from_world, world);
    let inside = min(at, 1.0 - at) * page.layer.xy;
    let share = page.shift.w * smoothstep(0.0, PAGE_FEATHER, min(inside.x, inside.y));
    let sharp = textureSampleLevel(cached_color, cached_sampler, at, 0.0);
    let around = on_page(page.around_from_world, world);
    if (share >= 1.0 || page.shift.z < 0.5 || any(around != saturate(around))) {
        return sharp;
    }
    return mix(textureSampleLevel(around_color, cached_sampler, around, 0.0), sharp, share);
}

// The ground's mesh with its look from the cache and this frame's overlays. The mesh
// gives the depth, exact at every sample, so the scenery and the figures stand in the
// ground as if it were drawn in full, and the world point under the pixel for the
// overlays. A pixel takes the cache's color at its middle.
@fragment
fn fs_cover(input: VertexOutput) -> @location(0) vec4<f32> {
    var cached: vec4<f32>;
    if (page.layer.z > 0.5) {
        cached = textureLoad(cached_color, vec2<i32>(input.clip.xy), 0);
    } else {
        cached = from_pages(input.world);
    }
    // At the mesh's rim, where the cache's alpha means both how much of the pixel the
    // ground covers and what shines, the map has faded to black.
    let shine = clamp((1.0 - cached.a) / SHINE_ALPHA, 0.0, 1.0);
    let ground = alive(cached.rgb, input.world.xz, shine);
    return vec4<f32>(overlay(ground, input.world), 1.0);
}

// A triangle over the whole target.
@vertex
fn vs_cover(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(corner * 2.0 - 1.0, 0.0, 1.0);
}

// The sharp page moved by its `shift` into the other: each pixel shows what the page showed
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
