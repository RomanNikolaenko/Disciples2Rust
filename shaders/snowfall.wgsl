// Snow flying on the wind: a snowstorm over a round place on the map (`frame.storm`), drawn
// over the scene. There is no geometry and nothing is kept between frames: each copy of a
// quad finds from its number and the storm's age where it is now.
//
// The first VEILS copies are veils, long soft streamers of powder that run low over the
// ground; the others are flakes, short streaks along the way they fly. Both cross the storm
// with the wind, a little faster and slower as it surges, and come in again on the windward
// side by another path. The flakes sink as they go, swirl a little and are thicker in some
// places of the air than in others, so that the snow comes in waves.
//
// The storm's shade on the ground, which makes white flakes show over white snow, is in
// shaders/ground.wgsl and shaders/props.wgsl.
//
// Colors are linear; the output is premultiplied.

struct Frame {
    clip_from_world: mat4x4<f32>,
    // A rotation; its z looks towards the eye.
    light_from_world: mat4x4<f32>,
    light: vec4<f32>,
    surface: vec4<f32>,
    // x, y: the map's size along world x and z (0: no fade); z: fade width; w: 1 to
    // darken what the sight map has not seen (see shaders/ground.wgsl).
    map: vec4<f32>,
    // x, y: the line of sight's world (x, z) step per unit of height, towards the eye.
    sight: vec4<f32>,
    // x, y: the unit world (x, z) direction the wind blows towards; z: its time, seconds.
    wind: vec4<f32>,
    // The ground's round marks (see shaders/ground.wgsl); unused here.
    marks: array<vec4<f32>, 9>,
    // The snowstorm: x, y its middle (world x, z), z its radius, w its strength (0: none).
    storm: vec4<f32>,
    // x: the ground's height under it; y: its age, seconds; z: screen pixels per world
    // unit; w: how many copies are drawn.
    storm_flight: vec4<f32>,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var sight: texture_2d<f32>;
@group(0) @binding(2) var sight_sampler: sampler;

const TAU: f32 = 6.2831853;

// The flight: tiles a second, how much of it the surges add and take (below 1, or the snow
// would turn back) and how fast they follow each other (radians a second).
const FLIGHT: f32 = 4.2;
const SURGE: f32 = 0.35;
const SURGE_SPEED: f32 = 0.9;
// How high (tiles) the snow flies, and how fast (tiles a second) it sinks.
const HIGHEST: f32 = 1.5;
const SINKING: f32 = 0.45;
// Flakes: their radius (tiles, smallest and largest), never thinner on the screen than
// THINNEST pixels; for how long (seconds) of their flight they are drawn at once, and the
// longest streak (pixels).
const FLAKE: vec2<f32> = vec2<f32>(0.009, 0.026);
const THINNEST: f32 = 1.0;
const EXPOSURE: f32 = 0.02;
const LONGEST: f32 = 22.0;
const FLAKE_COLOR: vec3<f32> = vec3<f32>(0.93, 0.98, 1.04);
const FLAKE_COVER: f32 = 0.92;
// The waves of thicker snow: tiles along the wind and across it.
const WAVE: vec2<f32> = vec2<f32>(2.6, 1.1);
// Veils: how many, their half length and half width (tiles), and how much they cover.
override VEILS: u32 = 28u;
const VEIL: vec2<f32> = vec2<f32>(1.5, 0.34);
const VEIL_COLOR: vec3<f32> = vec3<f32>(0.80, 0.87, 0.95);
const VEIL_COVER: f32 = 0.42;
// How far (tiles) towards the eye all of it is drawn from where it is: that changes
// nothing in the picture but what hides it, so the ground does not cut the veils.
const NEARER: vec2<f32> = vec2<f32>(0.9, 0.05);

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    // Along the flight (1: ahead) and across it, -1..1.
    @location(0) at: vec2<f32>,
    @location(1) @interpolate(flat) cover: f32,
    // A veil's own number, from 1; 0 for a flake.
    @location(2) @interpolate(flat) veil: f32,
    // A flake's half length over its half width.
    @location(3) @interpolate(flat) long: f32,
    // The map point seen behind it.
    @location(4) behind: vec2<f32>,
}

fn hash(index: u32, seed: u32) -> f32 {
    var h = index * 0x9E3779B1u + seed * 0x85EBCA77u;
    h = (h ^ (h >> 15u)) * 0x2C1B3C6Du;
    h = (h ^ (h >> 12u)) * 0x297A2D39u;
    h = h ^ (h >> 15u);
    return f32(h >> 8u) / 16777216.0;
}

/// Smooth noise in 0..1 over a plane, one feature per unit.
fn noise(p: vec2<f32>, seed: u32) -> f32 {
    let cell = vec2<i32>(floor(p));
    let f = fract(p);
    let s = f * f * (3.0 - 2.0 * f);
    let corner = array<f32, 4>(
        hash(u32(cell.x) + u32(cell.y) * 4099u, seed),
        hash(u32(cell.x + 1) + u32(cell.y) * 4099u, seed),
        hash(u32(cell.x) + u32(cell.y + 1) * 4099u, seed),
        hash(u32(cell.x + 1) + u32(cell.y + 1) * 4099u, seed),
    );
    return mix(mix(corner[0], corner[1], s.x), mix(corner[2], corner[3], s.x), s.y);
}

/// The map point the eye sees behind `at` (world), `height` over the ground: what flies high
/// at the map's rim must not show against the dark past it.
fn behind(at: vec3<f32>, height: f32) -> vec2<f32> {
    return at.xz - frame.sight.xy * height;
}

/// The light a point keeps at the map's edge and under the fog of war, where snow is
/// not seen either (see shaders/props.wgsl).
fn shown_at(at: vec2<f32>) -> f32 {
    if (frame.map.x <= 0.0 || frame.map.y <= 0.0) {
        return 1.0;
    }
    let inside = min(min(at.x, at.y), min(frame.map.x - at.x, frame.map.y - at.y));
    let edge = smoothstep(0.0, max(frame.map.z, 1e-3), inside);
    if (frame.map.w < 0.5) {
        return edge;
    }
    return edge * textureSampleLevel(sight, sight_sampler, at / frame.map.xy, 0.0).r;
}

@vertex
fn vs_main(
    @builtin(vertex_index) corner: u32,
    @builtin(instance_index) index: u32,
) -> VertexOutput {
    let veil = index < VEILS;
    let radius = frame.storm.z;
    let age = frame.storm_flight.y;
    let along = vec3<f32>(frame.wind.x, 0.0, frame.wind.y);
    let across = vec3<f32>(-frame.wind.y, 0.0, frame.wind.x);

    // How far the air has gone, and this copy in it.
    let blown = FLIGHT * (age + SURGE * sin(age * SURGE_SPEED) / SURGE_SPEED);
    let pace = select(mix(0.72, 1.28, hash(index, 1u)), mix(0.75, 0.95, hash(index, 1u)), veil);
    let crossing = hash(index, 2u) + blown * pace / (2.0 * radius);
    // Each time across it has another path.
    let turn = index + u32(floor(crossing)) * 65537u;
    let x = (fract(crossing) * 2.0 - 1.0) * radius;
    let phase = hash(turn, 3u) * TAU;
    let swirl = sin(age * mix(1.3, 2.9, hash(index, 4u)) + phase);
    let y = (hash(turn, 5u) * 2.0 - 1.0) * radius + swirl * 0.16;

    // Sinking, and in again from above; thicker low over the ground.
    let drop = fract(hash(turn, 6u) - age * SINKING * pace / HIGHEST);
    var height = HIGHEST * drop * sqrt(drop);
    if (veil) {
        height = mix(0.05, 0.45, hash(turn, 6u)) + swirl * 0.04;
    }
    let map_point = frame.storm.xy + along.xz * x + across.xz * y;
    let middle = vec3<f32>(map_point.x, frame.storm_flight.x + height, map_point.y);

    // Thinning towards the storm's rim, more flakes the stronger it is, in waves.
    let rim = 1.0 - smoothstep(0.55, 1.0, length(vec2<f32>(x, y)) / radius);
    let rank = hash(index, 7u);
    let stirred = smoothstep(rank * 0.9, rank * 0.9 + 0.1, frame.storm.w);
    let wave = noise(vec2<f32>(x - blown, y) / WAVE + 512.0, 8u);
    var cover = rim * stirred;
    if (veil) {
        // Each swells and thins on its way.
        cover *= VEIL_COVER * frame.storm.w * smoothstep(0.0, 0.3, 1.0 - abs(x) / radius);
    } else {
        let lands = smoothstep(0.0, 0.06, drop) * smoothstep(1.0, 0.85, drop);
        cover *= shown_at(behind(middle, height)) * FLAKE_COVER * lands * mix(0.2, 1.0, smoothstep(0.3, 0.62, wave));
    }

    // A quad along the flight, facing the eye.
    let eye = vec3<f32>(
        frame.light_from_world[0].z,
        frame.light_from_world[1].z,
        frame.light_from_world[2].z,
    );
    let speed = FLIGHT * pace * (1.0 + SURGE * cos(age * SURGE_SPEED));
    let sway = cos(age * 2.1 + phase) * 0.5;
    var flight = along * speed + across * sway - vec3<f32>(0.0, SINKING * pace, 0.0);
    if (veil) {
        flight = along * speed + across * sway * 0.3;
    }
    // As the eye sees it: without what goes towards it.
    let seen = flight - eye * dot(flight, eye);
    let ahead = seen / max(length(seen), 1e-5);
    let side = cross(eye, ahead);
    let zoom = max(frame.storm_flight.z, 1e-3);
    var size = VEIL * mix(0.6, 1.3, hash(index, 9u));
    if (!veil) {
        let own = hash(index, 9u);
        let wide = mix(FLAKE.x, FLAKE.y, own * own * own);
        let drawn = max(wide, THINNEST / zoom);
        // One drawn wider than it is covers less.
        cover *= mix(1.0, wide / drawn, 0.6);
        let streak = min(length(seen) * EXPOSURE, LONGEST / zoom) * 0.5;
        size = vec2<f32>(drawn + streak, drawn);
    }

    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(1.0, -1.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, 1.0),
    );
    let at = corners[corner];
    var output: VertexOutput;
    output.at = at;
    output.cover = cover;
    output.veil = select(0.0, f32(index) + 1.0, veil);
    output.long = size.x / size.y;
    let shown = middle + ahead * (at.x * size.x) + side * (at.y * size.y);
    output.behind = behind(shown, shown.y - frame.storm_flight.x);
    let world = shown + eye * select(NEARER.y, NEARER.x, veil);
    output.clip = frame.clip_from_world * vec4<f32>(world, 1.0);
    if (cover < 0.004) {
        // Nothing of it to draw: all its corners in one place.
        output.clip = vec4<f32>(2.0, 2.0, 0.5, 1.0);
    }
    return output;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let at = input.at;
    if (input.veil > 0.5) {
        // Ragged, frayed at its tail, and changing as it goes.
        let own = input.veil * 17.0;
        let torn = noise(vec2<f32>(at.x * 2.2 - frame.storm_flight.y * 1.1, at.y * 1.7) + own, 21u)
            * 0.65
            + noise(vec2<f32>(at.x * 5.5 - frame.storm_flight.y * 2.3, at.y * 4.0) + own, 22u)
            * 0.35;
        let soft = (1.0 - at.x * at.x) * (1.0 - smoothstep(0.0, 1.0, abs(at.y)));
        // So long that the map may end under a part of it.
        let shown = shown_at(input.behind);
        let cover = input.cover * soft * smoothstep(0.25, 0.75, torn) * shown;
        return vec4<f32>(VEIL_COLOR * cover, cover);
    }
    // A soft streak with round ends, fading behind its head.
    let along = max(abs(at.x) * input.long - (input.long - 1.0), 0.0);
    let away = length(vec2<f32>(along, at.y));
    let tail = mix(0.12, 1.0, smoothstep(-1.0, 0.7, at.x));
    let cover = input.cover * (1.0 - smoothstep(0.25, 1.0, away)) * tail;
    return vec4<f32>(FLAKE_COLOR * cover, cover);
}
