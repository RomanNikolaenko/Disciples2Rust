// What stands on the ground, laid over it: the 3D layer draws the two apart (see
// `SceneRenderer::render`), as only the things have edges for multisampling to smooth. Their
// picture is as large as the target and premultiplied: a pixel's samples together tell its
// color and, by their alpha, how much of it the things cover.
//
// The samples are put together here and not by the pass that draws them: the graphics card
// would write that picture out whole only for it to be read again.

// The things with four samples a pixel, or with one where the card has no multisampling.
@group(0) @binding(0) var sampled: texture_multisampled_2d<f32>;
@group(0) @binding(1) var plain: texture_2d<f32>;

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

fn over_ground(seen: vec4<f32>) -> vec4<f32> {
    // Much of the picture is bare ground.
    if (all(seen == vec4<f32>(0.0))) {
        discard;
    }
    return seen;
}
