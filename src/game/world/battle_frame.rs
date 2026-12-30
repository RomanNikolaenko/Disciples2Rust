//! The frame of a battle's window: iron posts at the screen's edges, a frame of cards in
//! each, a round frame for a face in either bottom corner, a plate of bone for its name
//! beside it, and the hub of the orders between them.
//!
//! All of it is one picture (`assets/ui/battle`), cut out of the owner's own mockup of the
//! window by `examples/cut_battle_window.rs`: openings are left in it for what is alive,
//! which is drawn first and seen through them. A row of cards is a piece of its own, since
//! a large creature takes the whole of one.
//!
//! Coordinates are reference pixels of the 1920x1080 layout. In a wider window the picture's
//! ends stay at the screen's edges and the hub in the middle: the plates between them
//! stretch. In a higher one it stands on the bottom edge, and the posts grow.

use std::path::Path;

use super::battle::Side;
use super::items;
use super::squad::{Cell, LANES, Line};
use crate::engine::assets::RgbaImage;
use crate::engine::render::ui_renderer::{SpriteMaterial, TextureSetId, UiFrame};
use crate::engine::ui::geometry::Rect;
use crate::game::menus::gothic::{self, Livery, Portrait};
use crate::game::menus::widgets::{self, FULL_UV, UiKit, load_color, push_flat, push_image};

/// The picture's size.
const SIZE: [f32; 2] = [1920.0, 1080.0];
/// The parts of the plates that stretch in a wider window (from, to).
const STRETCHED: [[f32; 2]; 2] = [[572.0, 622.0], [1368.0, 1435.0]];
/// The posts, by the left and the right edge, and how much of their top is stretched
/// upwards in a higher window.
const POSTS: [[f32; 2]; 2] = [[0.0, 29.0], [1891.0, 1920.0]];
const POST_TOP: f32 = 5.0;

/// The rows of cards: how far from the side (the player's, the enemy's), the top of each
/// lane's, and the size of one.
const ROW_ASIDE: [f32; 2] = [42.3, 40.9];
const ROW_TOPS: [f32; LANES] = [124.5, 317.4, 509.6];
const ROW: [f32; 2] = [273.4, 186.9];
/// The cards in a row: where each begins and how wide it is; a large creature's.
const CARDS: [[f32; 2]; 2] = [[1.3, 126.3], [146.4, 126.0]];
const LARGE_CARD: [f32; 2] = [1.3, 271.0];
/// On a card: its portrait's foot, the line of health's top and foot, the plate's top.
const PORTRAIT_FOOT: f32 = 154.5;
const LINE: [f32; 2] = [155.0, 163.0];
const PLATE_TOP: f32 = 164.0;

/// The faces in the corners: how far their middles are from the side (the player's, the
/// enemy's) and from the bottom, and their radius, a little under the frame.
const FACE_ASIDE: [f32; 2] = [169.7, 166.0];
const FACE_UP: f32 = 161.0;
const FACE: f32 = 129.0;
/// What a face in the corner stands before.
const FACE_BACKDROP: [u8; 4] = [128, 26, 18, 255];

/// Where the names begin on the plates: the player's from the left edge, the enemy's from
/// the middle of the screen; how wide they may be in the narrowest window; and their lines'
/// tops above the bottom edge and heights.
const NAME_FROM: [f32; 2] = [408.0, 199.0];
const NAME_WIDE: f32 = 340.0;
const NAME_LINES: [[f32; 2]; 2] = [[170.7, 34.0], [135.7, 28.0]];

/// The seats of the hub, from the top one against the clock: how far from the screen's
/// middle and from its bottom edge; a medal's side; how high the hub reaches.
pub const SEATS: [[f32; 2]; 4] = [[0.0, 161.5], [-69.4, 123.3], [0.0, 62.4], [69.0, 123.3]];
pub const MEDAL: f32 = 60.0;
pub const HUB_TOP: f32 = 217.0;

/// The sockets beside the player's face, for the potions and scrolls of its hero: how far
/// the middle of each is from the left and from the bottom edge; how wide one is. They are
/// a piece of their own, which lies there on the whole picture only while the face is a
/// hero's.
pub const SOCKETS: [[f32; 2]; items::SOCKETS] = [[339.0, 249.1], [401.8, 212.6]];
const SOCKET: f32 = 60.0;
const SOCKETS_PIECE: Rect = Rect::new(268.8, 779.2, 230.4, 144.0);

/// How thick the line round a lit card is.
const LIGHT_LINE: f32 = 3.0;

pub struct BattleArt {
    frame: TextureSetId,
    sockets: TextureSetId,
    /// The rows of cards, by whose they are: of two, and of a large creature.
    rows: [[TextureSetId; 2]; 2],
    /// A place nobody stands in.
    empty: TextureSetId,
}

impl BattleArt {
    /// `upload` puts a picture on the GPU.
    pub fn load(mut upload: impl FnMut(&str, &RgbaImage) -> TextureSetId, ui_dir: &Path) -> Self {
        let dir = ui_dir.join("battle");
        // A missing piece leaves the field and the cards to be seen without it.
        let mut piece = |name: &str| {
            let picture = load_color(&dir.join(format!("{name}.webp")), [1, 1], [0; 4]);
            upload(&format!("battle {name}"), &picture)
        };
        Self {
            frame: piece("frame"),
            sockets: piece("sockets"),
            rows: [
                [piece("row_ours"), piece("row_wide_ours")],
                [piece("row_theirs"), piece("row_wide_theirs")],
            ],
            empty: piece("empty"),
        }
    }
}

/// Where things lie in a window of this size (reference px).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layout {
    pub width: f32,
    pub height: f32,
}

impl Layout {
    /// The row of cards of `side`'s lane.
    fn row(&self, side: Side, lane: usize) -> Rect {
        let [w, h] = ROW;
        let x = match side {
            Side::Player => ROW_ASIDE[0],
            Side::Enemy => self.width - ROW_ASIDE[1] - w,
        };
        let top = ROW_TOPS[lane.min(LANES - 1)];
        Rect::new(x, self.height - SIZE[1] + top, w, h)
    }

    /// The card of a fighter at `cell` of `side`'s squad, front columns towards the
    /// middle; a large one spans its lane.
    pub fn card(&self, side: Side, cell: Cell, large: bool) -> Rect {
        let row = self.row(side, cell.lane);
        let [from, wide] = match (side, cell.line) {
            _ if large => LARGE_CARD,
            (Side::Player, Line::Back) | (Side::Enemy, Line::Front) => CARDS[0],
            (Side::Player, Line::Front) | (Side::Enemy, Line::Back) => CARDS[1],
        };
        Rect::new(row.x + from, row.y, wide, row.h)
    }

    /// The face in `side`'s corner.
    pub fn face(&self, side: Side) -> Rect {
        let [ours, theirs] = FACE_ASIDE;
        let x = match side {
            Side::Player => ours,
            Side::Enemy => self.width - theirs,
        };
        let y = self.height - FACE_UP;
        Rect::new(x - FACE, y - FACE, 2.0 * FACE, 2.0 * FACE)
    }

    /// The lines for the name and the health on the plate beside `side`'s face.
    pub fn name_lines(&self, side: Side) -> [Rect; 2] {
        let [ours, theirs] = NAME_FROM;
        let x = match side {
            Side::Player => ours,
            Side::Enemy => self.width / 2.0 + theirs,
        };
        NAME_LINES.map(|[up, high]| Rect::new(x, self.height - up, NAME_WIDE, high))
    }

    /// The socket at `index` beside the player's face.
    pub fn socket(&self, index: usize) -> Rect {
        let [x, up] = SOCKETS[index % SOCKETS.len()];
        let half = SOCKET / 2.0;
        Rect::new(x - half, self.height - up - half, SOCKET, SOCKET)
    }

    /// The medal in a seat of the hub, from the top one against the clock.
    pub fn medal(&self, seat: usize) -> Rect {
        let [x, up] = SEATS[seat % SEATS.len()];
        Rect::new(
            self.width / 2.0 + x - MEDAL / 2.0,
            self.height - up - MEDAL / 2.0,
            MEDAL,
            MEDAL,
        )
    }
}

/// The part of a card at `rect` (px, `scale` to a reference one) between two heights.
fn part(rect: Rect, scale: f32, top: f32, foot: f32) -> Rect {
    let [top, foot] = [top, foot].map(|y| (rect.y + y * scale).round());
    Rect::new(rect.x, top, rect.w, foot - top)
}

/// The portrait's part of a card.
pub fn portrait_of(rect: Rect, scale: f32) -> Rect {
    part(rect, scale, 0.0, PORTRAIT_FOOT)
}

/// The plate of bone at a card's foot, for the health's number.
pub fn plate_of(rect: Rect, scale: f32) -> Rect {
    part(rect, scale, PLATE_TOP, ROW[1])
}

/// Who is on a card.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Held {
    pub side: Side,
    pub cell: Cell,
    pub large: bool,
    pub portrait: Option<Portrait>,
    /// How much of its health is left (0..1); none: it has fallen.
    pub health: f32,
}

/// Everything of the window that does not write: the cards with who is on them, the
/// `faces` in the corners (each one's picture, cut round, and whether it has fallen), and
/// the frame over them, with the sockets if the player's face is a hero's (`supplied`).
/// `scale` pixels to a reference one.
#[allow(clippy::too_many_arguments)]
pub fn push(
    frame: &mut UiFrame,
    kit: &UiKit,
    art: &BattleArt,
    layout: Layout,
    scale: f32,
    held: &[Held],
    faces: [(Option<TextureSetId>, bool); 2],
    supplied: bool,
) {
    let at = |rect: Rect| widgets::scaled(scale, rect.x, rect.y, rect.w, rect.h);
    for one in held {
        let rect = at(layout.card(one.side, one.cell, one.large));
        push_held(frame, kit, rect, scale, one);
    }
    for (side, pieces) in [Side::Player, Side::Enemy].into_iter().zip(art.rows) {
        for lane in 0..LANES {
            let here: Vec<&Held> = (held.iter())
                .filter(|one| one.side == side && one.cell.lane == lane)
                .collect();
            let large = here.iter().any(|one| one.large);
            let row = at(layout.row(side, lane));
            push_plain(frame, pieces[usize::from(large)], row, FULL_UV);
            for cell in Cell::all()
                .into_iter()
                .filter(|cell| cell.lane == lane && !large)
            {
                if here.iter().all(|one| one.cell != cell) {
                    let place = at(layout.card(side, cell, false));
                    push_plain(frame, art.empty, place, FULL_UV);
                }
            }
        }
    }
    for (side, (portrait, fallen)) in [Side::Player, Side::Enemy].into_iter().zip(faces) {
        let rect = at(layout.face(side));
        gothic::push_face(frame, &kit.gothic, rect, portrait, FACE_BACKDROP, fallen);
    }
    push_frame(frame, art, layout, scale);
    if supplied {
        let place = SOCKETS_PIECE;
        let y = layout.height - SIZE[1] + place.y;
        push_plain(frame, art.sockets, at(Rect { y, ..place }), FULL_UV);
    }
}

/// Who is on a card at `rect` (px): the portrait and the line of health.
fn push_held(frame: &mut UiFrame, kit: &UiKit, rect: Rect, scale: f32, held: &Held) {
    let livery = livery(held.side);
    let fallen = held.health <= 0.0;
    let window = portrait_of(rect, scale);
    gothic::push_portrait(frame, &kit.gothic, window, held.portrait, livery, fallen);
    let [top, foot] = LINE;
    let socket = part(rect, scale, top - 1.0, foot + 1.0);
    let line = part(rect, scale, top, foot);
    let sprites = &mut frame.group_sprites;
    push_flat(sprites, kit, socket, gothic::SOCKET);
    let left = (line.w * held.health.clamp(0.0, 1.0)).round();
    if left > 0.0 {
        let line = Rect { w: left, ..line };
        push_flat(sprites, kit, line, livery.health());
        let shine = Rect {
            h: (line.h / 4.0).round().max(1.0),
            ..line
        };
        push_flat(sprites, kit, shine, [255, 255, 255, 50]);
    }
}

/// The frame itself, stretched between its ends and its hub.
fn push_frame(frame: &mut UiFrame, art: &BattleArt, layout: Layout, scale: f32) {
    let [w, h] = SIZE;
    let top = layout.height - h;
    let [y0, y1] = [top, layout.height].map(|y| (y * scale).round());
    for ([from, to], [left, right]) in strips(layout.width) {
        let [x0, x1] = [left, right].map(|x| (x * scale).round());
        let place = Rect::new(x0, y0, x1 - x0, y1 - y0);
        let uv = Rect::new(from / w, 0.0, (to - from) / w, 1.0);
        push_plain(frame, art.frame, place, uv);
    }
    if y0 > 0.0 {
        for (post, aside) in POSTS.into_iter().zip([0.0, layout.width - w]) {
            let [x0, x1] = post.map(|x| ((x + aside) * scale).round());
            let place = Rect::new(x0, 0.0, x1 - x0, y0);
            let [from, to] = post;
            let uv = Rect::new(from / w, 0.0, (to - from) / w, POST_TOP / h);
            push_plain(frame, art.frame, place, uv);
        }
    }
}

/// The frame's strips from the left: each one's ends on the picture, and in a window
/// `width` wide.
fn strips(width: f32) -> [([f32; 2], [f32; 2]); 5] {
    let [w, _] = SIZE;
    let [[a, b], [c, d]] = STRETCHED;
    let (middle, right) = ((width - w) / 2.0, width - w);
    [
        ([0.0, a], [0.0, a]),
        ([a, b], [a, b + middle]),
        ([b, c], [b + middle, c + middle]),
        ([c, d], [c + middle, d + right]),
        ([d, w], [d + right, width]),
    ]
}

/// A frame of `color` round the portrait of the card at `rect` (px), and a little of its
/// light on the iron about it.
pub fn push_light(frame: &mut UiFrame, kit: &UiKit, rect: Rect, scale: f32, color: [u8; 4]) {
    let window = portrait_of(rect, scale);
    gothic::push_halo(frame, &kit.gothic, window, 0.5 * scale, color);
    let thick = (LIGHT_LINE * scale).round().max(2.0);
    for side in [
        Rect { h: thick, ..window },
        Rect {
            y: window.y + window.h - thick,
            h: thick,
            ..window
        },
        Rect { w: thick, ..window },
        Rect {
            x: window.x + window.w - thick,
            w: thick,
            ..window
        },
    ] {
        push_flat(&mut frame.group_sprites, kit, side, color);
    }
}

fn push_plain(frame: &mut UiFrame, texture: TextureSetId, rect: Rect, uv: Rect) {
    let sprites = &mut frame.group_sprites;
    push_image(sprites, texture, rect, uv, SpriteMaterial::PLAIN);
}

/// Whose a fighter of `side` is.
fn livery(side: Side) -> Livery {
    match side {
        Side::Player => Livery::Ours,
        Side::Enemy => Livery::Theirs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::assets;

    const PLAIN: Layout = Layout {
        width: 1920.0,
        height: 1080.0,
    };

    fn piece(name: &str) -> RgbaImage {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/ui/battle");
        assets::load_rgba(&dir.join(format!("{name}.webp"))).unwrap()
    }

    /// A picture's opacity at a share of its width and height.
    fn alpha(image: &RgbaImage, x: f32, y: f32) -> u8 {
        let [w, h] = [image.width, image.height].map(|side| side as f32);
        let [column, row] = [(x * w) as usize, (y * h) as usize];
        image.pixels[(row * image.width as usize + column) * 4 + 3]
    }

    /// The frame's opacity in the middle of `rect` (reference px).
    fn over(image: &RgbaImage, rect: Rect) -> u8 {
        let [w, h] = SIZE;
        let (x, y) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
        alpha(image, x / w, y / h)
    }

    #[test]
    fn the_living_are_seen_through_the_frame() {
        let image = piece("frame");
        let shape = image.width as f32 / image.height as f32;
        assert!((shape - SIZE[0] / SIZE[1]).abs() < 0.01, "{shape}");
        for side in [Side::Player, Side::Enemy] {
            for cell in Cell::all() {
                let card = PLAIN.card(side, cell, false);
                assert_eq!(over(&image, card), 0, "{side:?} {cell:?}");
                // Its corners too, a little inside.
                for (x, y) in [(4.0, 4.0), (card.w - 4.0, card.h - 4.0)] {
                    let at = Rect::new(card.x + x, card.y + y, 0.0, 0.0);
                    assert_eq!(over(&image, at), 0, "{side:?} {cell:?} at {x}, {y}");
                }
            }
            assert_eq!(over(&image, PLAIN.face(side)), 0);
            for line in PLAIN.name_lines(side) {
                assert_eq!(over(&image, line), 255, "a name is written on bone");
            }
        }
        for seat in 0..SEATS.len() {
            assert_eq!(over(&image, PLAIN.medal(seat)), 255);
        }
        for index in 0..SOCKETS.len() {
            // There are none on it: they are a piece of their own.
            assert_eq!(over(&image, PLAIN.socket(index)), 0);
        }
        // The field is seen between the frames of cards.
        assert_eq!(alpha(&image, 0.5, 0.5), 0);
        assert_eq!(alpha(&image, 0.3, 0.75), 0);
        // The frame's band covers the edge of a face.
        let face = PLAIN.face(Side::Enemy);
        let edge = Rect::new(face.x + face.w / 2.0 + 38.0, face.y + 6.0, 0.0, 0.0);
        assert!(over(&image, edge) > 250);
    }

    #[test]
    fn a_hero_s_sockets_hide_the_corner_that_has_none() {
        let [plain, sockets] = ["frame", "sockets"].map(piece);
        let place = SOCKETS_PIECE;
        let shape = sockets.width as f32 / sockets.height as f32;
        assert!((shape - place.w / place.h).abs() < 1e-3, "{shape}");
        assert_eq!(sockets.width * 1920, (place.w * plain.width as f32) as u32);
        for index in 0..SOCKETS.len() {
            let Rect { x, y, w, h } = PLAIN.socket(index);
            let at = |across: f32, down: f32| {
                let x = (x + across * w - place.x) / place.w;
                let y = (y + down * h - place.y) / place.h;
                (x, y)
            };
            for (across, down) in [(0.5, 0.5), (0.1, 0.5), (0.9, 0.5), (0.5, 0.1), (0.5, 0.9)] {
                let (x, y) = at(across, down);
                assert_eq!(alpha(&sockets, x, y), 255, "socket {index}");
            }
            // Its own dark hollow.
            let (x, y) = at(0.5, 0.5);
            let column = (x * sockets.width as f32) as usize;
            let row = (y * sockets.height as f32) as usize;
            let at = (row * sockets.width as usize + column) * 4;
            assert!(sockets.pixels[at..at + 3].iter().all(|&value| value < 80));
        }
        // Where the two differ, the piece covers the frame.
        let [left, top] = [place.x, place.y].map(|at| (at * 1.25).round() as u32);
        let mut hidden = 0;
        for y in 0..sockets.height {
            for x in 0..sockets.width {
                let at = |image: &RgbaImage, x: u32, y: u32| {
                    let at = ((y * image.width + x) * 4) as usize;
                    <[u8; 4]>::try_from(&image.pixels[at..at + 4]).unwrap()
                };
                let [under, over] = [at(&plain, left + x, top + y), at(&sockets, x, y)];
                let apart = (0..3).any(|c| under[c].abs_diff(over[c]) > 60);
                if under[3] > 200 && over[3] > 0 && over[3] < 200 && apart {
                    hidden += 1;
                }
            }
        }
        // (A few at its own edges.)
        assert!(hidden < 60, "{hidden}");
    }

    #[test]
    fn a_row_shows_its_portraits_and_has_plates_for_their_health() {
        let middle = |card: [f32; 2]| (card[0] + card[1] / 2.0) / ROW[0];
        for (name, cards) in [
            ("row_ours", &CARDS[..]),
            ("row_theirs", &CARDS[..]),
            ("row_wide_ours", &[LARGE_CARD][..]),
            ("row_wide_theirs", &[LARGE_CARD][..]),
        ] {
            let image = piece(name);
            let shape = image.width as f32 / image.height as f32;
            assert!((shape - ROW[0] / ROW[1]).abs() < 0.02, "{name}: {shape}");
            for &card in cards {
                let at = |y: f32| alpha(&image, middle(card), y / ROW[1]);
                assert_eq!(at(PORTRAIT_FOOT / 2.0), 0, "{name}'s portrait");
                assert_eq!(at((LINE[0] + LINE[1]) / 2.0), 0, "{name}'s line");
                assert_eq!(at((PLATE_TOP + ROW[1]) / 2.0), 255, "{name}'s plate");
            }
            // A post stands between two.
            let between = alpha(&image, 0.505, 0.4);
            assert_eq!(between == 0, cards.len() == 1, "{name}: {between}");
        }
        assert!(piece("empty").pixels.chunks(4).all(|pixel| pixel[3] == 255));
    }

    #[test]
    fn a_wider_window_stretches_the_plates_alone() {
        for width in [1920.0, 1988.0, 2560.0] {
            let strips = strips(width);
            assert_eq!(strips[0].1[0], 0.0);
            assert_eq!(strips[4].1[1], width);
            for pair in strips.windows(2) {
                assert_eq!(pair[0].0[1], pair[1].0[0], "on the picture");
                assert!((pair[0].1[1] - pair[1].1[0]).abs() < 1e-3, "in the window");
            }
            for (index, ([from, to], [left, right])) in strips.into_iter().enumerate() {
                let longer = (right - left) - (to - from);
                if index % 2 == 0 {
                    assert!(longer.abs() < 1e-3, "strip {index} keeps its size");
                } else {
                    assert!((longer - (width - SIZE[0]) / 2.0).abs() < 1e-3);
                }
            }
        }
    }

    #[test]
    fn both_sides_cards_are_as_far_from_their_edges_and_apart() {
        let wide = Layout {
            width: 2300.0,
            height: 1200.0,
        };
        for layout in [PLAIN, wide] {
            let cards: Vec<Rect> = [Side::Player, Side::Enemy]
                .into_iter()
                .flat_map(|side| Cell::all().map(move |cell| layout.card(side, cell, false)))
                .collect();
            for (index, a) in cards.iter().enumerate() {
                assert!(a.x > 0.0 && a.x + a.w < layout.width);
                assert!(a.y > 0.0 && a.y + a.h < layout.height);
                for b in &cards[..index] {
                    let apart =
                        a.x + a.w < b.x || b.x + b.w < a.x || a.y + a.h < b.y || b.y + b.h < a.y;
                    assert!(apart, "{a:?} {b:?}");
                }
            }
            // Front columns face the middle.
            let card = |side, cell: &str| layout.card(side, Cell::parse(cell).unwrap(), false).x;
            assert!(card(Side::Player, "back top") < card(Side::Player, "front top"));
            assert!(card(Side::Enemy, "front top") < card(Side::Enemy, "back top"));
        }
    }

    #[test]
    fn the_medals_stand_apart_on_the_screen() {
        let middle = |seat: usize| {
            let medal = PLAIN.medal(seat);
            [medal.x + medal.w / 2.0, medal.y + medal.h / 2.0]
        };
        for seat in 0..SEATS.len() {
            let [x, y] = middle(seat);
            assert!(y < PLAIN.height && y > PLAIN.height - HUB_TOP);
            for other in 0..seat {
                let [ox, oy] = middle(other);
                assert!((x - ox).hypot(y - oy) > MEDAL);
            }
        }
        let [top, left, foot, right] = [0, 1, 2, 3].map(middle);
        assert!(left[0] < top[0] && top[0] < right[0]);
        assert!(top[1] < left[1] && top[1] < right[1]);
        assert!(foot[1] > left[1] && foot[0] == top[0]);
    }
}
