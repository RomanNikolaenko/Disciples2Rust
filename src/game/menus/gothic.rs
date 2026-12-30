//! The gothic pieces the hero's window, the cards of a squad, the panels and the battle's
//! orders are built of: blackened iron, gold, thorns, bone and dark stones
//! (`assets/ui/gothic`, drawn by `tools/ui`). (The frame of a battle's window is a picture
//! of its own: see [`crate::game::world::battle_frame`].)
//!
//! A piece's own places (where a portrait shows through a frame, where a stone is set)
//! are reference pixels of its picture, as `tools/ui/gothic.py` draws it. Frames light
//! up along their silver line through the same glow mask the stone buttons use.

use std::path::Path;

use crate::engine::animation::{Easing, Tween};
use crate::engine::assets::{self, MaskImage, RgbaImage};
use crate::engine::render::ui_renderer::{
    LabelId, Sprite, SpriteMaterial, SpriteShape, TextFont, TextStyle, TextureSetId, UiFrame,
    UiRenderer,
};
use crate::engine::ui::geometry::{NineSlice, NineSliceLayout, Rect, cover_uv};
use crate::engine::ui::hit::{HitShape, HitTarget};

use super::widgets::{
    BUTTON_GLOW_COLOR, FULL_UV, HOVER_IN, HOVER_OUT, PRESS_DURATION, UiKit, load_color, palette,
    push_flat, push_image, push_label,
};

/// A fighter's card (its picture's reference size).
pub const CARD: [f32; 2] = [128.0, 184.0];
/// The shape every portrait is drawn in (width to height).
const PORTRAIT: [f32; 2] = [7.0, 8.0];
/// ... and that of a large creature's wide card.
const WIDE_PORTRAIT: [f32; 2] = [7.0, 4.0];
/// In a card: how far its window's sides, top and foot are from its top left corner, and
/// the health's socket's top and foot.
const CARD_SIDE: f32 = 6.0;
const CARD_WINDOW: [f32; 2] = [6.0, 151.0];
const CARD_SOCKET: [f32; 2] = [156.0, 179.0];
/// The square frame of a portrait: its side; how far from its middle the portrait reaches
/// and its eight stones stand, at the corners and between them; a stone's side.
const FRAME: f32 = 300.0;
const FRAME_FACE: f32 = 107.0;
const FRAME_STONES: f32 = 113.0;
const FRAME_STONE: f32 = 37.0;

const CREST: [f32; 2] = [260.0, 130.0];
const CREST_FOOT: [f32; 2] = [130.0, 96.0];

/// A panel's picture (reference px a side), its corners, and the clear rim round it that
/// its thorns reach into.
const PANEL: f32 = 420.0;
const PANEL_CORNER: f32 = 128.0;
pub const PANEL_RIM: f32 = 16.0;

/// The hero's window; the clear opening in it where the hero stands, and the picture of
/// the chamber behind that, whose edges the frame covers.
pub const HERO: [f32; 2] = [1400.0, 1040.0];
pub const HERO_STAGE: Rect = Rect::new(790.0, 40.0, 572.0, 794.0);
pub const CHAMBER: Rect = Rect::new(784.0, 34.0, 584.0, 806.0);

/// The scroll that tells of a fighter (see [`crate::game::world::fighter_window`]).
pub const SCROLL: [f32; 2] = [1120.0, 980.0];

/// The orders' and the skills' pictures: how many to a row, and rows.
const ORDERS: [usize; 2] = [3, 2];
const SKILLS: [usize; 2] = [4, 2];
/// Those of what a hero may use up in battle: four potions, then three scrolls.
const SUPPLIES: [usize; 2] = [4, 2];
/// Those of what a hero may wear: two weapons, two armors, four amulets.
const WORN: [usize; 2] = [4, 2];
/// Those of what goes to each round place a hero wears things in.
const SIGNS: [usize; 2] = [5, 2];
/// What a supply that cannot be used now is darkened by: less than a disabled button, for
/// it to be known still.
const SUPPLY_WAITS: [f32; 4] = [0.55, 0.54, 0.52, 1.0];

/// Light round a lit frame: how far it reaches (reference px) and its picture's side.
const HALO: f32 = 22.0;
const HALO_SIDE: u32 = 96;
const HALO_ALPHA: f32 = 0.55;
/// The side of the pictures of light made here (px).
const SPOT_SIDE: u32 = 128;

/// What shows behind a window nobody stands in, and in an empty socket.
const VOID: [u8; 4] = [7, 7, 9, 255];
pub const SOCKET: [u8; 4] = [12, 11, 13, 255];
/// An empty place's frame and a fallen fighter's, darkened (linear).
const EMPTY_TINT: [f32; 4] = [0.42, 0.42, 0.44, 1.0];
const FALLEN_TINT: [f32; 4] = [0.30, 0.30, 0.32, 1.0];
const DISABLED_TINT: [f32; 4] = [0.34, 0.33, 0.32, 1.0];

/// Pale silver, for captions; old gold, for names on iron; ink, for what stands on bone
/// and parchment, and its red.
pub const SILVER: [u8; 4] = [168, 172, 182, 255];
pub const GOLD: [u8; 4] = [226, 190, 128, 255];
pub const INK: [u8; 4] = [38, 29, 22, 255];
pub const INK_FAINT: [u8; 4] = [68, 52, 39, 255];
pub const INK_RED: [u8; 4] = [130, 24, 18, 255];
/// Whose a fighter is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Livery {
    Ours,
    Theirs,
}

impl Livery {
    /// Its health's color.
    pub fn health(self) -> [u8; 4] {
        match self {
            Self::Ours => [70, 140, 66, 255],
            Self::Theirs => [168, 34, 30, 255],
        }
    }

    /// The light behind its portraits.
    fn backdrop(self) -> [u8; 4] {
        match self {
            Self::Ours => [44, 92, 66, 255],
            Self::Theirs => [140, 26, 20, 255],
        }
    }
}

pub struct GothicArt {
    card: TextureSetId,
    card_wide: TextureSetId,
    stone: TextureSetId,
    portrait: TextureSetId,
    /// What a name is changed with.
    pub quill: TextureSetId,
    panel: TextureSetId,
    panel_size: [f32; 2],
    crest: TextureSetId,
    orders: TextureSetId,
    skills: TextureSetId,
    supplies: TextureSetId,
    worn: TextureSetId,
    signs: TextureSetId,
    pub hero: TextureSetId,
    pub chamber: TextureSetId,
    pub scroll: TextureSetId,
    /// The portrait of whoever has none, and that cut round.
    pub nobody: TextureSetId,
    nobody_round: TextureSetId,
    halo: TextureSetId,
    /// Light fading outwards from a spot: glows, shadows, mist and embers.
    pub spot: TextureSetId,
    /// What a portrait stands before, brightest behind its head; and that cut round.
    backdrop: TextureSetId,
    backdrop_round: TextureSetId,
}

impl GothicArt {
    /// `upload` puts a picture with its glow mask on the GPU.
    pub fn load(
        mut upload: impl FnMut(&str, &RgbaImage, Option<&MaskImage>) -> TextureSetId,
        ui_dir: &Path,
    ) -> Self {
        let dir = ui_dir.join("gothic");
        // A missing piece leaves dark iron in its place.
        let picture =
            |name: &str| load_color(&dir.join(format!("{name}.webp")), [1, 1], [22, 22, 26, 255]);
        let mask = |name: &str| {
            assets::load_mask(&dir.join(format!("{name}_glow.webp")))
                .inspect_err(|error| tracing::error!("{error}; no light for this piece"))
                .ok()
        };
        let panel = picture("panel");
        let nobody = picture("nobody");
        let backdrop = backdrop_image();
        let mut plain = |name: &str| upload(&format!("gothic {name}"), &picture(name), None);
        Self {
            stone: plain("gem"),
            portrait: plain("portrait"),
            quill: plain("quill"),
            crest: plain("crest"),
            skills: plain("skills"),
            supplies: plain("supplies"),
            worn: plain("worn"),
            signs: plain("signs"),
            hero: plain("hero"),
            chamber: plain("chamber"),
            scroll: plain("scroll"),
            card: upload("gothic card", &picture("card"), mask("card").as_ref()),
            card_wide: upload(
                "gothic wide card",
                &picture("card_wide"),
                mask("card_wide").as_ref(),
            ),
            orders: upload("gothic orders", &picture("orders"), mask("orders").as_ref()),
            panel: upload("gothic panel", &panel, None),
            panel_size: [panel.width as f32, panel.height as f32],
            nobody_round: upload("gothic nobody, round", &cut_round(&nobody), None),
            nobody: upload("gothic nobody", &nobody, None),
            halo: upload("gothic halo", &halo_image(), None),
            spot: upload("gothic spot", &spot_image(), None),
            backdrop_round: upload("gothic backdrop, round", &cut_round(&backdrop), None),
            backdrop: upload("gothic backdrop", &backdrop, None),
        }
    }
}

/// A round picture of the upper part of `image` (its whole width, or height), for the
/// round frames.
pub fn cut_round(image: &RgbaImage) -> RgbaImage {
    let side = image.width.min(image.height);
    let left = (image.width - side) / 2;
    let radius = side as f32 / 2.0;
    let mut pixels = Vec::with_capacity((side * side * 4) as usize);
    for y in 0..side {
        for x in 0..side {
            let at = ((y * image.width + left + x) * 4) as usize;
            let mut pixel = [0; 4];
            if let Some(found) = image.pixels.get(at..at + 4) {
                pixel.copy_from_slice(found);
            }
            let [across, down] = [x, y].map(|at| at as f32 + 0.5 - radius);
            let inside = (radius - across.hypot(down)).clamp(0.0, 1.0);
            pixel[3] = (f32::from(pixel[3]) * inside).round() as u8;
            pixels.extend_from_slice(&pixel);
        }
    }
    RgbaImage {
        width: side,
        height: side,
        pixels,
    }
}

/// A square picture `side` pixels a side, each pixel made of how far it is from the
/// middle: 0 there, 1 at the middle of an edge.
fn radial_image(side: u32, pixel: impl Fn(f32) -> [u8; 4]) -> RgbaImage {
    let half = side as f32 / 2.0;
    let mut pixels = Vec::with_capacity((side * side * 4) as usize);
    for y in 0..side {
        for x in 0..side {
            let [across, down] = [x, y].map(|at| (at as f32 + 0.5) / half - 1.0);
            pixels.extend_from_slice(&pixel(across.hypot(down)));
        }
    }
    RgbaImage {
        width: side,
        height: side,
        pixels,
    }
}

/// White, fading outwards smoothly to nothing.
fn spot_image() -> RgbaImage {
    radial_image(SPOT_SIDE, |away| {
        let left = (1.0 - away).clamp(0.0, 1.0);
        let alpha = left * left * (3.0 - 2.0 * left);
        [255, 255, 255, (alpha * 255.0).round() as u8]
    })
}

/// White in the middle, going down to a dark gray in the corners.
fn backdrop_image() -> RgbaImage {
    radial_image(SPOT_SIDE, |away| {
        let left = (1.0 - away / 1.35).clamp(0.0, 1.0);
        let light = (30.0 + 225.0 * left.powf(1.3)).round() as u8;
        [light, light, light, 255]
    })
}

/// White light round a rectangle [`HALO`] inside the picture's edges, fading outwards;
/// none on the rectangle itself.
fn halo_image() -> RgbaImage {
    let side = HALO_SIDE as f32;
    // The rectangle it surrounds: half the picture's side at the texture's own scale.
    let half = side / 4.0;
    let reach = side / 4.0;
    let mut pixels = Vec::with_capacity((HALO_SIDE * HALO_SIDE * 4) as usize);
    for y in 0..HALO_SIDE {
        for x in 0..HALO_SIDE {
            let outside = |at: u32| ((at as f32 + 0.5 - side / 2.0).abs() - half).max(0.0);
            let away = outside(x).hypot(outside(y)) / reach;
            let alpha = if away > 0.0 {
                (1.0 - away).max(0.0).powi(2)
            } else {
                0.0
            };
            pixels.extend_from_slice(&[255, 255, 255, (alpha * 255.0).round() as u8]);
        }
    }
    RgbaImage {
        width: HALO_SIDE,
        height: HALO_SIDE,
        pixels,
    }
}

/// A frame lit along its silver line in `color` (sRGB).
fn lit(color: [u8; 4]) -> SpriteMaterial {
    let [r, g, b, _] = SpriteMaterial::tinted(color).tint;
    SpriteMaterial {
        hover_amount: 1.0,
        glow_color: [r, g, b],
        glow_intensity: 1.0,
        ..SpriteMaterial::PLAIN
    }
}

/// Light of `color` round `rect`, `scale` pixels to a reference one.
pub fn push_halo(frame: &mut UiFrame, art: &GothicArt, rect: Rect, scale: f32, color: [u8; 4]) {
    let reach = HALO * scale;
    let around = grown(rect, reach);
    let border = HALO_SIDE as f32 / 4.0;
    let mut color = color;
    color[3] = (f32::from(color[3]) * HALO_ALPHA).round() as u8;
    frame.group_sprites.push(Sprite {
        textures: art.halo,
        shape: SpriteShape::NineSlice(NineSliceLayout::with_border_scale(
            around,
            [HALO_SIDE as f32; 2],
            NineSlice {
                left: border,
                right: border,
                top: border,
                bottom: border,
            },
            reach / border,
        )),
        material: SpriteMaterial::tinted(color),
    });
}

/// `rect` with `by` more on every side.
pub fn grown(rect: Rect, by: f32) -> Rect {
    Rect::new(
        rect.x - by,
        rect.y - by,
        rect.w + 2.0 * by,
        rect.h + 2.0 * by,
    )
}

/// `place` (reference px of a piece) on the piece drawn at `rect`, `k` pixels to each.
fn on(rect: Rect, k: f32, place: Rect) -> Rect {
    Rect::new(
        (rect.x + place.x * k).round(),
        (rect.y + place.y * k).round(),
        (place.w * k).round(),
        (place.h * k).round(),
    )
}

/// A fighter's picture (7 to 8), and that of a large creature's wide card (7 to 4), if it
/// has one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Portrait {
    pub picture: TextureSetId,
    pub wide: Option<TextureSetId>,
}

/// What a card shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Face {
    /// A place nobody stands in.
    Empty,
    /// A fighter, with its portrait if its kind has one.
    Fighter {
        portrait: Option<Portrait>,
        /// Whether it has fallen, and how much of its health is left (0..1).
        fallen: bool,
        health: f32,
    },
}

/// The places of a card drawn at `rect` for texts: the window's lower edge (a band
/// `band` reference px high), and the health's number.
pub fn card_band(rect: Rect, band: f32) -> Rect {
    let k = rect.h / CARD[1];
    let wide = rect.w / k - 2.0 * CARD_SIDE;
    on(
        rect,
        k,
        Rect::new(CARD_SIDE, CARD_WINDOW[1] - band, wide, band),
    )
}

fn card_socket(rect: Rect) -> Rect {
    let k = rect.h / CARD[1];
    let [top, foot] = CARD_SOCKET;
    let wide = rect.w / k - 2.0 * CARD_SIDE;
    on(rect, k, Rect::new(CARD_SIDE, top, wide, foot - top))
}

/// A card at `rect` (`large`: a large creature's wide one): the face in its window, the
/// frame, lit in `light` if given, and the health in its socket.
pub fn push_card(
    frame: &mut UiFrame,
    kit: &UiKit,
    rect: Rect,
    large: bool,
    face: Face,
    light: Option<[u8; 4]>,
) {
    let art = &kit.gothic;
    let k = rect.h / CARD[1];
    if let Some(color) = light {
        push_halo(frame, art, rect, k, color);
    }
    // A pixel more than the holes, so that no line of what is behind shows at their
    // edges.
    let [top, foot] = CARD_WINDOW;
    let wide = rect.w / k - 2.0 * CARD_SIDE;
    let window = on(rect, k, Rect::new(CARD_SIDE, top, wide, foot - top));
    let socket = grown(card_socket(rect), 1.0);
    let mut material = light.map_or(SpriteMaterial::PLAIN, lit);
    match face {
        Face::Empty => {
            push_flat(&mut frame.group_sprites, kit, grown(window, 1.0), VOID);
            push_flat(&mut frame.group_sprites, kit, socket, VOID);
            material.tint = EMPTY_TINT;
        }
        Face::Fighter {
            portrait,
            fallen,
            health,
        } => {
            let window = grown(window, 1.0);
            push_portrait(frame, art, window, portrait, Livery::Ours, fallen);
            if fallen {
                material.tint = FALLEN_TINT;
            }
            push_health(frame, kit, socket, health);
        }
    }
    push_image(
        &mut frame.group_sprites,
        if large { art.card_wide } else { art.card },
        rect,
        FULL_UV,
        material,
    );
}

/// A portrait (or nobody's) before its side's light, filling `rect`: cut to its shape; in a
/// large creature's wide one its wide picture, or the other whole in the middle. A fallen
/// one's is gray, its light out.
pub fn push_portrait(
    frame: &mut UiFrame,
    art: &GothicArt,
    rect: Rect,
    portrait: Option<Portrait>,
    livery: Livery,
    fallen: bool,
) {
    let light = livery.backdrop();
    push_backdrop(frame, art.backdrop, rect, light, fallen);
    let across = (rect.h * PORTRAIT[0] / PORTRAIT[1]).round();
    let is_wide = rect.w > 1.5 * across;
    let whole = portrait.map_or(art.nobody, |portrait| portrait.picture);
    let (texture, shape, place) = match portrait.and_then(|portrait| portrait.wide) {
        Some(wide) if is_wide => (wide, WIDE_PORTRAIT, rect),
        _ if is_wide => {
            let left = (rect.x + (rect.w - across) / 2.0).round();
            let middle = Rect::new(left, rect.y, across, rect.h);
            (whole, PORTRAIT, middle)
        }
        _ => (whole, PORTRAIT, rect),
    };
    push_image(
        &mut frame.group_sprites,
        texture,
        place,
        cover_uv(shape, [place.w, place.h]),
        shown(fallen),
    );
}

/// A round portrait (a picture [`cut_round`]; nobody's if there is none) filling `rect`,
/// before a light of `color`.
pub fn push_face(
    frame: &mut UiFrame,
    art: &GothicArt,
    rect: Rect,
    portrait: Option<TextureSetId>,
    color: [u8; 4],
    fallen: bool,
) {
    push_backdrop(frame, art.backdrop_round, rect, color, fallen);
    let portrait = portrait.unwrap_or(art.nobody_round);
    let sprites = &mut frame.group_sprites;
    push_image(sprites, portrait, rect, FULL_UV, shown(fallen));
}

/// The light of `color` a portrait stands before, filling `rect`; out for a fallen one's.
fn push_backdrop(
    frame: &mut UiFrame,
    texture: TextureSetId,
    rect: Rect,
    color: [u8; 4],
    fallen: bool,
) {
    let color = if fallen { [40, 40, 44, 255] } else { color };
    let material = SpriteMaterial::tinted(color);
    push_image(&mut frame.group_sprites, texture, rect, FULL_UV, material);
}

/// A portrait as it is, or a `fallen` one's: gray.
fn shown(fallen: bool) -> SpriteMaterial {
    SpriteMaterial {
        disabled_amount: if fallen { 1.0 } else { 0.0 },
        ..SpriteMaterial::PLAIN
    }
}

/// A card's health filling its socket at `rect`, `share` (0..1) of it left.
fn push_health(frame: &mut UiFrame, kit: &UiKit, rect: Rect, share: f32) {
    let sprites = &mut frame.group_sprites;
    push_flat(sprites, kit, rect, SOCKET);
    let bar = Rect {
        w: (rect.w * share.clamp(0.0, 1.0)).round(),
        ..rect
    };
    if bar.w > 0.0 {
        push_flat(sprites, kit, bar, Livery::Ours.health());
        let shine = Rect {
            h: (bar.h / 7.0).round().max(1.0),
            ..bar
        };
        push_flat(sprites, kit, shine, [255, 255, 255, 60]);
        let third = (bar.h / 3.0).round();
        let foot = Rect::new(bar.x, bar.y + bar.h - third, bar.w, third);
        push_flat(sprites, kit, foot, [0, 0, 0, 80]);
    }
}

/// A card's health in numbers.
pub fn push_card_health(frame: &mut UiFrame, label: LabelId, rect: Rect) {
    let size = (17.0 * rect.h / CARD[1]).round();
    push_label(frame, label, card_socket(rect), size, palette::TEXT, true);
}

/// A picture at `rect`.
pub fn push_piece(frame: &mut UiFrame, texture: TextureSetId, rect: Rect) {
    let sprites = &mut frame.group_sprites;
    push_image(sprites, texture, rect, FULL_UV, SpriteMaterial::PLAIN);
}

/// A square frame filling `rect` with the `portrait` of one of `livery` in it (see
/// [`push_portrait`]), stones set in it.
pub fn push_framed(
    frame: &mut UiFrame,
    art: &GothicArt,
    rect: Rect,
    portrait: Option<Portrait>,
    livery: Livery,
    fallen: bool,
) {
    let k = rect.h / FRAME;
    let [x, y] = [rect.x + rect.w / 2.0, rect.y + rect.h / 2.0];
    // The square that reaches `r` px from (`x`, `y`).
    let about = |x: f32, y: f32, r: f32| Rect::new(x - r, y - r, 2.0 * r, 2.0 * r);
    push_portrait(
        frame,
        art,
        about(x, y, FRAME_FACE * k),
        portrait,
        livery,
        fallen,
    );
    push_piece(frame, art.portrait, rect);
    for (across, down) in [-1.0, 0.0, 1.0]
        .into_iter()
        .flat_map(|across| [-1.0, 0.0, 1.0].map(|down| (across, down)))
        .filter(|&at| at != (0.0, 0.0))
    {
        let away = FRAME_STONES * k;
        let stone = about(x + across * away, y + down * away, FRAME_STONE * k / 2.0);
        push_piece(frame, art.stone, stone);
    }
}

/// A glow of `color` filling `rect`, brightest in the middle.
pub fn push_spot(sprites: &mut Vec<Sprite>, art: &GothicArt, rect: Rect, color: [u8; 4]) {
    push_image(
        sprites,
        art.spot,
        rect,
        FULL_UV,
        SpriteMaterial::tinted(color),
    );
}

/// The picture of a skill (its place among the skills') at `rect`.
pub fn push_skill(frame: &mut UiFrame, art: &GothicArt, rect: Rect, icon: usize) {
    push_image(
        &mut frame.group_sprites,
        art.skills,
        rect,
        cell_uv(icon, SKILLS),
        SpriteMaterial::PLAIN,
    );
}

/// The picture of a potion or a scroll (its place among the supplies') at `rect`;
/// gray unless it is `usable` now.
pub fn push_supply(
    sprites: &mut Vec<Sprite>,
    art: &GothicArt,
    rect: Rect,
    icon: usize,
    usable: bool,
) {
    push_image(
        sprites,
        art.supplies,
        rect,
        cell_uv(icon, SUPPLIES),
        SpriteMaterial {
            tint: if usable { [1.0; 4] } else { SUPPLY_WAITS },
            disabled_amount: if usable { 0.0 } else { 0.6 },
            ..SpriteMaterial::PLAIN
        },
    );
}

/// An item's picture: its place among those to wear, or among the potions and scrolls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picture {
    Worn(usize),
    Supply(usize),
}

/// The picture of an item at `rect`.
pub fn push_picture(sprites: &mut Vec<Sprite>, art: &GothicArt, rect: Rect, picture: Picture) {
    match picture {
        Picture::Worn(icon) => {
            let uv = cell_uv(icon, WORN);
            push_image(sprites, art.worn, rect, uv, SpriteMaterial::PLAIN);
        }
        Picture::Supply(icon) => push_supply(sprites, art, rect, icon, true),
    }
}

/// The sign of what goes to a round place, at `rect`: a banner, a ring, a helmet, a sword,
/// a cloak, a cuirass, trousers, boots, a hand and a glove.
pub fn push_sign(sprites: &mut Vec<Sprite>, art: &GothicArt, rect: Rect, sign: usize) {
    let uv = cell_uv(sign, SIGNS);
    push_image(sprites, art.signs, rect, uv, SpriteMaterial::PLAIN);
}

/// A label in the font of these windows.
pub fn label(renderer: &mut UiRenderer, text: &str, style: TextStyle) -> LabelId {
    renderer.create_label_in(TextFont::Serif, text, style)
}

/// How wide `text` is in such a label, in bold at `size` (px).
pub fn text_width(renderer: &mut UiRenderer, text: &str, size: f32) -> f32 {
    renderer.text_width(TextFont::Serif, text, true, size)
}

/// `size` (px), or less if `text` in bold would not fit `width` px at it: labels do not
/// shrink on their own.
pub fn fitted(size: f32, text: &str, width: f32) -> f32 {
    /// A bold letter's width, a share of the text's size, on the wide side.
    const LETTER: f32 = 0.56;
    let letters = text.chars().count().max(1) as f32;
    size.min((width / (letters * LETTER)).floor()).max(1.0)
}

/// A slate panel whose edge runs along `rect`'s, `border` (reference px to one of its
/// picture's) thick; its thorns reach a little past it.
pub fn push_panel(frame: &mut UiFrame, art: &GothicArt, rect: Rect, scale: f32, border: f32) {
    let corner = PANEL_CORNER * art.panel_size[1] / PANEL;
    frame.group_sprites.push(Sprite {
        textures: art.panel,
        shape: SpriteShape::NineSlice(NineSliceLayout::with_border_scale(
            grown(rect, PANEL_RIM * border * scale),
            art.panel_size,
            NineSlice {
                left: corner,
                right: corner,
                top: corner,
                bottom: corner,
            },
            border * scale * PANEL / art.panel_size[1],
        )),
        material: SpriteMaterial::PLAIN,
    });
}

/// The thorns over the middle of an upper edge, their foot at (`x`, `y`) px.
pub fn push_crest(frame: &mut UiFrame, art: &GothicArt, x: f32, y: f32, scale: f32) {
    push_image(
        &mut frame.group_sprites,
        art.crest,
        Rect::new(
            (x - CREST_FOOT[0] * scale).round(),
            (y - CREST_FOOT[1] * scale).round(),
            (CREST[0] * scale).round(),
            (CREST[1] * scale).round(),
        ),
        FULL_UV,
        SpriteMaterial::PLAIN,
    );
}

/// A round medal of bone with a picture of its order. The picture and the rim light up
/// on hover, as the stone buttons' crystals do.
pub struct RoundButton {
    /// Its picture's place among the orders'.
    icon: usize,
    rect: Rect,
    pub enabled: bool,
    hover: Tween,
    press: Tween,
}

impl RoundButton {
    pub fn new(icon: usize) -> Self {
        Self {
            icon,
            rect: Rect::new(0.0, 0.0, 0.0, 0.0),
            enabled: true,
            hover: Tween::new(0.0),
            press: Tween::new(0.0),
        }
    }

    /// The button's square, in physical pixels.
    pub fn place(&mut self, rect: Rect) {
        self.rect = rect;
    }

    pub fn hit_target(&self, id: usize) -> HitTarget<'static> {
        HitTarget {
            id,
            shape: HitShape::Ellipse(self.rect),
            interactive: self.enabled,
        }
    }

    pub fn animate(&mut self, hovered: bool, pressed: bool, dt: f32) {
        let hovered = hovered && self.enabled;
        if hovered {
            self.hover.animate_to(1.0, HOVER_IN, Easing::EaseOutCubic);
        } else {
            self.hover.animate_to(0.0, HOVER_OUT, Easing::EaseOutCubic);
        }
        let press = if pressed && hovered { 1.0 } else { 0.0 };
        self.press.animate_to(press, PRESS_DURATION, Easing::Linear);
        self.hover.update(dt);
        self.press.update(dt);
    }

    pub fn reset_animation(&mut self) {
        self.hover.set(0.0);
        self.press.set(0.0);
    }

    pub fn draw(&self, frame: &mut UiFrame, art: &GothicArt) {
        push_image(
            &mut frame.group_sprites,
            art.orders,
            self.rect,
            cell_uv(self.icon, ORDERS),
            SpriteMaterial {
                hover_amount: self.hover.value(),
                press_amount: self.press.value(),
                glow_color: BUTTON_GLOW_COLOR,
                glow_intensity: 1.0,
                tint: if self.enabled {
                    [1.0; 4]
                } else {
                    DISABLED_TINT
                },
                disabled_amount: if self.enabled { 0.0 } else { 0.6 },
                ..SpriteMaterial::PLAIN
            },
        );
    }
}

/// A picture's place (normalized) among those set out in `grid` (to a row, rows).
fn cell_uv(index: usize, grid: [usize; 2]) -> Rect {
    let [columns, rows] = grid;
    let index = index % (columns * rows);
    let (w, h) = (1.0 / columns as f32, 1.0 / rows as f32);
    Rect::new(
        (index % columns) as f32 * w,
        (index / columns) as f32 * h,
        w,
        h,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(name: &str) -> RgbaImage {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/ui/gothic");
        assets::load_rgba(&dir.join(format!("{name}.webp"))).unwrap()
    }

    /// A large creature's card is as wide as two and the gap between them.
    const CARD_WIDE: f32 = 268.0;

    #[test]
    fn every_piece_is_there_in_its_own_shape() {
        let sizes = [
            ("card", CARD),
            ("card_wide", [CARD_WIDE, CARD[1]]),
            ("gem", [48.0, 48.0]),
            ("portrait", [FRAME, FRAME]),
            ("quill", [96.0, 96.0]),
            ("panel", [PANEL, PANEL]),
            ("crest", CREST),
            ("scroll", SCROLL),
            ("orders", [300.0, 200.0]),
            ("skills", [320.0, 160.0]),
            ("supplies", [400.0, 200.0]),
            ("worn", [400.0, 200.0]),
            ("signs", [500.0, 200.0]),
            ("hero", HERO),
            ("chamber", [CHAMBER.w, CHAMBER.h]),
            ("nobody", [210.0, 240.0]),
        ];
        for (name, [w, h]) in sizes {
            let image = piece(name);
            let shape = image.width as f32 / image.height as f32;
            assert!((shape - w / h).abs() < 0.01, "{name}: {shape}");
        }
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/ui/gothic");
        for name in ["card", "card_wide", "orders"] {
            let image = piece(name);
            let mask = assets::load_mask(&dir.join(format!("{name}_glow.webp"))).unwrap();
            assert_eq!([image.width, image.height], [mask.width, mask.height]);
            assert!(mask.pixels.iter().any(|&value| value > 214), "{name}");
        }
    }

    /// A piece's opacity at a place of its own (reference px).
    fn alpha(image: &RgbaImage, [w, h]: [f32; 2], x: f32, y: f32) -> u8 {
        let column = (x / w * image.width as f32) as usize;
        let row = (y / h * image.height as f32) as usize;
        image.pixels[(row * image.width as usize + column) * 4 + 3]
    }

    #[test]
    fn what_is_behind_a_frame_shows_through_its_openings_only() {
        for (name, w) in [("card", CARD[0]), ("card_wide", CARD_WIDE)] {
            let image = piece(name);
            let size = [w, CARD[1]];
            let [top, foot] = CARD_WINDOW;
            let [socket, bottom] = CARD_SOCKET;
            let middle = w / 2.0;
            for (y, clear) in [
                (2.0, false),
                ((top + foot) / 2.0, true),
                ((foot + socket) / 2.0, false),
                ((socket + bottom) / 2.0, true),
                (CARD[1] - 2.0, false),
            ] {
                let found = alpha(&image, size, middle, y);
                assert_eq!(found == 0, clear, "{name} at {y}: {found}");
            }
            for x in [2.0, w - 2.0] {
                assert!(alpha(&image, size, x, 80.0) > 250, "{name}'s sides");
            }
        }
        // The square frame: clear within but for the thorns that curl into it, its band over
        // the portrait's edge.
        let image = piece("portrait");
        let middle = FRAME / 2.0;
        for (r, clear) in [(0.0, true), (70.0, true), (FRAME_FACE, false)] {
            let found = alpha(&image, [FRAME, FRAME], middle + r, middle + 30.0);
            assert_eq!(found == 0, clear, "{r} px from the middle: {found}");
        }
        // The hero's window: the stage is clear and lies whole over the chamber.
        let image = piece("hero");
        let Rect { x, y, w, h } = HERO_STAGE;
        assert_eq!(alpha(&image, HERO, x + w / 2.0, y + h / 2.0), 0);
        assert_eq!(alpha(&image, HERO, x + w / 2.0, y + h - 30.0), 0);
        assert!(CHAMBER.x < x && CHAMBER.y < y);
        assert!(CHAMBER.x + CHAMBER.w > x + w && CHAMBER.y + CHAMBER.h > y + h);
        for (at_x, at_y) in [(x - 6.0, y + h / 2.0), (x + w + 5.0, y + h / 2.0)] {
            assert!(alpha(&image, HERO, at_x, at_y) > 250, "the frame at {at_x}");
        }
        // No window may be seen through: the chamber behind the stage is solid all over.
        let chamber = piece("chamber");
        assert!(chamber.pixels.iter().skip(3).step_by(4).all(|&a| a == 255));
    }

    #[test]
    fn each_order_skill_and_item_has_its_own_picture() {
        for (grid, count) in [(ORDERS, 6), (SKILLS, 8), (WORN, 8), (SUPPLIES, 7)] {
            let places: Vec<Rect> = (0..count).map(|index| cell_uv(index, grid)).collect();
            for (index, place) in places.iter().enumerate() {
                assert!(place.x + place.w <= 1.0 && place.y + place.h <= 1.0);
                assert!(!places[..index].contains(place));
            }
        }
    }

    #[test]
    fn a_round_picture_is_clear_past_its_circle() {
        let image = cut_round(&RgbaImage::solid(40, 60, [9, 9, 9, 255]));
        assert_eq!([image.width, image.height], [40, 40]);
        let alpha = |x: u32, y: u32| image.pixels[((y * 40 + x) * 4 + 3) as usize];
        assert_eq!((alpha(20, 20), alpha(20, 1), alpha(0, 0)), (255, 255, 0));
        assert_eq!(alpha(39, 39), 0);
    }

    #[test]
    fn a_spot_fades_from_its_middle_to_nothing() {
        let image = spot_image();
        let alpha = |x: u32| image.pixels[((SPOT_SIDE / 2 * SPOT_SIDE + x) * 4 + 3) as usize];
        assert!(alpha(SPOT_SIDE / 2) > 250);
        assert!(alpha(SPOT_SIDE / 4) < 200 && alpha(SPOT_SIDE / 4) > 60);
        assert!(alpha(0) < 3);
    }

    #[test]
    fn the_halo_is_round_what_it_lights_and_gone_at_its_edges() {
        let image = halo_image();
        let alpha = |x: u32, y: u32| image.pixels[((y * HALO_SIDE + x) * 4 + 3) as usize];
        assert_eq!(alpha(HALO_SIDE / 2, HALO_SIDE / 2), 0, "not over it");
        assert!(alpha(HALO_SIDE / 4 - 1, HALO_SIDE / 2) > 200);
        assert!(alpha(0, HALO_SIDE / 2) < 4);
        assert!(alpha(HALO_SIDE / 8, HALO_SIDE / 2) > 40);
    }

    #[test]
    fn a_long_name_shrinks_to_its_line() {
        assert_eq!(fitted(20.0, "Лицар", 200.0), 20.0);
        let long = fitted(20.0, "Чемпіон Кам'яного Дозору", 200.0);
        assert!(long < 20.0 && long > 10.0, "{long}");
        assert!(fitted(20.0, "", 0.0) >= 1.0);
    }
}
