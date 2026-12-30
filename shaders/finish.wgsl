// What is done to the 3D layer's whole picture once it is drawn, each only if the player
// wants it: sharpening, a glow about what shines (bloom), a blur away from the middle of the
// screen (depth of field), a blur along the camera's way (motion blur), and the looks of a
// film: its grading, a darker rim (vignette), its grain and the colored fringes of a lens.
//
// The `override`s say what there is and how much work goes into it; what is not wanted costs
// nothing. The layer may be transparent (figures on a stage painted by the interface): there
// is no whole picture then to blur, light or color, and it is only sharpened.
//
// Colors are linear and premultiplied, as in the layer.

struct Frame {
    // The picture's size in pixels, and one over it.
    size: vec4<f32>,
    // Where on the picture before (0..1) was what now shows at a place of this one: the two
    // columns of the map between them; and its offset, the seconds passed, and whether the
    // layer is a whole picture (1) or stands on a stage (0).
    since: vec4<f32>,
    moved: vec4<f32>,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(1) @binding(0) var picture: texture_2d<f32>;
@group(1) @binding(1) var picture_sampler: sampler;
// The glow, blurred (see `fs_bright` and what follows it).
@group(2) @binding(0) var glow: texture_2d<f32>;

override SHARPENING: f32 = 0.0;
override BLOOM: f32 = 0.0;
override DEPTH_OF_FIELD: bool = false;
override MOTION_BLUR: bool = false;
override GRADING: bool = false;
override VIGNETTE: bool = false;
override FILM_GRAIN: bool = false;
override ABERRATION: bool = false;
// Samples of either blur.
override SAMPLES: u32 = 12u;

// The share of the picture's height, from its middle up and down, that is sharp; and how far
// the blur at its edges reaches, a share of the height too.
const IN_FOCUS: f32 = 0.20;
const OUT_OF_FOCUS: f32 = 0.0042;
// How much of a frame's way is blurred, and the longest blur (a share of the height).
const SHUTTER: f32 = 0.5;
const LONGEST: f32 = 0.025;
// How bright a color has to be to shine, from where on fully, and how colored: snow in the
// sun is bright too, but does not shine as fire and magic do.
const SHINES: vec2<f32> = vec2<f32>(0.30, 0.80);
const COLORED: vec2<f32> = vec2<f32>(0.35, 0.80);
const FRINGE: f32 = 0.011;
const TURN: f32 = 2.3999632;

@vertex
fn vs_screen(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(corner * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
}

fn whole() -> bool {
    return frame.moved.w > 0.5;
}

// The picture at `at` (0..1), its colors parted towards its corners as by a lens.
fn seen(at: vec2<f32>) -> vec4<f32> {
    let here = textureSampleLevel(picture, picture_sampler, at, 0.0);
    if (!ABERRATION || !whole()) {
        return here;
    }
    let off = at - 0.5;
    let away = off * dot(off, off) * FRINGE;
    let red = textureSampleLevel(picture, picture_sampler, at + away, 0.0).r;
    let blue = textureSampleLevel(picture, picture_sampler, at - away, 0.0).b;
    return vec4<f32>(red, here.g, blue, here.a);
}

// Contrast-adaptive sharpening (after AMD's CAS): a pixel stands out more from its four
// neighbours, the less the brighter or darker they already are.
fn sharpened(at: vec2<f32>, here: vec4<f32>) -> vec4<f32> {
    let step = frame.size.zw;
    let up = seen(at - vec2<f32>(0.0, step.y));
    let down = seen(at + vec2<f32>(0.0, step.y));
    let left = seen(at - vec2<f32>(step.x, 0.0));
    let right = seen(at + vec2<f32>(step.x, 0.0));
    let least = min(here, min(min(up, down), min(left, right))).rgb;
    let most = max(here, max(max(up, down), max(left, right))).rgb;
    let room = sqrt(saturate(min(least, 1.0 - most) / max(most, vec3<f32>(1e-4))));
    let weight = -0.2 * SHARPENING * room;
    let around = (up + down + left + right).rgb;
    let sharp = (around * weight + here.rgb) / (1.0 + 4.0 * weight);
    return vec4<f32>(clamp(sharp, vec3<f32>(0.0), vec3<f32>(max(here.a, 0.0))), here.a);
}

fn hash(at: vec2<f32>) -> f32 {
    var seed = fract(at.xyx * 0.1031);
    seed += dot(seed, seed.yzx + 33.33);
    return fract((seed.x + seed.y) * seed.z);
}

fn light_of(color: vec3<f32>) -> f32 {
    return dot(color, vec3<f32>(0.2126, 0.7152, 0.0722));
}

// A film's colors: a little more contrast and color, shadows cooler and lights warmer.
fn graded(color: vec3<f32>) -> vec3<f32> {
    // (Near to how bright it looks: a square root for the eye's own curve.)
    var c = sqrt(saturate(color));
    c = mix(c, c * c * (3.0 - 2.0 * c), 0.30);
    let light = light_of(c);
    c = mix(vec3<f32>(light), c, 1.10);
    let cool = vec3<f32>(0.95, 0.99, 1.05);
    let warm = vec3<f32>(1.04, 1.01, 0.95);
    c = max(c * mix(cool, warm, smoothstep(0.10, 0.75, light)), vec3<f32>(0.0));
    return c * c;
}

@fragment
fn fs_finish(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let at = position.xy * frame.size.zw;
    var color = seen(at);
    if (SHARPENING > 0.0) {
        color = sharpened(at, color);
    }
    if (!whole()) {
        return color;
    }

    if (DEPTH_OF_FIELD || MOTION_BLUR) {
        // Both reach in pixels: how far around, and along which way.
        var around = 0.0;
        if (DEPTH_OF_FIELD) {
            let off = smoothstep(IN_FOCUS, 0.5, abs(at.y - 0.5));
            around = off * OUT_OF_FOCUS * frame.size.y;
        }
        var way = vec2<f32>(0.0);
        if (MOTION_BLUR) {
            let was = frame.since.xy * at.x + frame.since.zw * at.y + frame.moved.xy;
            way = (at - was) * frame.size.xy * SHUTTER;
            way *= min(1.0, LONGEST * frame.size.y / max(length(way), 1e-3));
        }
        let reach = max(around, length(way) * 0.5);
        // Under half a pixel there is nothing to blur.
        if (reach > 0.5) {
            var sum = vec4<f32>(0.0);
            for (var index = 0u; index < SAMPLES; index++) {
                let share = (f32(index) + 0.5) / f32(SAMPLES);
                let angle = f32(index) * TURN;
                let off = vec2<f32>(cos(angle), sin(angle)) * sqrt(share) * around;
                let along = way * (fract(f32(index) * 0.618034 + 0.5) - 0.5);
                sum += seen(at + (off + along) * frame.size.zw);
            }
            color = mix(color, sum / f32(SAMPLES), saturate(reach * 2.0 - 1.0));
        }
    }

    var rgb = color.rgb;
    if (BLOOM > 0.0) {
        rgb += textureSampleLevel(glow, picture_sampler, at, 0.0).rgb * BLOOM;
    }
    if (GRADING) {
        // As it looks itself, not as it is mixed over what is behind.
        let cover = max(color.a, 1e-4);
        rgb = graded(rgb / cover) * cover;
    }
    if (VIGNETTE) {
        rgb *= 1.0 - 0.5 * smoothstep(0.35, 1.0, length((at - 0.5) * 1.3));
    }
    if (FILM_GRAIN) {
        // New grains 24 times a second, as film runs; black stays black.
        let shot = fract(floor(frame.moved.z * 24.0) * 0.173) * 289.0;
        rgb *= 1.0 + (hash(position.xy + shot) - 0.5) * 0.20;
    }
    return vec4<f32>(rgb, color.a);
}

// The glow: what shines of the picture, into one half as large; that into ever smaller ones,
// and all of them back up, each added to the next larger one. The smaller, the wider it
// blurs. Here `picture` is the one that is read.

// Four samples, each between four pixels: all of a square of 4×4.
fn boxed(at: vec2<f32>, step: vec2<f32>) -> vec3<f32> {
    return 0.25 * (textureSampleLevel(picture, picture_sampler, at + step * vec2<f32>(-1.0, -1.0), 0.0).rgb
        + textureSampleLevel(picture, picture_sampler, at + step * vec2<f32>(1.0, -1.0), 0.0).rgb
        + textureSampleLevel(picture, picture_sampler, at + step * vec2<f32>(-1.0, 1.0), 0.0).rgb
        + textureSampleLevel(picture, picture_sampler, at + step * vec2<f32>(1.0, 1.0), 0.0).rgb);
}

@fragment
fn fs_bright(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let step = 1.0 / vec2<f32>(textureDimensions(picture));
    let color = boxed(position.xy * 2.0 * step, step);
    let most = max(color.r, max(color.g, color.b));
    let least = min(color.r, min(color.g, color.b));
    let colored = (most - least) / max(most, 1e-4);
    let shines = smoothstep(SHINES.x, SHINES.y, most) * smoothstep(COLORED.x, COLORED.y, colored);
    return vec4<f32>(color * shines, 1.0);
}

@fragment
fn fs_smaller(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let step = 1.0 / vec2<f32>(textureDimensions(picture));
    return vec4<f32>(boxed(position.xy * 2.0 * step, step), 1.0);
}

@fragment
fn fs_larger(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let step = 1.0 / vec2<f32>(textureDimensions(picture));
    return vec4<f32>(boxed(position.xy * 0.5 * step, step * 0.75), 1.0);
}
