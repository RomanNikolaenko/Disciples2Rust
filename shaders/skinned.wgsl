// Skinned, lit models: the game's 3D layer.
//
// Spaces (see src/engine/model): vertices arrive in mesh space; the blended joint
// matrices take them to model space; `clip_from_model` takes them to clip space and
// `light_from_model` turns normals into the lighting frame, in which `light.xyz` points
// towards the light and +Z towards the viewer.
//
// Color: material colors and the output are linear; a part's texture is sRGB (the
// sampler decodes it) and multiplies a vertex's color by its texture weight; texture
// alpha below a quarter discards the fragment (leaves). The target
// is sRGB, cleared to transparent black, and every fragment is opaque, so the target
// ends up holding premultiplied alpha (including resolved MSAA edges) for the UI to
// composite.
//
// A figure may crumble away, from its top down: what is gone of it is discarded too, and
// the ragged edges of what is left are charred and glow.

const MAX_JOINTS: u32 = 128u;

struct Draw {
    clip_from_model: mat4x4<f32>,
    light_from_model: mat4x4<f32>,
    // xyz: unit vector towards the light; w: ambient level (0..1).
    light: vec4<f32>,
    // rgb: linear color multiplier; w: rim light strength.
    surface: vec4<f32>,
    // Takes a point of the model to its height there: 0 at the feet, 1 at the top.
    height: vec4<f32>,
    // rgb: linear color its crumbling edges glow in; w: how much of it is gone (0: whole).
    crumbling: vec4<f32>,
    joints: array<mat4x4<f32>, MAX_JOINTS>,
}

@group(0) @binding(0) var<uniform> draw: Draw;
// The drawn part's texture (1x1 white for parts without one).
@group(1) @binding(0) var base_color: texture_2d<f32>;
@group(1) @binding(1) var base_sampler: sampler;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) texture_weight: f32,
    @location(5) joints: vec4<u32>,
    @location(6) weights: vec4<f32>,
}

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) color: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) texture_weight: f32,
    // Where it is in the model, in heights of it, and how high there (0..1).
    @location(4) place: vec4<f32>,
}

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    // Weights sum to 1, so the blend stays affine.
    let skin = draw.joints[min(input.joints.x, MAX_JOINTS - 1u)] * input.weights.x
        + draw.joints[min(input.joints.y, MAX_JOINTS - 1u)] * input.weights.y
        + draw.joints[min(input.joints.z, MAX_JOINTS - 1u)] * input.weights.z
        + draw.joints[min(input.joints.w, MAX_JOINTS - 1u)] * input.weights.w;
    let model_position = skin * vec4<f32>(input.position, 1.0);
    // Joint matrices carry no shear in practice; normals are renormalized per fragment.
    let model_normal = (skin * vec4<f32>(input.normal, 0.0)).xyz;

    var output: VertexOutput;
    output.clip = draw.clip_from_model * model_position;
    output.normal = (draw.light_from_model * vec4<f32>(model_normal, 0.0)).xyz;
    output.color = input.color * draw.surface.rgb;
    output.uv = input.uv;
    output.texture_weight = input.texture_weight;
    output.place = vec4<f32>(
        model_position.xyz * length(draw.height.xyz),
        dot(draw.height, model_position),
    );
    return output;
}

// A number in 0..1 that looks random, always the same for a corner of the grid.
fn chance(corner: vec3<i32>) -> f32 {
    var x = bitcast<u32>(corner.x) * 0x9e3779b9u
        ^ bitcast<u32>(corner.y) * 0x85ebca6bu
        ^ bitcast<u32>(corner.z) * 0xc2b2ae35u;
    x = (x ^ (x >> 15u)) * 0x2c1b3c6du;
    x = (x ^ (x >> 12u)) * 0x297a2d39u;
    x = x ^ (x >> 15u);
    return f32(x >> 8u) / 16777216.0;
}

// Smooth random grain, 0..1.
fn grain(at: vec3<f32>) -> f32 {
    let corner = vec3<i32>(floor(at));
    let inside = fract(at);
    let t = inside * inside * (3.0 - 2.0 * inside);
    let near = mix(
        mix(chance(corner), chance(corner + vec3<i32>(1, 0, 0)), t.x),
        mix(chance(corner + vec3<i32>(0, 1, 0)), chance(corner + vec3<i32>(1, 1, 0)), t.x),
        t.y,
    );
    let far = mix(
        mix(chance(corner + vec3<i32>(0, 0, 1)), chance(corner + vec3<i32>(1, 0, 1)), t.x),
        mix(chance(corner + vec3<i32>(0, 1, 1)), chance(corner + vec3<i32>(1, 1, 1)), t.x),
        t.y,
    );
    return mix(near, far, t.z);
}

// How long (a share of the whole crumbling) a point still has: below zero it is gone. The
// top goes first, the grain makes it ragged.
fn left_to_crumble(place: vec4<f32>) -> f32 {
    let ragged = 0.65 * grain(place.xyz * 13.0) + 0.35 * grain(place.xyz * 31.0);
    let turn = 0.6 * (1.0 - clamp(place.w, 0.0, 1.0)) + 0.4 * ragged;
    return turn - draw.crumbling.w * 1.01;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let texel = textureSample(base_color, base_sampler, input.uv);
    if (input.texture_weight > 0.5 && texel.a < 0.25) {
        discard;
    }
    var left = 1.0;
    if (draw.crumbling.w > 0.0) {
        left = left_to_crumble(input.place);
        if (left < 0.0) {
            discard;
        }
    }
    let length_n = length(input.normal);
    let n = select(vec3<f32>(0.0, 0.0, 1.0), input.normal / length_n, length_n > 1e-6);
    // Half-Lambert keeps the side away from the light readable on a small figure.
    let wrap = dot(n, draw.light.xyz) * 0.5 + 0.5;
    let ambient = draw.light.w;
    let lit = ambient + (1.0 - ambient) * wrap * wrap;
    // A thin rim where the surface turns away from the viewer separates the figure
    // from the ground behind it.
    // (Not where it is seen from inside, as under a hollow plate of armor: n.z is far below
    // zero there, and all of it would glow.)
    let rim = pow(clamp(1.0 - abs(n.z), 0.0, 1.0), 3.0) * draw.surface.w;
    let albedo = input.color * mix(vec3<f32>(1.0), texel.rgb, input.texture_weight);
    // Charred beside the edge, burning at it.
    let char = smoothstep(0.02, 0.16, left);
    let near = 1.0 - smoothstep(0.0, 0.07, left);
    let ember = near * near * (0.35 + 0.9 * near * near * near);
    let shown = (albedo * lit + vec3<f32>(rim)) * mix(0.12, 1.0, char);
    return vec4<f32>(shown + draw.crumbling.rgb * ember, 1.0);
}

// Where the figure is, for the light about it (shaders/glow.wgsl).
@fragment
fn fs_silhouette(input: VertexOutput) -> @location(0) vec4<f32> {
    let texel = textureSample(base_color, base_sampler, input.uv);
    if (input.texture_weight > 0.5 && texel.a < 0.25) {
        discard;
    }
    if (draw.crumbling.w > 0.0 && left_to_crumble(input.place) < 0.0) {
        discard;
    }
    return vec4<f32>(1.0);
}
