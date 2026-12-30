// Static scenery, drawn instanced: trees, rocks, buildings and the ground of the map.
//
// Spaces (see src/engine/render/scene_renderer.rs): vertices arrive baked into their
// model's rest pose; each instance's matrix places them in the world (x and z across
// the map, one unit per tile, +Y up); `clip_from_world` projects them and
// `light_from_world` turns normals into the lighting frame, in which `light.xyz` points
// towards the light and +Z towards the viewer (the same frame the figures are lit in).
//
// Color: linear; textures are sRGB (the sampler decodes them) and multiply a vertex's
// color by its texture weight; texture alpha below a quarter discards the fragment
// (leaves). Every fragment is opaque, so the sRGB target ends up premultiplied. Near
// the map's edges everything fades to black.
//
// Wind: the air is a still pattern drifting downwind over the map (see `wind_strength`):
// gusts a few tiles across with lulls between them, and within a gust puffs about the
// size of a bush's branch. A copy with sway (bushes) answers the air where each part of
// it is (see `wind`), the rest stand still: the whole copy leans with the gust at its
// middle; each part of its crown is pushed by the air around it and springs back in its
// own time, like a branch; and small patches flutter quickly like leaves, catching the
// light as they turn, only where the air moves fast. So a gust reaches one side of a bush
// before the other, a puff stirs a few branches while the rest keep still, and in a lull
// nothing but a breath moves. Every motion is a smooth function of the vertex's rest
// position, so a welded mesh never tears (vertices split at texture seams move
// together); the parts' times differ by their phase only, never their speed, so
// neighbours never drift apart over a long game. Normals keep their rest direction,
// close enough for motions of a few percent of the copy's height.
//
// Grass (sway.w 1) moves otherwise (see `bend`): each blade turns about its own root, more
// the higher up, so it arcs over and keeps its length. How far is up to the wind over the
// field (see `field_wind`), waves that run downwind through a gust: a blade leans as the
// wave reaches it, its tip after its foot, springs back past upright and settles, each
// blade in its own time; between gusts it only breathes.
//
// Snow (snow.w above 0) lies on what faces up (see `snow_cover`), thicker in one place and
// gone in another, so it makes caps with uneven edges and never a white coat. It hides the
// surface's own color, and the surface is a little darker right under its edge. On a still
// copy, a stone, the cap follows its whole shape more than its facets, or it would end in
// straight lines along them. A plant keeps it on its upper part only: its foot stands in
// its own shelter.
//
// A still copy dug into the ground (see `VertexInput::sway`) does not end where its shape
// meets the ground's plane, a line as clean as a cut: the ground climbs its foot, higher in
// one place than in the next (what it covers is not drawn, so the ground shows there), and
// the stone right above it lies in shade and dirt. It climbs a hair's breadth only
// (DUG_MOST): more would be a gap, seen from beside, and the stone would hang over it.
//
// The wind blows now and then: gusts come only in windy spells (see `windy_spell`), the
// same ones that blow the snow about in shaders/ground.wgsl. A place has wind about a
// sixth of the time, some ten seconds of it and then a longer calm.

struct Frame {
    clip_from_world: mat4x4<f32>,
    light_from_world: mat4x4<f32>,
    // xyz: unit vector towards the light; w: ambient level (0..1).
    light: vec4<f32>,
    // rgb: linear color multiplier; w: rim light strength.
    surface: vec4<f32>,
    // x, y: the map's size along world x and z (0: no fade); z: fade width; w: 1 to
    // darken what the sight map has not seen (see shaders/ground.wgsl).
    map: vec4<f32>,
    // The line of sight (see shaders/ground.wgsl); unused here.
    sight: vec4<f32>,
    // x, y: the unit world (x, z) direction the wind blows towards; z: its time, seconds.
    wind: vec4<f32>,
    // The ground's round marks (see shaders/ground.wgsl); unused here.
    marks: array<vec4<f32>, 9>,
    // The snowstorm (see shaders/snowfall.wgsl): x, y its middle (world x, z), z its radius,
    // w its strength (0: none); storm_flight: y, its age, seconds.
    storm: vec4<f32>,
    storm_flight: vec4<f32>,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var sight: texture_2d<f32>;
@group(0) @binding(2) var sight_sampler: sampler;

// What the player has not seen is black. What they have is clear to its tiles' edges, or
// nearly (a tile's edge lies where `sight` is a half), and the dark closes in past them.
const SEEN_CLEAR: f32 = 0.45;
// What a snowstorm leaves of the light (see shaders/ground.wgsl).
const STORM_SHADE: vec3<f32> = vec3<f32>(0.60, 0.655, 0.72);

// How much of its light a point keeps under the fog of war: the sight map's first byte
// of each tile, sampled between tile middles; the edge eases in over about half a tile. Sampled at
// level 0, as the map has no mips, so it may run in non-uniform control flow too.
fn sight_light(at: vec2<f32>) -> f32 {
    if (frame.map.w < 0.5 || frame.map.x <= 0.0 || frame.map.y <= 0.0) {
        return 1.0;
    }
    let seen = textureSampleLevel(sight, sight_sampler, at / frame.map.xy, 0.0).r;
    return smoothstep(0.0, SEEN_CLEAR, seen);
}
@group(1) @binding(0) var base_color: texture_2d<f32>;
@group(1) @binding(1) var base_sampler: sampler;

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
    // rgb: color multiplier; a: 1 shows the colors unlit (painted ground).
    @location(9) tint: vec4<f32>,
    // x: how far the wind moves the copy's top (world units, 0: still); y: its phase
    // (radians); z: 1 / its top's height (model units, the model standing on its origin);
    // w: 1 when it bends blade by blade. A still copy dug into the ground: y, how deep, and
    // z, 1 / how much of it is above (both model units; 0: not dug in).
    @location(10) sway: vec4<f32>,
    // The vertex's strand (a blade, a stem): xyz, its root (model space); w, its length.
    // Only copies that bend blade by blade have one.
    @location(11) strand: vec4<f32>,
    // The snow lying on the copy: rgb, its color; w, how much of it (0..1, 0: none).
    @location(12) snow: vec4<f32>,
}

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) color: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) texture_weight: f32,
    @location(4) world: vec3<f32>,
    @location(5) unlit: f32,
    // -1..1: how a leaf patch has turned in the wind (0: still), brightening or dimming it.
    @location(6) rustle: f32,
    // Where the vertex is with no wind (world space): the snow rides along with the plant.
    @location(7) rest: vec3<f32>,
    // See `VertexInput::snow`.
    @location(8) @interpolate(flat) snow: vec4<f32>,
    // On a still copy: which way the whole of it faces here (world space), told by where
    // the vertex is from its foot, and SNOW_ROUND. On a plant: y, how high up it is (0..1);
    // w, 0.
    @location(9) round: vec4<f32>,
    // On a copy dug into the ground: xyz, where on it, in heights of what shows of it; y is
    // 0 at the ground's plane and 1 at its top; w, what shows of it in tiles. On others w
    // is 0.
    @location(10) dug: vec4<f32>,
}

// The air (see `wind_strength`): how fast it drifts downwind (tiles per second, some 3.6
// m/s at the map's 6 m per tile), how large its gusts and puffs are (tiles), and its
// strength in a lull (0..1).
const AIR_SPEED: f32 = 0.6;
const GUST_SIZE: f32 = 3.0;
const PUFF_SIZE: f32 = 0.3;
const CALM: f32 = 0.06;
// The motions (see `wind`): their speeds (radians per second; different and not
// multiples of each other, so the sum never settles into a beat), the sizes of the
// crown's parts and of the leaf patches (per the copy's height), and how far each moves
// at full strength (per `sway.x`).
const SWAY_SPEED: f32 = 1.9;
const BRANCH_SPEEDS: vec3<f32> = vec3<f32>(5.3, 7.9, 4.1);
const LEAF_SPEED: f32 = 18.0;
const BRANCHES_PER_HEIGHT: f32 = 3.0;
const LEAVES_PER_HEIGHT: f32 = 14.0;
const WHOLE_REACH: f32 = 0.45;
const BRANCH_REACH: f32 = 0.22;
const LEAF_REACH: f32 = 0.12;
// How much a leaf patch's turn brightens or dims it.
const LEAF_GLINT: f32 = 0.18;
// The wind over grass (see `field_wind`): how fast it runs (tiles per second), how large
// its gusts and the waves in them are (tiles: along the wind, across it), and what is
// left of it in a lull.
const FIELD_SPEED: f32 = 1.1;
const FIELD_GUST: vec2<f32> = vec2<f32>(5.0, 4.0);
const FIELD_WAVE: vec2<f32> = vec2<f32>(0.9, 2.2);
const FIELD_CALM: f32 = 0.09;
// The windy spells (see `windy_spell`): their size (tiles, along the wind and across it)
// and how fast they pass (tiles per second). shaders/ground.wgsl has the same.
const SPELL_SIZE: vec2<f32> = vec2<f32>(24.0, 16.0);
const SPELL_SPEED: f32 = 1.1;
// How a blade answers (see `bend`): how much later its tip feels the wind than its foot
// (seconds), how it rings (radians per second) and how far (per the lean), and how much
// the lean catches the light.
const TIP_LAG: f32 = 0.22;
const RING_SPEEDS: vec2<f32> = vec2<f32>(4.6, 7.7);
const RING: vec2<f32> = vec2<f32>(0.20, 0.09);
const BLADE_GLINT: f32 = 1.0;
// Plants shade their own feet: how much light is left at the root, and how high up (per
// the copy's height) all of it is back.
const ROOT_LIGHT: f32 = 0.4;
const ROOT_HEIGHT: f32 = 0.25;
// The share of the rim light that still things keep.
const RIM_STILL: f32 = 0.15;
// The ground around what is dug into it, all per the height of what shows of it: how much
// higher it climbs at most and how many of its lumps lie along that height; how high its
// crumbs lie on the foot over that, and how many of them there are; and over how much of the
// height the shade of the foot lifts, from how much light. DUG_MOST: how high both reach
// together, tiles.
const DUG_UNEVEN: f32 = 0.16;
const DUG_LUMPS: f32 = 1.7;
const DUG_CRUMBS: f32 = 0.06;
const DUG_CRUMB: f32 = 15.0;
const DUG_MOST: f32 = 0.008;
const DUG_SHADE_HEIGHT: f32 = 0.35;
const DUG_LIGHT: f32 = 0.42;
// The snow on things (see `snow_cover`): how many of its lumps lie along a tile, how steep
// a side it holds on (the normal's upward part; the first for a dusting, the second for
// all it can hold), how much its lumps shift that (on a stone, on a plant, where they are
// what lies on one flower and not on the next) and how much their crumbs, how sharp its
// edge is, and how much its thin places are dimmer than its thick ones.
const SNOW_LUMPS: f32 = 22.0;
const SNOW_HOLDS: vec2<f32> = vec2<f32>(1.05, 0.45);
const SNOW_UNEVEN: vec2<f32> = vec2<f32>(0.3, 0.8);
const SNOW_CRUMBS: f32 = 0.12;
// Whether the crumbs of the snow and of the ground are there at all: without them, for
// weaker graphics cards, their edges are smooth.
override CRUMBS: bool = true;
const SNOW_EDGE: f32 = 0.05;
const SNOW_THIN: f32 = 0.16;
// How far under the snow's edge the surface is dark, and how dark.
const SNOW_SHADE_REACH: f32 = 0.12;
const SNOW_SHADE: f32 = 0.4;
// How much a still copy's cap follows its whole shape, not its facets.
const SNOW_ROUND: f32 = 0.8;
// Where up a plant (per its height) its snow begins, and where all of it lies.
const SNOW_SHELTER: vec2<f32> = vec2<f32>(0.3, 0.6);

/// A well-mixed number in 0..1 from a lattice point and a seed (integer hash: the same
/// on every GPU).
fn hash3(cell: vec3<i32>, seed: u32) -> f32 {
    var h = bitcast<u32>(cell.x) * 1597334673u ^ bitcast<u32>(cell.y) * 3812015801u
        ^ bitcast<u32>(cell.z) * 2798796415u ^ seed * 2246822519u;
    h = (h ^ (h >> 16u)) * 2246822519u;
    h = (h ^ (h >> 13u)) * 3266489917u;
    h = h ^ (h >> 16u);
    return f32(h & 0xffffu) / 65535.0;
}

/// Smooth noise in 0..1 over space, one feature per unit.
fn noise3(p: vec3<f32>, seed: u32) -> f32 {
    let cell = vec3<i32>(floor(p));
    let f = fract(p);
    let s = f * f * (3.0 - 2.0 * f);
    let n000 = hash3(cell, seed);
    let n100 = hash3(cell + vec3<i32>(1, 0, 0), seed);
    let n010 = hash3(cell + vec3<i32>(0, 1, 0), seed);
    let n110 = hash3(cell + vec3<i32>(1, 1, 0), seed);
    let n001 = hash3(cell + vec3<i32>(0, 0, 1), seed);
    let n101 = hash3(cell + vec3<i32>(1, 0, 1), seed);
    let n011 = hash3(cell + vec3<i32>(0, 1, 1), seed);
    let n111 = hash3(cell + vec3<i32>(1, 1, 1), seed);
    let low = mix(mix(n000, n100, s.x), mix(n010, n110, s.x), s.y);
    let high = mix(mix(n001, n101, s.x), mix(n011, n111, s.x), s.y);
    return mix(low, high, s.z);
}

struct Wind {
    // World units.
    offset: vec3<f32>,
    // See `VertexOutput::rustle`.
    rustle: f32,
}

/// The air's strength (0..1) at world point `at` at time `t`: the pattern of gusts,
/// lulls and puffs as it has drifted downwind by now (see the Wind note at the top).
fn wind_strength(at: vec3<f32>, t: f32) -> f32 {
    let air = at - vec3<f32>(frame.wind.x, 0.0, frame.wind.y) * (t * AIR_SPEED);
    // In a windy spell a gust blows over about a third of the ground; within it, about half the
    // air is a puff, the rest nearly still.
    let gust = smoothstep(0.55, 0.85, noise3(air / GUST_SIZE, 3u));
    let puff = smoothstep(0.35, 0.75, noise3(air / PUFF_SIZE, 7u));
    let storm = storm_over(at.xz);
    let blows = max(windy_spell(at.xz, t) * gust, storm);
    return CALM + (1.0 - CALM) * blows * (0.15 + 0.85 * puff);
}

// How the wind moves a vertex at `position` (model space; `world` once placed) of a
// copy placed by `world_from_model` with `sway` (see the Wind note at the top). `p`
// measures the copy in its own height (base 0, top 1); the crown's rim and top (`outer`
// 1) move most, the stem at the base (0) not at all.
fn wind(
    position: vec3<f32>,
    world: vec3<f32>,
    world_from_model: mat4x4<f32>,
    sway: vec4<f32>,
) -> Wind {
    if (sway.x <= 0.0) {
        return Wind(vec3<f32>(0.0), 0.0);
    }
    let p = position * sway.z;
    let up = clamp(p.y, 0.0, 1.0);
    let outer = clamp(length(p.xz) * 1.3 + up * 0.6, 0.0, 1.0);
    let t = frame.wind.z;
    let along = vec3<f32>(frame.wind.x, 0.0, frame.wind.y);
    let across = vec3<f32>(-frame.wind.y, 0.0, frame.wind.x);
    // The air at the copy's middle (half its height up), and at this vertex.
    let middle = (world_from_model * vec4<f32>(0.0, 0.5 / sway.z, 0.0, 1.0)).xyz;
    let gust = wind_strength(middle, t);
    let here = wind_strength(world, t);

    // The whole copy leans with the gust at its middle, rocking a little, bending from
    // its base.
    let bend = up * up;
    let lean = bend * gust * (0.75 + 0.25 * sin(t * SWAY_SPEED + sway.y));
    let whole = along * lean * WHOLE_REACH;

    // Branches: each part of the crown pushed by the air around it (a force growing
    // with the square of its speed) and swinging about that in its own time.
    let phase = noise3(p * BRANCHES_PER_HEIGHT, 11u) * 4.7 + sway.y;
    let side = noise3(p * BRANCHES_PER_HEIGHT, 29u) * 6.2832;
    let swing = sin(t * BRANCH_SPEEDS.x + phase) * 0.6
        + sin(t * BRANCH_SPEEDS.y + phase * 1.6 + 1.0) * 0.4;
    let sideways = sin(t * BRANCH_SPEEDS.z + side);
    let bob = sin(t * BRANCH_SPEEDS.y + phase * 1.3 + 2.0);
    let push = here * here;
    let branches = (along * (0.6 * push + 0.4 * swing * here)
        + across * (sideways * 0.35 * here)
        + vec3<f32>(0.0, bob * 0.25 * here, 0.0)) * outer * outer * BRANCH_REACH;

    // Leaves: small patches flutter fast, out from the crown's middle and back, only
    // where the air moves fast enough to stir them.
    let flicker = noise3(p * LEAVES_PER_HEIGHT, 41u) * 6.2832;
    let stirred = smoothstep(0.25, 0.9, here) * outer;
    let rustle = sin(t * LEAF_SPEED + flicker + sway.y) * stirred;
    let out_model = vec3<f32>(p.x, p.y - 0.45, p.z) + vec3<f32>(0.0, 1e-3, 0.0);
    let outward = normalize((world_from_model * vec4<f32>(out_model, 0.0)).xyz);
    let leaves = outward * rustle * LEAF_REACH;

    return Wind((whole + branches + leaves) * sway.x, rustle);
}

fn hash2(cell: vec2<i32>, seed: u32) -> f32 {
    return hash3(vec3<i32>(cell, 0), seed);
}

/// Smooth noise in 0..1 over a plane, one feature per unit.
fn noise2(p: vec2<f32>, seed: u32) -> f32 {
    let cell = vec2<i32>(floor(p));
    let f = fract(p);
    let s = f * f * (3.0 - 2.0 * f);
    let low = mix(hash2(cell, seed), hash2(cell + vec2<i32>(1, 0), seed), s.x);
    let high = mix(hash2(cell + vec2<i32>(0, 1), seed), hash2(cell + vec2<i32>(1, 1), seed), s.x);
    return mix(low, high, s.y);
}

/// How much of a windy spell (0..1) is over map point `at` at time `t`.
/// shaders/ground.wgsl has the same.
fn windy_spell(at: vec2<f32>, t: f32) -> f32 {
    let along = dot(at, frame.wind.xy) - t * SPELL_SPEED;
    let across = dot(at, vec2<f32>(-frame.wind.y, frame.wind.x));
    return smoothstep(0.5, 0.7, noise2(vec2<f32>(along, across) / SPELL_SIZE, 0u));
}

/// How much of the snowstorm (0..1) is over map point `at`: all of it in its middle,
/// nothing at its ragged rim. shaders/ground.wgsl has
/// the same.
fn storm_over(at: vec2<f32>) -> f32 {
    if (frame.storm.w <= 0.0) {
        return 0.0;
    }
    let step = at - frame.storm.xy;
    let away = length(step) / frame.storm.z;
    if (away > 1.2) {
        return 0.0;
    }
    let drifted = step - frame.wind.xy * (frame.storm_flight.y * 0.9);
    let torn = noise2(drifted / 2.1 + vec2<f32>(512.0), 97u) - 0.5;
    return frame.storm.w * (1.0 - smoothstep(0.1, 1.05, away + torn * 0.35));
}

/// The wind's strength (0..1) over the grass at map point `at` at time `t`: gusts with
/// lulls between them, and in a gust waves, long across the wind, one after another.
fn field_wind(at: vec2<f32>, t: f32) -> f32 {
    let along = dot(at, frame.wind.xy) - t * FIELD_SPEED;
    let across = dot(at, vec2<f32>(-frame.wind.y, frame.wind.x));
    let air = vec2<f32>(along, across);
    let gust = smoothstep(0.35, 0.75, noise2(air / FIELD_GUST, 3u));
    let wave = smoothstep(0.2, 0.8, noise2(air / FIELD_WAVE, 7u));
    let blows = max(windy_spell(at, t) * gust, storm_over(at));
    return FIELD_CALM + (1.0 - FIELD_CALM) * blows * (0.2 + 0.8 * wave);
}

struct Bent {
    // World space.
    position: vec3<f32>,
    normal: vec3<f32>,
    // See `VertexOutput::rustle`.
    rustle: f32,
}

/// `v` turned by `angle` about the unit vector `axis`.
fn turned(v: vec3<f32>, axis: vec3<f32>, angle: f32) -> vec3<f32> {
    let c = cos(angle);
    return v * c + cross(axis, v) * sin(angle) + axis * dot(axis, v) * (1.0 - c);
}

// Where the wind holds a vertex of grass, at `world` when still, on the `strand` of a
// copy placed by `world_from_model` with `sway` (see the Grass note at the top).
fn bend(
    world: vec3<f32>,
    normal: vec3<f32>,
    strand: vec4<f32>,
    world_from_model: mat4x4<f32>,
    sway: vec4<f32>,
) -> Bent {
    let root = (world_from_model * vec4<f32>(strand.xyz, 1.0)).xyz;
    let top = length(world_from_model[1].xyz) / sway.z;
    let length_w = length(world_from_model[1].xyz) * strand.w;
    let from_root = world - root;
    // 0 at the root, 1 at the tip.
    let s = min(length(from_root) / length_w, 1.3);
    // Its own time, told by where it stands.
    let own = fract(sin(dot(root.xz, vec2<f32>(127.1, 311.7))) * 43758.547) * 6.2832;
    let t = frame.wind.z;
    let air = field_wind(root.xz, t - TIP_LAG * s);
    let ring = RING.x * sin(t * RING_SPEEDS.x + own)
        + RING.y * s * sin(t * RING_SPEEDS.y + own * 2.0 + 1.0);
    // A long blade gives way more than a short one; one lying downwind already, less.
    let supple = 0.35 + 0.65 * clamp(length_w / top, 0.0, 1.0);
    let along = vec3<f32>(frame.wind.x, 0.0, frame.wind.y);
    let steep = clamp(from_root.y / max(length(from_root), 1e-6) * 1.4, 0.0, 1.0);
    let room = mix(1.0, steep, step(0.0, dot(from_root, along)));
    let angle = sway.x / top * s * supple * room * air * (1.0 + ring);
    // Not quite all the same way.
    let aside = sin(own * 3.0) * 0.35;
    let way = normalize(along + vec3<f32>(-frame.wind.y, 0.0, frame.wind.x) * aside);
    let axis = cross(vec3<f32>(0.0, 1.0, 0.0), way);
    return Bent(
        root + turned(from_root, axis, angle),
        turned(normal, axis, angle),
        air * s * BLADE_GLINT,
    );
}

struct SnowCover {
    // 0..1: whether snow lies here.
    lies: f32,
    // 0..1: how thick.
    thick: f32,
    // 0..1: how close under the snow's edge a bare place is.
    under: f32,
}

/// The snow, `amount` of it (0..1), on a surface at `at` (world space) whose normal
/// points up by `up` (-1..1); `uneven`: see SNOW_UNEVEN.
fn snow_cover(at: vec3<f32>, up: f32, amount: f32, uneven: f32) -> SnowCover {
    let lumps = smoothstep(0.2, 0.8, noise3(at * SNOW_LUMPS, 53u)) - 0.5;
    var crumbs = 0.0;
    if (CRUMBS) {
        crumbs = noise3(at * SNOW_LUMPS * 4.3, 59u) - 0.5;
    }
    let holds = mix(SNOW_HOLDS.x, SNOW_HOLDS.y, amount);
    let depth = up + lumps * uneven + crumbs * SNOW_CRUMBS - holds;
    return SnowCover(
        smoothstep(-SNOW_EDGE, SNOW_EDGE, depth),
        smoothstep(0.0, 0.45, depth),
        smoothstep(-SNOW_SHADE_REACH, 0.0, depth),
    );
}

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    let world_from_model = mat4x4<f32>(input.model_0, input.model_1, input.model_2, input.model_3);
    let rest = world_from_model * vec4<f32>(input.position, 1.0);
    // Instances scale uniformly or stretch a little (rocks); renormalizing per fragment
    // is close enough for either.
    var world_normal = (world_from_model * vec4<f32>(input.normal, 0.0)).xyz;
    var world = rest;
    var rustle = 0.0;
    if (input.sway.x > 0.0 && input.sway.w > 0.5) {
        let bent = bend(rest.xyz, world_normal, input.strand, world_from_model, input.sway);
        world = vec4<f32>(bent.position, 1.0);
        world_normal = bent.normal;
        rustle = bent.rustle;
    } else {
        let blown = wind(input.position, rest.xyz, world_from_model, input.sway);
        world = vec4<f32>(rest.xyz + blown.offset, 1.0);
        rustle = blown.rustle;
    }

    var output: VertexOutput;
    output.clip = frame.clip_from_world * world;
    output.normal = (frame.light_from_world * vec4<f32>(world_normal, 0.0)).xyz;
    let up = clamp(input.position.y * input.sway.z / ROOT_HEIGHT, 0.0, 1.0);
    let feet = select(1.0, mix(ROOT_LIGHT, 1.0, up), input.sway.x > 0.0);
    output.color = input.color * input.tint.rgb * frame.surface.rgb * feet;
    output.uv = input.uv;
    output.texture_weight = input.texture_weight;
    output.world = world.xyz;
    output.unlit = input.tint.a;
    output.rustle = rustle;
    output.rest = rest.xyz;
    output.snow = input.snow;
    let from_foot = rest.xyz - world_from_model[3].xyz;
    output.round = vec4<f32>(from_foot / max(length(from_foot), 1e-6), SNOW_ROUND);
    output.dug = vec4<f32>(0.0);
    if (input.sway.x > 0.0) {
        output.round = vec4<f32>(0.0, input.position.y * input.sway.z, 0.0, 0.0);
    } else if (input.sway.z > 0.0) {
        let above = input.position - vec3<f32>(0.0, input.sway.y, 0.0);
        let shows = length(world_from_model[1].xyz) / input.sway.z;
        output.dug = vec4<f32>(above * input.sway.z, shows);
    }
    return output;
}

struct FragmentOutput {
    @location(0) color: vec4<f32>,
    // Which of the pixel's samples are drawn: the ground's edge on what is dug into it is as
    // smooth as the edges of shapes.
    @builtin(sample_mask) samples: u32,
}

@fragment
fn fs_main(input: VertexOutput) -> FragmentOutput {
    let texel = textureSample(base_color, base_sampler, input.uv);
    if (input.texture_weight > 0.5 && texel.a < 0.25) {
        discard;
    }
    let length_n = length(input.normal);
    var n = select(vec3<f32>(0.0, 0.0, 1.0), input.normal / length_n, length_n > 1e-6);
    var albedo = input.color * mix(vec3<f32>(1.0), texel.rgb, input.texture_weight);
    var samples = 0xffffffffu;
    let pixel = max(fwidth(input.dug.y), 1e-6);
    if (input.dug.w > 0.0) {
        let lumps = smoothstep(0.15, 0.85, noise3(input.dug.xyz * DUG_LUMPS, 61u));
        var crumbs = 0.5;
        if (CRUMBS) {
            crumbs = noise3(input.dug.xyz * DUG_CRUMB, 67u);
        }
        let most = min(DUG_MOST / (input.dug.w * (DUG_UNEVEN + DUG_CRUMBS)), 1.0);
        let climbs = most * (DUG_UNEVEN * lumps + DUG_CRUMBS * crumbs * crumbs);
        let above = input.dug.y - climbs;
        let covered = u32(round(clamp(above / pixel + 0.5, 0.0, 1.0) * 4.0));
        if (covered == 0u) {
            discard;
        }
        samples = select((1u << covered) - 1u, 0xffffffffu, covered == 4u);
        albedo *= mix(DUG_LIGHT, 1.0, smoothstep(0.0, DUG_SHADE_HEIGHT, above));
    }
    if (input.snow.w > 0.0) {
        // Up, in the lighting frame.
        let up = frame.light_from_world[1].xyz;
        let faces_up = mix(dot(n, up), input.round.y, input.round.w);
        let plant = input.round.w <= 0.0;
        let uneven = select(SNOW_UNEVEN.x, SNOW_UNEVEN.y, plant);
        let open = smoothstep(SNOW_SHELTER.x, SNOW_SHELTER.y, input.round.y);
        let amount = input.snow.w * select(1.0, open, plant);
        let snow = snow_cover(input.rest, faces_up, amount, uneven);
        let white = input.snow.rgb * (1.0 - SNOW_THIN * (1.0 - snow.thick));
        albedo = mix(
            albedo * (1.0 - SNOW_SHADE * snow.under),
            white * frame.surface.rgb,
            snow.lies,
        );
        // Its caps are rounder than what they lie on.
        let whole = (frame.light_from_world * vec4<f32>(input.round.xyz, 0.0)).xyz;
        n = normalize(mix(n, select(whole, up, plant), 0.75 * snow.lies));
    }
    // Half-Lambert keeps the shaded sides readable from far away.
    let wrap = dot(n, frame.light.xyz) * 0.5 + 0.5;
    let ambient = frame.light.w;
    // A leaf patch turning in the wind catches the light, or turns from it.
    let glint = 1.0 + LEAF_GLINT * input.rustle;
    let lit = mix(ambient + (1.0 - ambient) * wrap * wrap, 1.0, input.unlit) * glint;
    // What does not sway lies on the ground: a full rim would make a floating ball of a rock.
    let edge = select(1.0, RIM_STILL, input.round.w > 0.0) * frame.surface.w;
    let rim = pow(clamp(1.0 - n.z, 0.0, 1.0), 3.0) * edge * (1.0 - input.unlit);

    var fade = 1.0;
    if (frame.map.x > 0.0 && frame.map.z > 0.0) {
        let at = input.world.xz;
        let inside = min(min(at.x, at.y), min(frame.map.x - at.x, frame.map.y - at.y));
        fade = smoothstep(0.0, frame.map.z, inside);
    }
    let shade = mix(vec3<f32>(1.0), STORM_SHADE, storm_over(input.world.xz));
    let light = fade * sight_light(input.world.xz) * shade;
    return FragmentOutput(vec4<f32>((albedo * lit + vec3<f32>(rim)) * light, 1.0), samples);
}
