// What stands on the ground, laid over it: the 3D layer draws the two apart (see
// `SceneRenderer::render`), as only the things have edges for multisampling to smooth. Their
// picture is as large as the target and premultiplied: a pixel's samples together tell its
// color and, by their alpha, how much of it the things cover.
//
// The samples are put together here and not by the pass that draws them: the graphics card
// would write that picture out whole only for it to be read again.

// With one sample a pixel their edges may be smoothed here instead (`fs_smoothed`): cheaper,
// and never the ground's own details, which are not in this picture. After Timothy Lottes'
// FXAA: across a pixel where neighbours differ much, the picture is averaged along the edge.

// The things with four samples a pixel, or with one where there is no multisampling.
@group(0) @binding(0) var sampled: texture_multisampled_2d<f32>;
@group(0) @binding(1) var plain: texture_2d<f32>;
@group(0) @binding(2) var plain_sampler: sampler;

// The longest way along an edge (pixels), and how much it shortens where the picture is
// bright or nothing is clear.
const EDGE_SPAN: f32 = 8.0;
const EDGE_LESS: f32 = 0.125;
const EDGE_LEAST: f32 = 0.0078125;
// Neighbours that differ by less than this are no edge: the picture stays as sharp as it is.
const EDGE_FROM: f32 = 0.06;

// A triangle over the whole target.
@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(corner * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs_sampled(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let at = vec2<i32>(position.xy);
    let seen = textureLoad(sampled, at, 0) + textureLoad(sampled, at, 1)
        + textureLoad(sampled, at, 2) + textureLoad(sampled, at, 3);
    return over_ground(seen * 0.25);
}

@fragment
fn fs_plain(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    return over_ground(textureLoad(plain, vec2<i32>(position.xy), 0));
}

// What tells an edge at a pixel's corner or middle: how bright the picture looks there, and
// how much of it is a thing at all.
fn tells(seen: vec4<f32>) -> f32 {
    return sqrt(max(dot(seen.rgb, vec3<f32>(0.299, 0.587, 0.114)), 0.0)) * 0.5 + seen.a * 0.5;
}

fn plain_at(at: vec2<f32>) -> vec4<f32> {
    return textureSampleLevel(plain, plain_sampler, at / vec2<f32>(textureDimensions(plain)), 0.0);
}

@fragment
fn fs_smoothed(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let at = position.xy;
    let middle = plain_at(at);
    let nw = tells(plain_at(at + vec2<f32>(-0.5, -0.5)));
    let ne = tells(plain_at(at + vec2<f32>(0.5, -0.5)));
    let sw = tells(plain_at(at + vec2<f32>(-0.5, 0.5)));
    let se = tells(plain_at(at + vec2<f32>(0.5, 0.5)));
    let here = tells(middle);
    let least = min(here, min(min(nw, ne), min(sw, se)));
    let most = max(here, max(max(nw, ne), max(sw, se)));
    if (most - least < EDGE_FROM) {
        return over_ground(middle);
    }
    // Along the edge: across the way the picture changes most.
    var along = vec2<f32>((sw + se) - (nw + ne), (nw + sw) - (ne + se));
    let less = max((nw + ne + sw + se) * 0.25 * EDGE_LESS, EDGE_LEAST);
    let steep = 1.0 / (min(abs(along.x), abs(along.y)) + less);
    along = clamp(along * steep, vec2<f32>(-EDGE_SPAN), vec2<f32>(EDGE_SPAN));
    let near = 0.5 * (plain_at(at + along * (1.0 / 3.0 - 0.5))
        + plain_at(at + along * (2.0 / 3.0 - 0.5)));
    let wide = near * 0.5 + 0.25 * (plain_at(at - along * 0.5) + plain_at(at + along * 0.5));
    // The wide one may have run past the edge's end into something else.
    let told = tells(wide);
    if (told < least || told > most) {
        return over_ground(near);
    }
    return over_ground(wide);
}

fn over_ground(seen: vec4<f32>) -> vec4<f32> {
    // Much of the picture is bare ground.
    if (all(seen == vec4<f32>(0.0))) {
        discard;
    }
    return seen;
}
