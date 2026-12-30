// Light about figures singled out on the map: a bright uneven outline of the body and a
// soft glow around it, in the figure's color, nothing over the body itself. The formula is
// Gallean's (WorldHighlight.sksl; Apache-2.0, see licenses/GALLEAN.md).
//
// The bodies were drawn beforehand into a picture as large as the target, a channel for
// each figure (`fs_silhouette` in shaders/skinned.wgsl): 1 where it is. It has no
// multisampling, so the light smooths the edge by itself. Colors are linear, the output
// premultiplied.

@group(0) @binding(0) var bodies: texture_2d<f32>;
@group(0) @binding(1) var bodies_sampler: sampler;

struct Light {
    // The pixels it may reach: left, top, right, bottom.
    bounds: vec4<f32>,
    // rgb: its color; a: 0 for the body in the red channel, 1 for the green.
    color: vec4<f32>,
    // xy: the target's size (pixels); z: how far the glow reaches (0: no light).
    size: vec4<f32>,
}

@group(0) @binding(2) var<uniform> lights: array<Light, 2>;

struct Lit {
    @builtin(position) clip: vec4<f32>,
    @location(0) @interpolate(flat) index: u32,
}

const TAU: f32 = 6.2831853;
// Gallean's figures glow this far, and its other lengths were set beside that.
const GLOW_REACH: f32 = 9.0;
const GLOW_GAIN: f32 = 1.8;
const GLOW_BRIGHTNESS: f32 = 0.65;
const GLOW_GAINS: vec2<f32> = vec2<f32>(0.15, 2.0);
const OUTLINE_WIDTH: f32 = 1.4;
const OUTLINE_SAMPLES: u32 = 16u;
const NOISE_SCALE: f32 = 0.055;
const MIN_STRENGTH: f32 = 0.12;
const HEAT_START: f32 = 0.55;
const WHITE_AMOUNT: f32 = 0.65;
// The blur: this many samples in each of its rings.
const BLUR_RINGS: u32 = 4u;
const BLUR_SAMPLES: u32 = 14u;

// Two triangles over the pixels of light `instance`.
@vertex
fn vs_main(
    @builtin(vertex_index) index: u32,
    @builtin(instance_index) instance: u32,
) -> Lit {
    let light = lights[instance];
    let corner = vec2<f32>(
        f32(index == 1u || index == 2u || index == 4u),
        f32(index == 2u || index == 4u || index == 5u),
    );
    let at = mix(light.bounds.xy, light.bounds.zw, corner) / light.size.xy;
    var lit: Lit;
    lit.clip = vec4<f32>(at.x * 2.0 - 1.0, 1.0 - at.y * 2.0, 0.0, 1.0);
    lit.index = instance;
    return lit;
}

fn body(at: vec2<f32>, light: Light) -> f32 {
    let seen = textureSampleLevel(bodies, bodies_sampler, at / light.size.xy, 0.0);
    return mix(seen.r, seen.g, light.color.a);
}

fn hash(at: vec2<f32>) -> f32 {
    var seed = fract(at.xyx * 0.1031);
    seed += dot(seed, seed.yzx + 33.33);
    return fract((seed.x + seed.y) * seed.z);
}

fn noise(at: vec2<f32>) -> f32 {
    let cell = floor(at);
    let offset = fract(at);
    let blend = offset * offset * (3.0 - 2.0 * offset);
    let above = mix(hash(cell), hash(cell + vec2<f32>(1.0, 0.0)), blend.x);
    let below = mix(hash(cell + vec2<f32>(0.0, 1.0)), hash(cell + vec2<f32>(1.0)), blend.x);
    return mix(above, below, blend.y);
}

// The body grown by the outline's width.
fn outlined(at: vec2<f32>, width: f32, light: Light) -> f32 {
    var most = 0.0;
    for (var index = 0u; index < OUTLINE_SAMPLES; index++) {
        let angle = f32(index) * TAU / f32(OUTLINE_SAMPLES);
        let away = vec2<f32>(cos(angle), sin(angle)) * width;
        most = max(most, max(body(at + away, light), body(at + away * 0.5, light)));
    }
    return most;
}

// The body blurred by a bell curve a third as wide as the glow's `reach`.
fn blurred(at: vec2<f32>, reach: f32, light: Light) -> f32 {
    var sum = body(at, light) * 0.5;
    var weights = 0.5;
    for (var ring = 1u; ring <= BLUR_RINGS; ring++) {
        // A farther ring stands for more of the curve.
        let r = f32(ring) / f32(BLUR_RINGS) * 2.5;
        let weight = r * exp(-0.5 * r * r);
        for (var index = 0u; index < BLUR_SAMPLES; index++) {
            let angle = (f32(index) + 0.5 * f32(ring)) * TAU / f32(BLUR_SAMPLES);
            sum += body(at + vec2<f32>(cos(angle), sin(angle)) * r * reach / 3.0, light) * weight;
            weights += weight;
        }
    }
    return sum / weights;
}

@fragment
fn fs_main(lit: Lit) -> @location(0) vec4<f32> {
    let light = lights[lit.index];
    let at = lit.clip.xy;
    // Nothing over either body.
    let seen = textureSampleLevel(bodies, bodies_sampler, at / light.size.xy, 0.0);
    let coverage = max(seen.r, seen.g);
    if (coverage >= 1.0) {
        discard;
    }
    let reach = light.size.z;
    let scale = reach / GLOW_REACH;
    // Uneven, and still as the figure is: measured from its own corner.
    let grained = (at - light.bounds.xy) / scale * NOISE_SCALE;
    let grain = (noise(grained) + 0.5 * noise(grained * 2.03 + vec2<f32>(17.0, 31.0))) / 1.5;
    let strength = mix(MIN_STRENGTH, 1.0, smoothstep(0.3, 0.65, grain));
    let heat = smoothstep(HEAT_START, 1.0, grain);
    let outline = outlined(at, max(OUTLINE_WIDTH * scale, 1.0), light) * strength;
    let gain = GLOW_GAIN * mix(GLOW_GAINS.x, GLOW_GAINS.y, grain);
    let glow = min(blurred(at, reach, light) * gain, 1.0);
    let hot = mix(light.color.rgb, vec3<f32>(1.0), heat * WHITE_AMOUNT);
    let color = mix(light.color.rgb * GLOW_BRIGHTNESS, hot, outline);
    let alpha = max(outline, glow) * (1.0 - coverage);
    return vec4<f32>(color * alpha, alpha);
}
