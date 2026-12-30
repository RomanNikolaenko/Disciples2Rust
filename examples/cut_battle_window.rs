//! Cuts the battle window's art out of the owner's mockup of it: the field without its
//! fighters, and the frames with openings where the game draws what is alive (cards,
//! portraits, names, orders). Also the signs in the round places of the hero's window, out
//! of that one's mockup.
//!
//! ```text
//! cargo run --release --example cut_battle_window -- MOCKUP HERO_MOCKUP FOOT OUT_DIR [field|frame|signs]
//! ```
//!
//! `MOCKUP` is a screenshot of the picture (its place in it is [`SHOT`]), `HERO_MOCKUP`
//! the hero window's, whose empty places the battle's empty cells take, and `FOOT` the
//! frame's foot drawn by `tools/ui/gothic.py` (its piece "foot"). What the mockup
//! covers with fighters, texts and sparks is painted over with patches of the picture's own
//! brushwork (a multi-scale patch match), and the whole is enlarged with its edges kept
//! sharp (a coherence-enhancing shock filter).
//!
//! The mockup's frame is put together anew ([`Frame`]): its posts stand at the picture's
//! edges, without the strips of wall beyond them (the owner, 2026-12-29), and what the
//! mockup's lower edge cuts off is whole, on a beam drawn anew ([`put_foot`]).
//!
//! All places are in the screenshot's pixels, so that they can be checked against it.

use std::path::Path;

use image::{Rgb, RgbImage, Rgba, RgbaImage};

type Error = Box<dyn std::error::Error>;

/// Where the picture lies in the screenshot (left, top, right, foot).
const SHOT: [usize; 4] = [4, 7, 1149, 647];
/// The size it is enlarged to.
const OUT: [usize; 2] = [2400, 1350];

/// The fighters, their shadows and the light of their weapons, painted over.
const FIGHTERS: &[&[[f32; 2]]] = &[
    // The archer at the left.
    &[
        [222., 226.],
        [250., 222.],
        [260., 210.],
        [290., 208.],
        [300., 226.],
        [302., 245.],
        [318., 262.],
        [326., 300.],
        [330., 326.],
        [300., 330.],
        [228., 330.],
        [222., 300.],
    ],
    // The hooded warrior and the sword.
    &[
        [350., 220.],
        [376., 222.],
        [392., 240.],
        [406., 290.],
        [402., 356.],
        [310., 356.],
        [300., 338.],
        [262., 350.],
        [264., 334.],
        [316., 288.],
        [328., 248.],
    ],
    // The knight.
    &[
        [408., 144.],
        [434., 146.],
        [446., 158.],
        [462., 180.],
        [462., 202.],
        [448., 245.],
        [450., 270.],
        [390., 274.],
        [384., 222.],
        [380., 196.],
        [388., 163.],
    ],
    // The archer behind.
    &[
        [498., 122.],
        [530., 124.],
        [558., 110.],
        [582., 114.],
        [592., 130.],
        [606., 160.],
        [616., 190.],
        [626., 234.],
        [516., 236.],
        [502., 200.],
    ],
    // The one with the torch.
    &[
        [652., 112.],
        [678., 114.],
        [710., 138.],
        [714., 170.],
        [742., 196.],
        [742., 228.],
        [708., 234.],
        [706., 274.],
        [620., 266.],
        [612., 210.],
        [602., 170.],
        [606., 152.],
        [638., 148.],
    ],
    // The brute behind.
    &[
        [842., 156.],
        [874., 164.],
        [894., 198.],
        [912., 220.],
        [938., 236.],
        [940., 300.],
        [930., 340.],
        [902., 316.],
        [902., 336.],
        [916., 368.],
        [830., 374.],
        [684., 366.],
        [676., 344.],
        [692., 310.],
        [686., 296.],
        [636., 284.],
        [606., 264.],
        [612., 224.],
        [650., 222.],
        [700., 240.],
        [732., 212.],
        [768., 182.],
        [818., 180.],
    ],
    // The brute in front, and the lightning over it.
    &[
        [466., 220.],
        [540., 226.],
        [566., 244.],
        [582., 234.],
        [618., 242.],
        [624., 288.],
        [612., 300.],
        [640., 324.],
        [642., 298.],
        [662., 290.],
        [688., 312.],
        [680., 348.],
        [658., 374.],
        [650., 398.],
        [628., 424.],
        [598., 422.],
        [596., 440.],
        [612., 470.],
        [525., 478.],
        [470., 468.],
        [380., 468.],
        [376., 444.],
        [396., 402.],
        [340., 384.],
        [310., 364.],
        [312., 330.],
        [345., 330.],
        [398., 340.],
        [404., 326.],
        [426., 300.],
        [418., 290.],
        [432., 262.],
        [404., 276.],
        [404., 300.],
        [420., 306.],
        [428., 262.],
        [452., 238.],
    ],
    // The light beside its head.
    &[[606., 262.], [650., 268.], [650., 312.], [606., 306.]],
    // The one with the cloak in front.
    &[
        [294., 358.],
        [324., 364.],
        [334., 394.],
        [345., 410.],
        [390., 364.],
        [406., 370.],
        [360., 434.],
        [342., 436.],
        [334., 470.],
        [348., 522.],
        [308., 526.],
        [226., 506.],
        [236., 470.],
        [254., 444.],
        [224., 450.],
        [224., 440.],
        [260., 428.],
        [258., 404.],
        [276., 378.],
    ],
    // The imp.
    &[
        [666., 368.],
        [700., 350.],
        [732., 370.],
        [752., 372.],
        [772., 374.],
        [772., 412.],
        [752., 418.],
        [758., 445.],
        [778., 466.],
        [700., 468.],
        [692., 440.],
        [692., 412.],
        [668., 406.],
    ],
    // The goblin.
    &[
        [810., 362.],
        [852., 354.],
        [868., 368.],
        [888., 372.],
        [906., 410.],
        [922., 442.],
        [918., 456.],
        [902., 456.],
        [912., 500.],
        [922., 516.],
        [850., 526.],
        [802., 524.],
        [804., 492.],
        [812., 462.],
        [792., 472.],
        [776., 440.],
        [780., 396.],
        [800., 398.],
        [812., 396.],
    ],
];

/// The frames, whose place the field goes on behind: nothing is copied from there.
const FRAMES: &[&[[f32; 2]]] = &[&[
    [0., 0.],
    [44., 0.],
    [44., 30.],
    [60., 32.],
    [62., 50.],
    [80., 52.],
    [95., 44.],
    [116., 47.],
    [136., 51.],
    [158., 58.],
    [172., 63.],
    [196., 71.],
    [232., 73.],
    [231., 104.],
    [231., 452.],
    [224., 480.],
    [204., 478.],
    [240., 500.],
    [276., 530.],
    [294., 546.],
    [478., 546.],
    [500., 536.],
    [560., 532.],
    [596., 532.],
    [650., 536.],
    [676., 546.],
    [940., 546.],
    [964., 508.],
    [926., 478.],
    [918., 440.],
    [907., 418.],
    [894., 402.],
    [911., 384.],
    [892., 364.],
    [906., 346.],
    [889., 328.],
    [904., 309.],
    [887., 291.],
    [909., 272.],
    [893., 255.],
    [905., 238.],
    [888., 221.],
    [907., 204.],
    [897., 190.],
    [918., 177.],
    [918., 104.],
    [918., 74.],
    [955., 70.],
    [974., 68.],
    [984., 60.],
    [1010., 51.],
    [1030., 51.],
    [1038., 44.],
    [1062., 44.],
    [1078., 53.],
    [1088., 53.],
    [1090., 32.],
    [1108., 30.],
    [1108., 0.],
    [1157., 0.],
    [1157., 656.],
    [0., 656.],
]];

fn main() -> Result<(), Error> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [mockup, hero, foot, out, rest @ ..] = args.as_slice() else {
        return Err(
            "usage: cut_battle_window MOCKUP HERO_MOCKUP FOOT OUT_DIR [field|frame|signs]".into(),
        );
    };
    let out = Path::new(out);
    std::fs::create_dir_all(out)?;
    let shot = Picture::open(Path::new(mockup))?.part(SHOT);
    let wanted = |what: &str| rest.is_empty() || rest.iter().any(|one| one == what);
    if wanted("field") {
        let field = field(&shot);
        enlarged(&field, OUT).save(&out.join("field.png"))?;
    }
    if wanted("frame") {
        let clean = cleaned(&shot);
        let [with, without] = [true, false].map(|sockets| Frame { sockets });
        let mut frame = without.painted(&clean);
        end_the_plate(&mut frame, &clean);
        let mut frame = enlarged(&frame, OUT);
        put_foot(&mut frame, &Picture::open(Path::new(foot))?);
        let alpha = cover(FRAME_TOP, |at| without.shown(at).1);
        save_cut(&frame, &alpha, [0., 0., 1., 1.], &out.join("frame.png"))?;
        // The sockets, which lie over it while a hero's face is beside them.
        let sockets = enlarged(&with.painted(&clean), OUT);
        let alpha = cover(FRAME_TOP, |at| covered(SOCKETS, &[], at));
        let [w, h] = OUT.map(|side| side as f32);
        let [left, top, right, foot] = SOCKETS_AT;
        let place = [left / w, top / h, right / w, foot / h];
        save_cut(&sockets, &alpha, place, &out.join("sockets.png"))?;
        let large = enlarged(&clean, OUT);
        for (name, place, holes) in ROWS {
            let row = [Area::Box(*place)];
            let alpha = cover(SHOT[1], |at| covered(&row, holes, at));
            save_cut(
                &large,
                &alpha,
                share(*place),
                &out.join(format!("{name}.png")),
            )?;
            if *name == "row_wide_theirs" {
                // The player has no large creature in the mockup: its frame would be the
                // same, its edge green.
                let ours = out.join("row_wide_ours.png");
                save_cut(&greened(&large), &alpha, share(*place), &ours)?;
            }
        }
        let hero = Picture::open(Path::new(hero))?.part(EMPTY);
        let size = [hero.w, hero.h].map(|side| side * 5 / 2);
        enlarged(&hero, size).save(&out.join("empty.png"))?;
    }
    if wanted("signs") {
        signs(&Picture::open(Path::new(hero))?, &out.join("signs.png"))?;
    }
    Ok(())
}

/// The middles of the round places in the hero's window's mockup (in its own pixels), in
/// the order of their signs: a banner, a ring, a helmet, a sword, a cloak, a cuirass,
/// trousers, boots, a hand and a glove.
const SIGNS: [[f32; 2]; 10] = [
    [516.0, 95.0],
    [591.0, 95.0],
    [450.7, 131.0],
    [655.5, 131.2],
    [451.0, 212.0],
    [655.8, 211.4],
    [450.8, 297.2],
    [655.6, 296.9],
    [488.6, 375.1],
    [617.6, 375.8],
];

/// The signs worked in those places, without the floor under them: a sheet of five to a
/// row.
fn signs(mockup: &Picture, path: &Path) -> Result<(), Error> {
    /// Half a cell's side in the mockup, and how many times larger it becomes.
    const HALF: usize = 20;
    const K: usize = 5;
    /// The frame begins this far from the middle (mockup px).
    const FLOOR: [f32; 2] = [18.6, 19.6];
    /// A floor is darker than the first, a sign lighter than the second.
    const SHADES: [f32; 2] = [0.13, 0.25];
    /// The game's own floors are lighter and bluer than the mockup's: so are its signs.
    const LIGHTER: [f32; 3] = [1.36, 1.40, 1.48];
    /// What is taken round a cell for the enlarging to go on past its edge.
    const MORE: usize = 6;
    let side = 2 * HALF * K;
    let wide = 2 * (HALF + MORE);
    let mut sheet = RgbaImage::new((5 * side) as u32, (2 * side) as u32);
    for (index, middle) in SIGNS.iter().enumerate() {
        let px = rows(wide, wide, |x, y| {
            let at = [x, y].map(|at| at as f32 + 0.5 - (HALF + MORE) as f32);
            mockup.between([middle[0] + at[0], middle[1] + at[1]])
        });
        let small = Picture {
            w: wide,
            h: wide,
            px,
        };
        let large = enlarged(&small, [wide * K; 2]);
        for y in 0..side {
            for x in 0..side {
                let p = large.px[(y + MORE * K) * large.w + x + MORE * K];
                let shade = p.iter().sum::<f32>() / 3.0;
                let far = [x, y].map(|at| (at as f32 + 0.5) / K as f32 - HALF as f32);
                let far = far[0].hypot(far[1]);
                let share =
                    |[from, to]: [f32; 2], at: f32| ((at - from) / (to - from)).clamp(0.0, 1.0);
                let alpha = share(SHADES, shade) * (1.0 - share(FLOOR, far));
                // What shows of the floor through an edge is left out of its color.
                let lit = (SHADES[1] / shade.max(0.01)).max(1.0);
                let [r, g, b] = [0, 1, 2].map(|channel| byte(p[channel] * lit * LIGHTER[channel]));
                let color = if alpha > 0.0 {
                    [r, g, b, byte(alpha)]
                } else {
                    [0; 4]
                };
                let [left, top] = [index % 5 * side, index / 5 * side];
                sheet.put_pixel((left + x) as u32, (top + y) as u32, Rgba(color));
            }
        }
    }
    sheet.save(path)?;
    println!("{} {}x{}", path.display(), sheet.width(), sheet.height());
    Ok(())
}

/// What of the field is seen only once in it, and copied nowhere: the fires, the trees, the
/// sky's break.
const UNIQUE: &[&[[f32; 2]]] = &[
    &[
        [150., 0.],
        [400., 0.],
        [400., 120.],
        [352., 205.],
        [222., 215.],
        [150., 120.],
    ],
    &[[596., 60.], [780., 60.], [780., 128.], [596., 128.]],
    &[[748., 126.], [1000., 126.], [1000., 178.], [748., 178.]],
    &[[860., 30.], [1000., 30.], [1000., 178.], [860., 178.]],
];

/// The mockup's field alone.
fn field(shot: &Picture) -> Picture {
    let covered = |areas: &[&[[f32; 2]]]| {
        rows(shot.w, shot.h, |x, y| {
            areas.iter().any(|area| inside(area, at_shot(x, y)))
        })
    };
    let either =
        |a: &[bool], b: &[bool]| -> Vec<bool> { a.iter().zip(b).map(|(a, b)| *a || *b).collect() };
    let frames = covered(FRAMES);
    let unique = covered(UNIQUE);
    let fighters = either(&covered(FIGHTERS), &sparks(shot));
    // First what is seen between the frames, then what they cover (it shows only in a
    // window of another shape).
    let hole: Vec<bool> = (fighters.iter().zip(&frames))
        .map(|(fighter, frame)| *fighter && !frame)
        .collect();
    let open = fill(shot, &hole, &either(&frames, &unique));
    let mut made = fill(&open, &frames, &unique);
    beside_the_column(&mut made);
    misted(&mut made);
    made
}

/// Just beside the player's cards the ground goes on as its own reflection, which leaves no
/// seam; farther under them as it was painted. (By the enemy's it would be two of each of
/// the fires there: [`FRAMES`] end in a ragged edge instead, no straight line.)
fn beside_the_column(field: &mut Picture) {
    /// The column the field is turned over at, how far from it it still is, wholly and at
    /// all, and the rows it begins to be from (above them is the tree, whole as it is).
    const TURNED_AT: usize = 232 - SHOT[0];
    const REACH: [f32; 2] = [50.0, 85.0];
    const FROM: [f32; 2] = [150.0, 185.0];
    let before = field.clone();
    let share = |at: f32, [from, to]: [f32; 2]| eased((at - from) / (to - from));
    for (index, p) in field.px.iter_mut().enumerate() {
        let (x, y) = (index % before.w, index / before.w);
        if x >= TURNED_AT {
            continue;
        }
        let away = (TURNED_AT - x) as f32;
        let turned = before.px[y * before.w + 2 * TURNED_AT - x - 1];
        let share = (1.0 - share(away, REACH)) * share(at_shot(x, y)[1], FROM);
        for channel in 0..3 {
            p[channel] += (turned[channel] - p[channel]) * share;
        }
    }
}

/// Mist at the foot of the castles and over the ground, as there is between the mockup's
/// fighters: over what was painted where they stood. (The middle, how far it reaches, how
/// thick it is.)
const MIST: &[[f32; 5]] = &[
    [506., 178., 62., 36., 1.0],
    [570., 202., 150., 24., 0.65],
    [420., 208., 90., 22., 0.55],
    [700., 200., 110., 26., 0.50],
    [418., 292., 70., 46., 0.60],
];

fn misted(field: &mut Picture) {
    /// The mist's own color in the mockup, beside the archer.
    const COLOR: [f32; 3] = [0.30, 0.335, 0.35];
    // Its brushwork: what the field has there, without the large shapes.
    let smooth = field.blurred(9.0);
    let (w, from) = (field.w, field.clone());
    for (index, p) in field.px.iter_mut().enumerate() {
        let [x, y] = at_shot(index % w, index / w);
        let mut clear = 1.0;
        for [cx, cy, rx, ry, thick] in MIST {
            let wisp = 0.85 + 0.15 * (x * 0.11 + (y * 0.23).sin() * 1.7).sin() * (y * 0.19).cos();
            let away = ((x - cx) / rx).hypot((y - cy) / ry);
            clear *= 1.0 - thick * wisp * eased(1.4 * (1.0 - away));
        }
        for channel in 0..3 {
            let stroke = (from.px[index][channel] - smooth.px[index][channel]) * 0.35;
            p[channel] = COLOR[channel] + stroke + (p[channel] - COLOR[channel] - stroke) * clear;
        }
    }
}

/// 0 to 1, slow at both ends.
fn eased(along: f32) -> f32 {
    let along = along.clamp(0.0, 1.0);
    along * along * (3.0 - 2.0 * along)
}

/// The middle of a pixel of the cut picture, in the screenshot's pixels.
fn at_shot(x: usize, y: usize) -> [f32; 2] {
    [(x + SHOT[0]) as f32 + 0.5, (y + SHOT[1]) as f32 + 0.5]
}

// ---------------------------------------------------------------- the frames

/// A shape of the frames.
#[derive(Clone, Copy)]
enum Area {
    /// Left, top, right, foot.
    Box([f32; 4]),
    /// The middle and the radius.
    Round([f32; 3]),
    /// The middle, and how far it reaches across and down.
    Diamond([f32; 4]),
    Shape(&'static [[f32; 2]]),
    /// A shape with soft edges: thorns and carvings, with what is seen between them.
    Soft(&'static [[f32; 2]]),
}

impl Area {
    fn holds(&self, [x, y]: [f32; 2]) -> bool {
        match *self {
            Self::Box([left, top, right, foot]) => {
                (left..right).contains(&x) && (top..foot).contains(&y)
            }
            Self::Round([cx, cy, r]) => (x - cx).hypot(y - cy) < r,
            Self::Diamond([cx, cy, w, h]) => (x - cx).abs() / w + (y - cy).abs() / h < 1.0,
            Self::Shape(shape) | Self::Soft(shape) => inside(shape, [x, y]),
        }
    }
}

/// The highest row of the mockup the frame's picture shows: it is as high as the mockup's,
/// but goes on as much below it.
const FRAME_TOP: usize = SHOT[1] + BEAM as usize;
/// How high the beam under the frame is.
const BEAM: f32 = 17.0;
/// The mockup's foot, where the beam begins.
const FOOT: f32 = SHOT[3] as f32;
/// The strips of wall beyond the posts: how wide the left and the right one are.
const WALLS: [f32; 2] = [18.0, 19.0];
/// The round frames' middles and radius.
const RINGS: [[f32; 2]; 2] = [[105.2, 568.6], [1050., 568.6]];
const RING: f32 = 91.5;
/// The stones over the beam, which the mockup's edge cuts, and how far they reach.
const FOOT_STONES: [f32; 6] = [231.7, 283.3, 386., 770., 873., 924.5];
const FOOT_STONE: [f32; 2] = [640.5, 11.0];
/// The seats of the hub's orders. There are four, not the mockup's five (the owner,
/// 2026-12-29): in place of the two at its foot stands one, between them, with the rim of
/// the one at its right. How far a rim reaches, the mockup's and that one's.
const OLD_SEATS: [[f32; 2]; 2] = [[552.6, 632.2], [600.4, 632.2]];
const SEAT: [f32; 2] = [576.5, 627.0];
const SEAT_FROM: [f32; 2] = [617.6, 590.9];
const RIMS: [f32; 2] = [22.5, 21.0];

/// The mockup's frame, put together anew.
struct Frame {
    /// With the sockets beside the player's face.
    sockets: bool,
}

impl Frame {
    /// How much the lower part covers of a point that `holes` leave.
    fn low(&self, holes: &[Area], at: [f32; 2]) -> f32 {
        let sockets = if self.sockets { SOCKETS } else { &[] };
        covered(LOW, holes, at).max(covered(sockets, holes, at))
    }

    /// Where in the mockup is what the frame has at a point, how much of it is covered,
    /// and how bright it is there.
    fn shown(&self, at: [f32; 2]) -> ([f32; 2], f32, f32) {
        let [x, y] = at;
        // The stones and the round frames at the foot, whole.
        let whole = |[cx, cy]: [f32; 2], from: f32| {
            let [_, reach] = FOOT_STONE;
            let down = (y - cy).abs();
            ((x - cx).abs() + down < reach).then(|| [x - cx + from, FOOT_STONE[0] - down])
        };
        let mut stones = FOOT_STONES.into_iter().map(|cx| ([cx, FOOT_STONE[0]], cx));
        if let Some(from) = stones.find_map(|(middle, from)| whole(middle, from)) {
            return (from, 1.0, 1.0);
        }
        let left = x < 576.0;
        // The hub's foot.
        let [dx, dy] = [x - SEAT[0], y - SEAT[1]];
        let away = dx.hypot(dy);
        if away < RIMS[1] {
            return ([SEAT_FROM[0] + dx, SEAT_FROM[1] + dy], 1.0, 1.0);
        }
        if y < FOOT
            && OLD_SEATS
                .iter()
                .any(|[sx, sy]| (x - sx).hypot(y - sy) < RIMS[0])
        {
            // The thorns beside it go on where the old seats were, as their reflection, in
            // the shade of the new one.
            let edge = if left { 531.0 } else { 622.0 };
            let shade = 0.4 + 0.45 * ((away - RIMS[1]) / 9.0).min(1.0);
            return ([2.0 * edge - x, y], 1.0, shade);
        }
        let [cx, cy] = RINGS[usize::from(!left)];
        let within = (x - cx).hypot(y - cy) < RING;
        if y > FOOT - 3.0 && (x - cx).abs() / 6.0 + (y - 648.0).abs() / 15.0 < 1.0 {
            // The spindle at a ring's foot, its lower half as the upper one.
            return ([x, 648.0 - (y - 648.0).abs()], 1.0, 1.0);
        }
        if within && y > FOOT - 3.0 {
            // The ring's foot as its top, but for the large stone there.
            let away = (x - cx).hypot(y - cy);
            let turn = (y - cy).atan2(x - cx);
            let aside = if x < cx { 0.24 } else { -0.24 };
            let from = [
                cx + away * (turn + aside).cos(),
                cy - away * (turn + aside).sin(),
            ];
            return (from, self.low(LOW_HOLES, from), 1.0);
        }
        if y < FOOT {
            let covered = self.low(LOW_HOLES, at);
            if covered > 0.0 || within {
                return (at, covered, 1.0);
            }
        }
        if y >= FOOT {
            // The beam: a carved part of a post, lying.
            let [first, long] = [66.5, 118.0];
            let along = (x - 576.5).abs() % (2.0 * long);
            let along = if along < long {
                along
            } else {
                2.0 * long - along
            };
            return ([39.0 - (y - FOOT) * 16.5 / BEAM, first + along], 1.0, 1.0);
        }
        // What is higher stands farther out than in the mockup.
        let from = x + if left { WALLS[0] } else { -WALLS[1] };
        let post = if left { from < 39.5 } else { from > 1113.0 };
        // How high the ring reaches there, and the foot of a post.
        let ring = cy - (RING * RING - (from - cx) * (from - cx)).max(0.0).sqrt();
        let foot = if post { 500.0 } else { (ring - 4.0).floor() };
        let outside = if left { from < cx } else { from > cx };
        if outside && y > foot {
            if post || y < cy {
                // It goes on behind the ring, as if turned over, in its shade.
                let shade = if post { 0.85 } else { 0.5 };
                return ([from, (2.0 * foot - y).max(60.0)], 1.0, shade);
            }
            return (at, 1.0, 0.35);
        }
        let near = |[dx, dy]: [f32; 2]| self.low(&[], [x + dx, y + dy]) > 0.0;
        let high = covered(HIGH, HIGH_HOLES, [from, y]) * self.clear_of_sockets([from, y]);
        let beside = (from - cx).hypot(y - cy) > RING && self.low(&[], [from, y]) == 0.0;
        if y < 516.0
            && beside
            && (high > 0.0
                || ![[2., 0.], [-2., 0.], [0., 2.], [0., -2.]]
                    .into_iter()
                    .any(near))
        {
            return ([from, y], high, 1.0);
        }
        (at, 0.0, 1.0)
    }

    /// How much of the thorns over the sockets there is without these: they fade out
    /// before the sockets' rims, which the mockup has among them.
    fn clear_of_sockets(&self, at: [f32; 2]) -> f32 {
        const RIMS: &[[f32; 2]] = &[
            [168., 489.],
            [178.6, 489.],
            [189.9, 500.],
            [204., 486.],
            [240., 486.],
            [240., 530.],
            [168., 530.],
        ];
        if self.sockets {
            1.0
        } else if inside(RIMS, at) {
            0.0
        } else {
            (to_edge(RIMS, at) / 6.0).min(1.0)
        }
    }

    /// The picture of it, from [`FRAME_TOP`] down.
    fn painted(&self, shot: &Picture) -> Picture {
        let px = rows(shot.w, shot.h, |x, y| {
            let [x, y] = [x + SHOT[0], y + FRAME_TOP].map(|at| at as f32 + 0.5);
            let ([x, y], _, bright) = self.shown([x, y]);
            shot.between([x - SHOT[0] as f32 - 0.5, y - SHOT[1] as f32 - 0.5])
                .map(|v| v * bright)
        });
        Picture { px, ..*shot }
    }
}

/// The foot of the frame, between the round frames and the hub and under them, is drawn
/// anew (`tools/ui/gothic.py`, "foot"): the mockup has a score of blurred rows there. In
/// pixels of the enlarged frame: how high it reaches, where it ends beside what the mockup
/// has, from its top down (each end's mirror image is the other half's), and over how much
/// it fades into that.
const FOOT_HIGH: f32 = 1249.0;
const FOOT_ENDS: [&[[f32; 2]]; 2] = [
    &[
        [446., 1249.],
        [446., 1277.],
        [402., 1283.],
        [376., 1293.],
        [352., 1307.],
        [340., 1314.],
    ],
    &[[968., 1249.], [972., 1281.], [1030., 1283.], [1036., 1314.]],
];
const FOOT_FADE: f32 = 7.0;
/// Where the beam under it all begins.
const FOOT_BEAM: f32 = 1314.0;

/// Puts the `foot` drawn anew on the enlarged `frame`.
fn put_foot(frame: &mut Picture, foot: &Picture) {
    let high = (foot.h * frame.w).div_ceil(foot.w);
    let foot = foot.reduced([frame.w, high]);
    let top = frame.h - high;
    // How far across an end is at a height.
    let end = |points: &[[f32; 2]], y: f32| {
        let at = points
            .partition_point(|point| point[1] <= y)
            .clamp(1, points.len() - 1);
        let [[x0, y0], [x1, y1]] = [points[at - 1], points[at]];
        x0 + (x1 - x0) * ((y - y0) / (y1 - y0)).clamp(0.0, 1.0)
    };
    for row in top..frame.h {
        let y = row as f32 + 0.5;
        let down = ((y - FOOT_HIGH) / 3.0).clamp(0.0, 1.0);
        for column in 0..frame.w {
            let x = column as f32 + 0.5;
            let x = x.min(frame.w as f32 - x);
            let [from, to] = FOOT_ENDS.map(|points| end(points, y));
            let within = (x - from).min(to - x);
            let share = if y >= FOOT_BEAM {
                1.0
            } else {
                down * eased(((within + FOOT_FADE) / (2.0 * FOOT_FADE)).clamp(0.0, 1.0))
            };
            // What stands on the beam throws its shade on it.
            let shade = 0.55 + 0.45 * ((y - FOOT_BEAM).abs() / 6.0).min(1.0);
            let shade = if y >= FOOT_BEAM { shade } else { 1.0 };
            // The round frames, which reach down over the beam, stay whole.
            let mx = x / frame.w as f32 * (SHOT[2] - SHOT[0]) as f32 + SHOT[0] as f32;
            let my = y / frame.h as f32 * (SHOT[3] - SHOT[1]) as f32 + FRAME_TOP as f32;
            let [cx, cy] = RINGS[0];
            let spindle = (mx - cx).abs() / 6.0 + (my - 648.0).abs() / 15.0;
            let ring = (mx - cx).hypot(my - cy) - RING;
            let (share, shade) = if spindle < 1.0 || ring < 0.0 {
                (0.0, 1.0)
            } else {
                (share, shade * (0.45 + 0.55 * (ring / 3.0).min(1.0)))
            };
            // Its iron in the warm gray of the mockup's; its stones as they are.
            let [r, g, b] = foot.px[(row - top) * frame.w + column];
            let gray = 0.3 * r + 0.59 * g + 0.11 * b;
            let iron = (2.0 - r / b.max(0.02)).clamp(0.0, 1.0);
            let new = [[r, 1.06], [g, 1.02], [b, 0.92]]
                .map(|[own, of_gray]| own + (gray * 1.12 * of_gray - own) * iron);
            let at = row * frame.w + column;
            for (old, new) in frame.px[at].iter_mut().zip(new) {
                *old += (new * shade - *old) * share;
            }
        }
    }
}

/// How much `solid` covers of a point that `holes` leave.
fn covered(solid: &[Area], holes: &[Area], at: [f32; 2]) -> f32 {
    /// How wide a soft edge is.
    const SOFT: f32 = 7.0;
    if holes.iter().any(|hole| hole.holds(at)) && !on_a_stone(at) {
        return 0.0;
    }
    (solid.iter().filter(|area| area.holds(at)))
        .map(|area| match area {
            Area::Soft(shape) => (to_edge(shape, at) / SOFT).min(1.0),
            _ => 1.0,
        })
        .fold(0.0, f32::max)
}

/// The solid parts of the frames' upper part: the posts and the frames of cards.
const HIGH: &[Area] = &[
    // The posts at both edges, and the stones in them.
    Area::Box([22., 0., 38.8, 660.]),
    Area::Diamond([31., 39.5, 11.5, 11.5]),
    Area::Box([1113., 0., 1130.2, 660.]),
    Area::Diamond([1121.7, 40., 11.5, 11.5]),
    // The frames of cards, their stones, and the thorns over and under them.
    Area::Box([38., 83.4, 222.6, 438.8]),
    Area::Diamond([128.5, 87.6, 9., 15.]),
    Area::Diamond([217., 88.4, 13., 13.]),
    Area::Diamond([128.5, 447.4, 8.5, 12.8]),
    Area::Diamond([217.4, 435.6, 12.6, 12.6]),
    Area::Round([208.5, 456.5, 17.8]),
    Area::Box([928.4, 83.4, 1114., 439.]),
    Area::Diamond([1024.3, 87.6, 9., 15.]),
    Area::Diamond([935.2, 88.6, 13., 13.]),
    Area::Diamond([1024., 447.4, 8.5, 12.8]),
    Area::Diamond([935., 436., 12.6, 12.6]),
    Area::Round([945.4, 456.5, 17.8]),
    Area::Soft(&[
        [30., 26.],
        [64., 29.],
        [64., 46.],
        [80., 48.],
        [94., 40.],
        [118., 43.],
        [138., 47.],
        [160., 54.],
        [175., 60.],
        [198., 68.],
        [212., 90.],
        [30., 95.],
    ]),
    Area::Soft(&[
        [1122., 26.],
        [1087., 29.],
        [1086., 49.],
        [1078., 49.],
        [1063., 40.],
        [1037., 40.],
        [1028., 47.],
        [1010., 47.],
        [983., 56.],
        [973., 64.],
        [954., 67.],
        [940., 90.],
        [1122., 95.],
    ]),
    Area::Soft(&[
        [30., 428.],
        [226., 428.],
        [224., 480.],
        [204., 490.],
        [204., 508.],
        [172., 516.],
        [150., 510.],
        [30., 520.],
    ]),
    Area::Soft(&[
        [1122., 428.],
        [928., 428.],
        [931., 480.],
        [949., 489.],
        [950., 504.],
        [982., 516.],
        [1005., 510.],
        [1122., 520.],
    ]),
    Area::Shape(&[
        [38., 438.],
        [76., 440.],
        [72., 468.],
        [58., 488.],
        [38., 500.],
    ]),
    Area::Shape(&[
        [1114., 438.],
        [1078., 442.],
        [1082., 468.],
        [1096., 488.],
        [1114., 500.],
    ]),
];

/// Those of the lower one, which stays where it is.
const LOW: &[Area] = &[
    // The round frames.
    Area::Round([105.2, 568.6, 91.5]),
    Area::Round([1050., 568.6, 92.]),
    Area::Diamond([105.4, 483., 10., 16.]),
    Area::Diamond([1049.6, 483.5, 10., 16.5]),
    Area::Diamond([31., 616., 13., 13.]),
    Area::Diamond([1122.6, 616.6, 13., 13.]),
    Area::Diamond([20.5, 568.4, 15., 6.5]),
    Area::Diamond([1131.5, 568.6, 14.5, 6.5]),
    // The ends of the plates beside them: the player's is the enemy's turned over (see
    // [`end_the_plate`]).
    Area::Shape(&[
        [173., 508.],
        [187.2, 518.],
        [197.2, 533.],
        [209.2, 545.6],
        [215.2, 550.8],
        [256., 551.6],
        [256., 570.],
        [186., 570.],
    ]),
    Area::Shape(&[
        [900., 552.6],
        [940., 551.4],
        [946., 546.],
        [958., 533.],
        [968., 518.],
        [979., 505.],
        [988., 497.],
        [1000., 492.],
        [1000., 570.],
        [900., 570.],
    ]),
    // The bars and the hub between them, down to the foot.
    Area::Diamond([337.5, 556.6, 9.5, 9.5]),
    Area::Diamond([439.8, 556.2, 9.5, 9.5]),
    Area::Diamond([813.7, 556., 8.5, 7.8]),
    Area::Shape(&[
        [105., 600.],
        [190., 556.],
        [268., 551.6],
        [462., 551.6],
        [478., 556.6],
        [484., 558.8],
        [490., 552.],
        [499., 546.],
        [510., 542.6],
        [521., 541.4],
        [533., 543.6],
        [541., 547.2],
        [548., 545.4],
        [556., 542.4],
        [561.2, 541.4],
        [562.6, 536.4],
        [564.8, 540.8],
        [576.5, 539.8],
        [591.4, 540.8],
        [593.7, 536.8],
        [595.4, 541.4],
        [604., 544.6],
        [612., 547.4],
        [621., 543.4],
        [636., 541.2],
        [648., 543.4],
        [660., 549.],
        [670.8, 559.],
        [692., 552.4],
        [902., 552.6],
        [960., 560.],
        [1050., 600.],
        [1050., 660.],
        [105., 660.],
    ]),
];

/// The sockets beside the player's face, with the end of the plate and of the round frame
/// about them as the mockup has them: a piece of its own, for only a hero has supplies.
/// They cover all of what [`end_the_plate`] put there instead.
const SOCKETS: &[Area] = &[
    Area::Diamond([178.6, 503., 11.2, 11.2]),
    Area::Diamond([206.2, 516.4, 28.5, 28.5]),
    Area::Diamond([215.3, 553.4, 11.5, 11.5]),
    Area::Diamond([243.6, 538., 28.5, 28.5]),
    Area::Diamond([271.3, 553.6, 12., 12.]),
    Area::Shape(&[
        [182., 506.],
        [206., 520.],
        [240., 540.],
        [272., 556.],
        [272., 570.],
        [188., 570.],
    ]),
    Area::Box([270., 551.6, 298., 570.]),
    Area::Shape(&[
        [165., 501.],
        [182., 506.],
        [189., 570.],
        [183., 570.],
        [182., 548.],
        [174., 528.6],
        [163., 512.],
    ]),
];
/// Where that piece is in the enlarged frame (left, top, right, foot).
const SOCKETS_AT: [f32; 4] = [336., 974., 624., 1154.];

/// The end of the player's plate and the outer rail of the round frame above it as the
/// enemy's turned over, on the `frame` made of `shot`: the mockup has sockets there.
fn end_the_plate(frame: &mut Picture, shot: &Picture) {
    /// The enemy's plate lies this much lower.
    const LOWER: f32 = 0.8;
    let ramp = |at: f32, [from, to]: [f32; 2]| eased((at - from) / (to - from));
    let [[cx, cy], [ex, _]] = RINGS;
    for index in 0..frame.px.len() {
        let x = (index % frame.w + SHOT[0]) as f32 + 0.5;
        let y = (index / frame.w + FRAME_TOP) as f32 + 0.5;
        let away = (x - cx).hypot(y - cy);
        // From under the stone at the round frame's shoulder, outside its gilt rim, along
        // the plate's iron edge and no farther down than that.
        let up = (cy - y).atan2(x - cx).to_degrees();
        let share = ramp(-up, [-44.5, -42.])
            * ramp(away, [82., 84.])
            * ramp(-y, [-566., -562.])
            * ramp(-x, [-294., -286.]);
        if share <= 0.0 || y < 495.0 {
            continue;
        }
        let from = [
            cx + ex - x - SHOT[0] as f32 - 0.5,
            y + LOWER - SHOT[1] as f32 - 0.5,
        ];
        let [r, g, b] = shot.between(from);
        // Without the enemy's red on its iron.
        let gray = 0.3 * r + 0.59 * g + 0.11 * b;
        let there = [[r, 1.03], [g, 1.0], [b, 0.95]]
            .map(|[own, of_gray]| 0.9 * (own + (gray * of_gray - own) * 0.85));
        for (old, new) in frame.px[index].iter_mut().zip(there) {
            *old += (new - *old) * share;
        }
    }
}

/// The openings in the upper part, the rows of cards (whose own pieces are [`ROWS`]), and
/// in the lower one, the faces in the round frames, but for the points of the stones round
/// those.
const HIGH_HOLES: &[Area] = &[
    Area::Box([47.2, 97.8, 210.4, 208.6]),
    Area::Box([47.2, 212., 210.4, 322.6]),
    Area::Box([47.2, 326., 210.4, 438.]),
    Area::Box([942.8, 97.8, 1105.6, 208.4]),
    Area::Box([942.8, 212.2, 1105.6, 322.8]),
    Area::Box([942.8, 326., 1105.6, 437.8]),
];
const LOW_HOLES: &[Area] = &[
    Area::Round([105.2, 568.6, 74.6]),
    Area::Round([1050., 568.6, 75.4]),
];
/// The middles of the stones set round the faces, the left ones' and the right ones'.
const STONES: [&[[f32; 2]]; 2] = [
    &[
        [105.4, 483.],
        [66.4, 495.6],
        [48., 510.4],
        [32., 535.6],
        [20., 568.4],
        [31., 615.6],
        [66., 639.],
        [105.4, 648.],
        [139., 643.],
        [162.4, 628.],
        [188., 568.4],
        [178., 535.6],
        [161., 510.],
    ],
    &[
        [1049.6, 483.5],
        [1088., 496.6],
        [1107., 510.4],
        [1121.4, 536.6],
        [1131., 568.6],
        [1123., 617.],
        [1088., 639.4],
        [1050., 648.],
        [1018., 643.],
        [994., 629.],
        [980., 609.],
        [968.4, 568.6],
        [993.6, 509.6],
    ],
];

/// The pieces of one row of cards, by whose they are and whether a large creature takes
/// the row: each one's place, and the openings in it (the pictures and the lines of
/// health).
const ROWS: &[(&str, [f32; 4], &[Area])] = &[
    (
        "row_ours",
        [47.2, 97.8, 210.4, 208.6],
        &[
            Area::Box([48., 98.4, 122.6, 194.4]),
            Area::Box([134.8, 98.4, 209.8, 194.4]),
        ],
    ),
    (
        "row_theirs",
        [942.8, 212.2, 1105.6, 322.8],
        &[
            Area::Box([943.6, 212.8, 1019., 308.6]),
            Area::Box([1030., 212.8, 1105., 308.6]),
        ],
    ),
    (
        "row_wide_theirs",
        [942.8, 97.8, 1105.6, 208.4],
        &[Area::Box([943.6, 98.4, 1105., 194.4])],
    ),
];

/// An empty place of a squad in the hero's window's mockup (in its own pixels).
const EMPTY: [usize; 4] = [131, 528, 210, 643];

/// The numbers and names written on the plates of bone: on the small ones, whose shade is
/// carried across them from their ends; on the large ones, covered with what is beside
/// them.
const NUMBERS: &[[f32; 4]] = &[
    [60., 195., 111., 208.],
    [146., 195., 198., 208.],
    [961., 309., 1000., 322.],
    [1047., 309., 1087., 322.],
    [997., 195., 1050., 208.],
];
const NAMES: &[[f32; 4]] = &[[235., 567., 324., 605.], [681., 567., 774., 605.]];
/// The card the mockup has lit, and how far under it the next one is.
const LIT: [f32; 4] = [129., 207., 215., 310.];
const ROW: usize = 114;
/// The pale carvings under the frames of cards that look like skulls: as dark as the iron
/// about them.
const PALE: &[&[[f32; 2]]] = &[
    &[
        [38., 436.],
        [80., 440.],
        [76., 470.],
        [62., 492.],
        [38., 506.],
    ],
    &[
        [1114., 436.],
        [1074., 440.],
        [1078., 470.],
        [1092., 492.],
        [1114., 506.],
    ],
];

/// The mockup with nothing written on its plates, and no card lit.
fn cleaned(shot: &Picture) -> Picture {
    let mut made = shot.clone();
    // The bone right of a name, turned over onto it.
    for area in NAMES {
        let [left, right] = [area[0], area[2]].map(|x| x as usize - SHOT[0]);
        for y in area[1] as usize - SHOT[1]..area[3] as usize - SHOT[1] {
            for x in left..right {
                let from = shot.px[y * shot.w + 2 * right - x];
                let there = ((x - left) as f32 / 10.0).min(1.0);
                for channel in 0..3 {
                    let p = &mut made.px[y * shot.w + x][channel];
                    *p += there * (from[channel] - *p);
                }
            }
        }
    }
    // The second row's frame as the third's.
    for y in 0..shot.h - ROW {
        for x in 0..shot.w {
            if Area::Box(LIT).holds(at_shot(x, y)) {
                made.px[y * shot.w + x] = shot.px[(y + ROW) * shot.w + x];
            }
        }
    }
    for area in NUMBERS {
        let [left, right] = [area[0], area[2]].map(|x| x as usize - SHOT[0]);
        for y in area[1] as usize - SHOT[1]..area[3] as usize - SHOT[1] {
            // The mean of a few pixels at either end.
            let end = |from: usize| {
                let mut sum = [0.0; 3];
                for x in from..from + 4 {
                    for (sum, p) in sum.iter_mut().zip(shot.px[y * shot.w + x]) {
                        *sum += p / 4.0;
                    }
                }
                sum
            };
            let (first, last) = (end(left - 4), end(right));
            for x in left..right {
                let along = (x - left) as f32 / (right - left) as f32;
                for channel in 0..3 {
                    made.px[y * shot.w + x][channel] =
                        first[channel] + along * (last[channel] - first[channel]);
                }
            }
        }
    }
    for y in 0..shot.h {
        for x in 0..shot.w {
            if PALE.iter().any(|area| inside(area, at_shot(x, y))) {
                let p = &mut made.px[y * shot.w + x];
                // The paler, the darker it gets.
                *p = p.map(|v| if v > 0.2 { 0.2 + (v - 0.2) * 0.35 } else { v });
            }
        }
    }
    made
}

/// A place of the screenshot as a share of the picture.
fn share([left, top, right, foot]: [f32; 4]) -> [f32; 4] {
    let across = |x: f32| (x - SHOT[0] as f32) / (SHOT[2] - SHOT[0]) as f32;
    let down = |y: f32| (y - SHOT[1] as f32) / (SHOT[3] - SHOT[1]) as f32;
    [across(left), down(top), across(right), down(foot)]
}

/// How much of each pixel of an enlarged picture is covered, by how much of a point is; its
/// highest row is the mockup's `top`.
fn cover(top: usize, covered: impl Fn([f32; 2]) -> f32 + Sync) -> Vec<f32> {
    /// Looked at this many times across and down a pixel.
    const LOOKS: usize = 3;
    let [w, h] = OUT;
    let point = |x: f32, y: f32| {
        [
            x / w as f32 * (SHOT[2] - SHOT[0]) as f32 + SHOT[0] as f32,
            y / h as f32 * (SHOT[3] - SHOT[1]) as f32 + top as f32,
        ]
    };
    rows(w, h, |x, y| {
        let along = |at: usize, step: usize| at as f32 + (step as f32 + 0.5) / LOOKS as f32;
        let sum: f32 = (0..LOOKS * LOOKS)
            .map(|look| covered(point(along(x, look % LOOKS), along(y, look / LOOKS))))
            .sum();
        sum / (LOOKS * LOOKS) as f32
    })
}

/// How far a point inside a shape is from its edge.
fn to_edge(shape: &[[f32; 2]], [x, y]: [f32; 2]) -> f32 {
    let mut last = shape[shape.len() - 1];
    let mut nearest = f32::MAX;
    for &one in shape {
        let [ax, ay] = [one[0] - last[0], one[1] - last[1]];
        let along = ((x - last[0]) * ax + (y - last[1]) * ay) / (ax * ax + ay * ay).max(1e-6);
        let along = along.clamp(0.0, 1.0);
        let away = (x - last[0] - along * ax).hypot(y - last[1] - along * ay);
        nearest = nearest.min(away);
        last = one;
    }
    nearest
}

/// Whether `at` is on one of the stones round the faces: spindles pointing at the middle.
fn on_a_stone([x, y]: [f32; 2]) -> bool {
    const LONG: f32 = 14.5;
    const WIDE: f32 = 5.6;
    ([105.2, 1050.].into_iter().zip(STONES)).any(|(middle, stones)| {
        stones.iter().any(|&[sx, sy]| {
            let [ox, oy] = [sx - middle, sy - 568.6];
            let away = ox.hypot(oy);
            let [ox, oy] = [ox / away, oy / away];
            let [dx, dy] = [x - sx, y - sy];
            let (along, across) = (dx * ox + dy * oy, dx * oy - dy * ox);
            along.abs() / LONG + across.abs() / WIDE < 1.0
        })
    })
}

/// The picture with what is red in it green.
fn greened(picture: &Picture) -> Picture {
    let mut made = picture.clone();
    for [r, g, _] in &mut made.px {
        // (Bone is a little red too, and stays.)
        if *r > *g * 1.3 {
            std::mem::swap(r, g);
        }
    }
    made
}

/// Saves the part of `picture` at `place` (shares of it) with this `alpha`.
fn save_cut(
    picture: &Picture,
    alpha: &[f32],
    [left, top, right, foot]: [f32; 4],
    path: &Path,
) -> Result<(), Error> {
    /// How far past an edge its color goes on, for the filtering (px).
    const SKIRT: isize = 3;
    let (w, h) = (picture.w, picture.h);
    let [x0, x1] = [left, right].map(|at| (at * w as f32).round() as usize);
    let [y0, y1] = [top, foot].map(|at| (at * h as f32).round() as usize);
    let cut = RgbaImage::from_fn((x1 - x0) as u32, (y1 - y0) as u32, |x, y| {
        let (x, y) = (x as usize + x0, y as usize + y0);
        let index = y * w + x;
        let near = (-SKIRT..=SKIRT).any(|dy| {
            (-SKIRT..=SKIRT).any(|dx| {
                let nx = (x as isize + dx).clamp(0, w as isize - 1) as usize;
                let ny = (y as isize + dy).clamp(0, h as isize - 1) as usize;
                alpha[ny * w + nx] > 0.0
            })
        });
        if !near {
            return Rgba([0; 4]);
        }
        let [r, g, b] = picture.px[index].map(byte);
        Rgba([r, g, b, byte(alpha[index])])
    });
    cut.save(path)?;
    println!("{} {}x{}", path.display(), cut.width(), cut.height());
    Ok(())
}

/// The embers in the air over the ground (the game has living ones): small spots much
/// redder and brighter than what is around them.
fn sparks(shot: &Picture) -> Vec<bool> {
    const REACH: isize = 5;
    let around = shot.blurred(7.0);
    let mut found = vec![false; shot.w * shot.h];
    for y in 0..shot.h {
        // The fires far behind stay.
        if at_shot(0, y)[1] < 215.0 {
            continue;
        }
        for x in 0..shot.w {
            let [r, g, b] = shot.px[y * shot.w + x];
            let [ar, _, ab] = around.px[y * shot.w + x];
            if r - b > ar - ab + 0.09 && r > ar + 0.09 && r + g > 0.3 {
                for dy in -REACH..=REACH {
                    for dx in -REACH..=REACH {
                        let (x, y) = (x as isize + dx, y as isize + dy);
                        if dx * dx + dy * dy <= REACH * REACH
                            && x >= 0
                            && y >= 0
                            && x < shot.w as isize
                            && y < shot.h as isize
                        {
                            found[y as usize * shot.w + x as usize] = true;
                        }
                    }
                }
            }
        }
    }
    found
}

/// Whether `[x, y]` is inside a polygon.
fn inside(polygon: &[[f32; 2]], [x, y]: [f32; 2]) -> bool {
    let mut odd = false;
    let mut last = polygon[polygon.len() - 1];
    for &one in polygon {
        if (one[1] > y) != (last[1] > y)
            && x < (last[0] - one[0]) * (y - one[1]) / (last[1] - one[1]) + one[0]
        {
            odd = !odd;
        }
        last = one;
    }
    odd
}

// ---------------------------------------------------------------- pictures

/// A picture of sRGB values 0..1.
#[derive(Clone)]
struct Picture {
    w: usize,
    h: usize,
    px: Vec<[f32; 3]>,
}

impl Picture {
    fn open(path: &Path) -> Result<Self, Error> {
        let read = image::open(path)?.to_rgb8();
        Ok(Self {
            w: read.width() as usize,
            h: read.height() as usize,
            px: read
                .pixels()
                .map(|p| p.0.map(|v| f32::from(v) / 255.0))
                .collect(),
        })
    }

    fn save(&self, path: &Path) -> Result<(), Error> {
        let picture = RgbImage::from_fn(self.w as u32, self.h as u32, |x, y| {
            Rgb(self.px[y as usize * self.w + x as usize].map(byte))
        });
        picture.save(path)?;
        println!("{} {}x{}", path.display(), self.w, self.h);
        Ok(())
    }

    fn part(&self, [left, top, right, foot]: [usize; 4]) -> Self {
        let px = (top..foot)
            .flat_map(|y| (left..right).map(move |x| (x, y)))
            .map(|(x, y)| self.px[y * self.w + x])
            .collect();
        Self {
            w: right - left,
            h: foot - top,
            px,
        }
    }

    /// The pixel at `x`, `y`, the nearest one there is outside the picture.
    fn near(&self, x: isize, y: isize) -> [f32; 3] {
        let x = x.clamp(0, self.w as isize - 1) as usize;
        let y = y.clamp(0, self.h as isize - 1) as usize;
        self.px[y * self.w + x]
    }

    /// The color between four pixels.
    fn between(&self, [x, y]: [f32; 2]) -> [f32; 3] {
        let [x0, y0] = [x, y].map(f32::floor);
        let [across, down] = [x - x0, y - y0];
        let mut sum = [0.0; 3];
        for (dx, dy, share) in [
            (0, 0, (1.0 - across) * (1.0 - down)),
            (1, 0, across * (1.0 - down)),
            (0, 1, (1.0 - across) * down),
            (1, 1, across * down),
        ] {
            let p = self.near(x0 as isize + dx, y0 as isize + dy);
            for (sum, p) in sum.iter_mut().zip(p) {
                *sum += p * share;
            }
        }
        sum
    }

    /// Blurred with a Gaussian of `sigma` px.
    fn blurred(&self, sigma: f32) -> Self {
        let reach = (sigma * 2.5).ceil() as isize;
        let weights: Vec<f32> = (-reach..=reach)
            .map(|at| (-(at * at) as f32 / (2.0 * sigma * sigma)).exp())
            .collect();
        let total: f32 = weights.iter().sum();
        let along = |from: &Self, [dx, dy]: [isize; 2]| {
            let px = rows(from.w, from.h, |x, y| {
                let mut sum = [0.0; 3];
                for (weight, at) in weights.iter().zip(-reach..=reach) {
                    let p = from.near(x as isize + dx * at, y as isize + dy * at);
                    for (sum, p) in sum.iter_mut().zip(p) {
                        *sum += p * weight / total;
                    }
                }
                sum
            });
            Self { px, ..*from }
        };
        along(&along(self, [1, 0]), [0, 1])
    }

    /// Made smaller, `[w, h]`: each pixel the mean of those it takes the place of.
    fn reduced(&self, [w, h]: [usize; 2]) -> Self {
        let [kx, ky] = [self.w as f32 / w as f32, self.h as f32 / h as f32];
        let px = rows(w, h, |x, y| {
            let part = |at: usize, k: f32, end: usize| {
                let from = (at as f32 * k).round() as usize;
                let to = ((at + 1) as f32 * k).round() as usize;
                from.min(end - 1)..to.clamp(from + 1, end.max(from + 1))
            };
            let mut sum = [0.0; 3];
            let mut count = 0.0;
            for row in part(y, ky, self.h) {
                for column in part(x, kx, self.w) {
                    let p = self.near(column as isize, row as isize);
                    for (sum, p) in sum.iter_mut().zip(p) {
                        *sum += p;
                    }
                    count += 1.0;
                }
            }
            sum.map(|v| v / count)
        });
        Self { w, h, px }
    }

    /// Resized to `[w, h]` with a Catmull-Rom spline.
    fn resized(&self, [w, h]: [usize; 2]) -> Self {
        let cubic = |t: f32| {
            let t = t.abs();
            if t < 1.0 {
                1.5 * t * t * t - 2.5 * t * t + 1.0
            } else if t < 2.0 {
                -0.5 * t * t * t + 2.5 * t * t - 4.0 * t + 2.0
            } else {
                0.0
            }
        };
        let [kx, ky] = [self.w as f32 / w as f32, self.h as f32 / h as f32];
        let px = rows(w, h, |x, y| {
            let at = [(x as f32 + 0.5) * kx - 0.5, (y as f32 + 0.5) * ky - 0.5];
            let base = at.map(|at| at.floor() as isize);
            let mut sum = [0.0; 3];
            for dy in -1..=2 {
                let across = cubic(at[1] - (base[1] + dy) as f32);
                for dx in -1..=2 {
                    let weight = across * cubic(at[0] - (base[0] + dx) as f32);
                    let p = self.near(base[0] + dx, base[1] + dy);
                    for (sum, p) in sum.iter_mut().zip(p) {
                        *sum += p * weight;
                    }
                }
            }
            sum.map(|v| v.clamp(0.0, 1.0))
        });
        Self { w, h, px }
    }

    /// Half as large; where `hole` is set does not count, unless a whole block is.
    fn halved(&self, hole: &[bool]) -> (Self, Vec<bool>) {
        let (w, h) = (self.w / 2, self.h / 2);
        let mut px = Vec::with_capacity(w * h);
        let mut holes = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let (mut known, mut all, mut count) = ([0.0; 3], [0.0; 3], 0.0);
                for at in [[0, 0], [1, 0], [0, 1], [1, 1]] {
                    let index = (y * 2 + at[1]) * self.w + x * 2 + at[0];
                    for channel in 0..3 {
                        all[channel] += self.px[index][channel] / 4.0;
                        if !hole[index] {
                            known[channel] += self.px[index][channel];
                        }
                    }
                    count += if hole[index] { 0.0 } else { 1.0 };
                }
                holes.push(count < 1.5);
                px.push(if count > 0.0 {
                    known.map(|v| v / count)
                } else {
                    all
                });
            }
        }
        (Self { w, h, px }, holes)
    }
}

fn byte(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// A value for each pixel of a picture, made on every core.
fn rows<T: Send + Copy + Default>(
    w: usize,
    h: usize,
    make: impl Fn(usize, usize) -> T + Sync,
) -> Vec<T> {
    let mut made = vec![T::default(); w * h];
    let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
    let share = h.div_ceil(cores).max(1);
    std::thread::scope(|scope| {
        for (part, chunk) in made.chunks_mut(share * w).enumerate() {
            let make = &make;
            scope.spawn(move || {
                for (index, value) in chunk.iter_mut().enumerate() {
                    *value = make(index % w, part * share + index / w);
                }
            });
        }
    });
    made
}

// ---------------------------------------------------------------- painting over

/// Half a patch's side less the middle (px).
const PATCH: isize = 3;
/// How far up or down a patch may come from, a share of the picture's height: the far
/// ground is finer than the near one.
const FAR_ROWS: f32 = 0.085;
/// The lowest row the ground is seen in, a share of the height.
const LAST_ROW: f32 = 0.78;
/// How much worse a patch seems that has been used once more than its share (squared
/// difference a value).
const USED_AGAIN: f32 = 0.004;
/// How near to its own place nothing is copied: this part of the doubled picture's width.
const APART: isize = 36;
/// From here on (a share of the picture's width) patches are copied turned over.
const TURNED_FROM: f32 = 0.575;

/// `picture` with `hole` painted over with patches of the rest of it but for what is
/// `barred`, as they are or turned over left to right.
fn fill(picture: &Picture, hole: &[bool], barred: &[bool]) -> Picture {
    let (known, hole, barred) = (
        doubled(&picture.px, picture.w),
        doubled(hole, picture.w),
        doubled(barred, picture.w),
    );
    let known = Picture {
        w: picture.w * 2,
        h: picture.h,
        px: known,
    };
    let mut levels = vec![(known, hole, barred)];
    while levels.len() < 6 {
        let (last, holes, barred) = &levels[levels.len() - 1];
        if last.h < 70 {
            break;
        }
        let (small, small_holes) = last.halved(holes);
        let small_barred = (0..small.w * small.h)
            .map(|index| barred[(index / small.w * last.w + index % small.w) * 2])
            .collect();
        levels.push((small, small_holes, small_barred));
    }
    let mut found: Option<(Picture, Vec<[isize; 2]>)> = None;
    while let Some((known, hole, barred)) = levels.pop() {
        let (mut now, mut nearest) = match &found {
            None => (diffused(&known, &hole), Vec::new()),
            Some((small, nearest)) => {
                let large = small.resized([known.w, known.h]);
                let mut now = known.clone();
                for (index, hole) in hole.iter().enumerate() {
                    if *hole {
                        now.px[index] = large.px[index];
                    }
                }
                let nearest = (0..known.w * known.h)
                    .map(|index| {
                        let (x, y) = (index % known.w, index / known.w);
                        let (sx, sy) = ((x / 2).min(small.w - 1), (y / 2).min(small.h - 1));
                        let [fx, fy] = nearest[sy * small.w + sx];
                        [fx * 2 + (x % 2) as isize, fy * 2 + (y % 2) as isize]
                    })
                    .collect();
                (now, nearest)
            }
        };
        let mut random = Random(0x2545_f491_4f6c_dd1d);
        let task = Task::new(&known, &hole, &barred);
        let rounds = 3 + 3 * levels.len().min(4);
        for _ in 0..rounds {
            task.search(&now, &mut nearest, &mut random);
            now = task.vote(&now, &nearest);
        }
        if levels.is_empty() {
            now = task.sewn(&now, &nearest);
        }
        println!("  painted over at {}x{}", known.w / 2, known.h);
        found = Some((now, nearest));
    }
    let filled = found.map_or_else(|| picture.clone(), |(filled, _)| filled);
    let px = (0..picture.w * picture.h)
        .map(|index| filled.px[index / picture.w * filled.w + index % picture.w])
        .collect();
    Picture { px, ..*picture }
}

/// A picture's rows, each followed by itself turned over.
fn doubled<T: Copy>(values: &[T], w: usize) -> Vec<T> {
    values
        .chunks(w)
        .flat_map(|row| row.iter().chain(row.iter().rev()).copied())
        .collect()
}

/// A first guess: the known colors run into the hole.
fn diffused(known: &Picture, hole: &[bool]) -> Picture {
    let mut now = known.clone();
    for _ in 0..600 {
        let next = rows(now.w, now.h, |x, y| {
            let index = y * now.w + x;
            if !hole[index] {
                return known.px[index];
            }
            let (x, y) = (x as isize, y as isize);
            let mut sum = [0.0; 3];
            for [dx, dy] in [[1, 0], [-1, 0], [0, 1], [0, -1]] {
                for (sum, p) in sum.iter_mut().zip(now.near(x + dx, y + dy)) {
                    *sum += p / 4.0;
                }
            }
            sum
        });
        now.px = next;
    }
    now
}

struct Random(u64);

impl Random {
    /// A number in 0..`below`.
    fn below(&mut self, below: isize) -> isize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 20) % below.max(1) as u64) as isize
    }
}

/// Painting over the holes of one size of the picture.
struct Task<'a> {
    known: &'a Picture,
    hole: &'a [bool],
    /// Whether a patch about this pixel touches a hole, and whether one may be copied
    /// from here (it is whole and touches none).
    wanted: Vec<bool>,
    whole: Vec<bool>,
    rows: isize,
    /// How often each patch would be used if all were as often.
    share: f32,
}

impl<'a> Task<'a> {
    fn new(known: &'a Picture, hole: &'a [bool], barred: &'a [bool]) -> Self {
        // The turned half is only copied from.
        let own = known.w / 2;
        let (w, h) = (known.w as isize, known.h as isize);
        let touches = rows(known.w, known.h, |x, y| {
            let (x, y) = (x as isize, y as isize);
            (-PATCH..=PATCH).any(|dy| {
                (-PATCH..=PATCH).any(|dx| {
                    let (x, y) = (x + dx, y + dy);
                    x >= 0 && y >= 0 && x < w && y < h && hole[(y * w + x) as usize]
                })
            })
        });
        let whole = rows(known.w, known.h, |x, y| {
            let (cx, cy) = (x as isize, y as isize);
            !touches[y * known.w + x]
                && !barred[y * known.w + x]
                && (cx + PATCH < own as isize || cx - PATCH >= own as isize)
                && cx >= PATCH
                && cy >= PATCH
                && cx < w - PATCH
                && cy < h - PATCH
        });
        let wanted: Vec<bool> = (touches.into_iter().enumerate())
            .map(|(index, touches)| touches && index % known.w < own)
            .collect();
        let count = |of: &[bool]| of.iter().filter(|one| **one).count() as f32;
        Self {
            known,
            hole,
            share: count(&wanted) / count(&whole).max(1.0),
            wanted,
            whole,
            rows: ((h as f32 * FAR_ROWS) as isize).max(5),
        }
    }

    /// The row whose ground is like that of the row `y`: at the foot, where the frames
    /// cover all, a little higher up.
    fn row(&self, y: isize) -> isize {
        y.min((self.known.h as f32 * LAST_ROW) as isize)
    }

    /// Whether what is about `x`, `y` may be painted with the patch about `fx`, `fy`.
    fn may(&self, [x, y]: [isize; 2], [fx, fy]: [isize; 2]) -> bool {
        let (w, h) = (self.known.w as isize, self.known.h as isize);
        // Never beside itself: a stone and its reflection side by side catch the eye.
        let beside = (fx.min(w - 1 - fx) - x).abs() < w / APART;
        // Copied as they are at the left, turned over at the right: no patch meets its
        // reflection.
        let turned = fx >= w / 2;
        let turning = x as f32 >= w as f32 / 2.0 * TURNED_FROM;
        !beside
            && turned == turning
            && fx >= 0
            && fy >= 0
            && fx < w
            && fy < h
            && (fy - self.row(y)).abs() <= self.rows
            && self.whole[(fy * w + fx) as usize]
    }

    /// How much the patch of `now` about `x`, `y` differs from the known one about
    /// `from`; gives up past `best`.
    fn cost(&self, now: &Picture, [x, y]: [isize; 2], from: [isize; 2], best: f32) -> f32 {
        let mut sum = 0.0;
        for dy in -PATCH..=PATCH {
            for dx in -PATCH..=PATCH {
                let a = now.near(x + dx, y + dy);
                let b =
                    self.known.px[((from[1] + dy) * self.known.w as isize + from[0] + dx) as usize];
                for channel in 0..3 {
                    sum += (a[channel] - b[channel]).powi(2);
                }
            }
            if sum >= best {
                return f32::MAX;
            }
        }
        sum
    }

    /// Finds each wanted patch's nearest known one, from those found before.
    fn search(&self, now: &Picture, nearest: &mut Vec<[isize; 2]>, random: &mut Random) {
        let (w, h) = (self.known.w as isize, self.known.h as isize);
        if nearest.is_empty() {
            *nearest = vec![NOWHERE; (w * h) as usize];
        }
        let mut costs = vec![f32::MAX; (w * h) as usize];
        // How often each pixel is in a patch that is used.
        let mut used = vec![0.0_f32; (w * h) as usize];
        let area = ((2 * PATCH + 1) * (2 * PATCH + 1)) as f32;
        let mark = |used: &mut Vec<f32>, [x, y]: [isize; 2], by: f32| {
            for dy in -PATCH..=PATCH {
                for dx in -PATCH..=PATCH {
                    // A stone turned over is the same stone.
                    let x = (x + dx).min(w - 1 - x - dx);
                    used[((y + dy) * w + x) as usize] += by / area;
                }
            }
        };
        let worn = |used: &[f32], [x, y]: [isize; 2]| {
            let times = used[(y * w + x.min(w - 1 - x)) as usize] / (2.0 * self.share).max(0.4);
            (times - 1.0).max(0.0) * USED_AGAIN * 3.0 * area
        };
        for y in 0..h {
            for x in 0..w {
                let index = (y * w + x) as usize;
                if !self.wanted[index] {
                    continue;
                }
                if !self.may([x, y], nearest[index]) {
                    nearest[index] = self.anywhere([x, y], random);
                }
                if nearest[index] != NOWHERE {
                    costs[index] = self.cost(now, [x, y], nearest[index], f32::MAX);
                    mark(&mut used, nearest[index], 1.0);
                }
            }
        }
        for pass in 0..4 {
            let step: isize = if pass % 2 == 0 { 1 } else { -1 };
            let along = |at: isize, size: isize| if step > 0 { at } else { size - 1 - at };
            for y in (0..h).map(|row| along(row, h)) {
                for x in (0..w).map(|column| along(column, w)) {
                    let index = (y * w + x) as usize;
                    if !self.wanted[index] {
                        continue;
                    }
                    let mut best = (nearest[index], costs[index]);
                    if best.0 != NOWHERE {
                        mark(&mut used, best.0, -1.0);
                        best.1 += worn(&used, best.0);
                    }
                    let mut attempt = |from: [isize; 2]| {
                        if self.may([x, y], from) {
                            let worn = worn(&used, from);
                            let cost = self.cost(now, [x, y], from, best.1 - worn);
                            if cost < best.1 - worn {
                                best = (from, cost + worn);
                            }
                        }
                        best.0
                    };
                    // What its neighbors found, a step on.
                    for [dx, dy] in [[step, 0], [0, step]] {
                        let (nx, ny) = (x - dx, y - dy);
                        if (0..w).contains(&nx) && (0..h).contains(&ny) {
                            let beside = nearest[(ny * w + nx) as usize];
                            if beside != NOWHERE {
                                attempt([beside[0] + dx, beside[1] + dy]);
                            }
                        }
                    }
                    // And about the best one so far, nearer and nearer.
                    let mut reach = w / 2;
                    while reach >= 1 {
                        let about = attempt(NOWHERE);
                        attempt([
                            about[0] - reach + random.below(2 * reach + 1),
                            about[1] - reach + random.below(2 * reach + 1),
                        ]);
                        reach /= 2;
                    }
                    nearest[index] = best.0;
                    if best.0 != NOWHERE {
                        costs[index] = best.1 - worn(&used, best.0);
                        mark(&mut used, best.0, 1.0);
                    }
                }
            }
        }
    }

    /// A patch that may be copied to `x`, `y`, any one.
    fn anywhere(&self, [x, y]: [isize; 2], random: &mut Random) -> [isize; 2] {
        for _ in 0..1000 {
            let from = [
                random.below(self.known.w as isize),
                self.row(y) - self.rows + random.below(2 * self.rows + 1),
            ];
            if self.may([x, y], from) {
                return from;
            }
        }
        NOWHERE
    }

    /// The picture made of the patches found: each pixel of a hole out of all those that
    /// cover it, the nearest finds telling the most.
    fn vote(&self, now: &Picture, nearest: &[[isize; 2]]) -> Picture {
        let (w, h) = (self.known.w as isize, self.known.h as isize);
        let costs = rows(self.known.w, self.known.h, |x, y| {
            let index = y * self.known.w + x;
            if self.wanted[index] && nearest[index] != NOWHERE {
                self.cost(now, [x as isize, y as isize], nearest[index], f32::MAX)
            } else {
                f32::MAX
            }
        });
        let px = rows(self.known.w, self.known.h, |x, y| {
            let index = y * self.known.w + x;
            if !self.hole[index] {
                return self.known.px[index];
            }
            let (x, y) = (x as isize, y as isize);
            let covering = || {
                (-PATCH..=PATCH)
                    .flat_map(|dy| (-PATCH..=PATCH).map(move |dx| [dx, dy]))
                    .filter(|[dx, dy]| (0..w).contains(&(x + dx)) && (0..h).contains(&(y + dy)))
                    .map(|[dx, dy]| (dx, dy, ((y + dy) * w + x + dx) as usize))
                    .filter(|&(_, _, at)| costs[at] < f32::MAX)
            };
            let best = covering().fold(f32::MAX, |best, (_, _, at)| best.min(costs[at]));
            if best == f32::MAX {
                return now.px[index];
            }
            let spread = (best * 0.4).max(1e-3);
            let (mut sum, mut total) = ([0.0; 3], 0.0);
            for (dx, dy, at) in covering() {
                let weight = (-(costs[at] - best) / spread).exp();
                let from = nearest[at];
                let p = self.known.px[((from[1] - dy) * w + from[0] - dx) as usize];
                for (sum, p) in sum.iter_mut().zip(p) {
                    *sum += p * weight;
                }
                total += weight;
            }
            if total > 0.0 {
                sum.map(|v| v / total)
            } else {
                now.px[index]
            }
        });
        Picture { px, ..*self.known }
    }

    /// The picture with each pixel of a hole copied whole from its find, so that nothing
    /// is blurred, and the finds' shades evened out along their seams (a Poisson
    /// equation: the slopes are kept, not the values).
    fn sewn(&self, now: &Picture, nearest: &[[isize; 2]]) -> Picture {
        const PASSES: usize = 1200;
        let (w, h) = (self.known.w, self.known.h);
        let copied = |x: isize, y: isize, dx: isize, dy: isize| {
            // The pixel beside `x`, `y` as the find of `x`, `y` has it.
            let from = nearest[y as usize * w + x as usize];
            self.known.near(from[0] + dx, from[1] + dy)
        };
        const WAYS: [[isize; 2]; 4] = [[1, 0], [-1, 0], [0, 1], [0, -1]];
        let sewing =
            |index: usize| self.hole[index] && index % w < w / 2 && nearest[index] != NOWHERE;
        // How each pixel is to differ from the four about it.
        let slopes: Vec<[f32; 3]> = rows(w, h, |x, y| {
            let mut sum = [0.0; 3];
            if !sewing(y * w + x) {
                return sum;
            }
            let (x, y) = (x as isize, y as isize);
            let mid = copied(x, y, 0, 0);
            for [dx, dy] in WAYS {
                let (nx, ny) = (x + dx, y + dy);
                if nx < 0 || ny < 0 || nx >= (w / 2) as isize || ny >= h as isize {
                    continue;
                }
                let beside = copied(x, y, dx, dy);
                let theirs = sewing(ny as usize * w + nx as usize)
                    .then(|| (copied(nx, ny, -dx, -dy), copied(nx, ny, 0, 0)));
                for channel in 0..3 {
                    let own = mid[channel] - beside[channel];
                    sum[channel] += theirs.map_or(own, |(mid, beside)| {
                        (own + mid[channel] - beside[channel]) / 2.0
                    });
                }
            }
            sum
        });
        let mut made = now.clone();
        for (index, p) in made.px.iter_mut().enumerate() {
            if sewing(index) {
                *p = copied((index % w) as isize, (index / w) as isize, 0, 0);
            }
        }
        for _ in 0..PASSES {
            // Red pixels, then black ones, over-relaxed.
            for color in 0..2 {
                for y in 0..h {
                    for x in ((y + color) % 2..w / 2).step_by(2) {
                        let index = y * w + x;
                        if !sewing(index) {
                            continue;
                        }
                        let (mut sum, mut count) = (slopes[index], 0.0);
                        for [dx, dy] in WAYS {
                            let (nx, ny) = (x as isize + dx, y as isize + dy);
                            if nx < 0 || ny < 0 || nx >= (w / 2) as isize || ny >= h as isize {
                                continue;
                            }
                            let beside = made.px[ny as usize * w + nx as usize];
                            for (sum, beside) in sum.iter_mut().zip(beside) {
                                *sum += beside;
                            }
                            count += 1.0;
                        }
                        for (value, sum) in made.px[index].iter_mut().zip(sum) {
                            *value += 1.85 * (sum / count - *value);
                        }
                    }
                }
            }
        }
        for value in &mut made.px {
            *value = value.map(|v| v.clamp(0.0, 1.0));
        }
        made
    }
}

/// Where nothing was found.
const NOWHERE: [isize; 2] = [-1, -1];

// ---------------------------------------------------------------- enlarging

/// `picture` enlarged to `size`, its edges as sharp as they were.
fn enlarged(picture: &Picture, size: [usize; 2]) -> Picture {
    /// How many steps the edges are drawn together, and how far each goes.
    const STEPS: usize = 6;
    const STEP: f32 = 0.25;
    let k = size[0] as f32 / picture.w as f32;
    let smooth = picture.resized(size);
    let mut sharp = smooth.clone();
    for _ in 0..STEPS {
        sharp = drawn_together(&sharp, 0.45 * k, 1.5 * k, STEP);
    }
    // The strokes of the sharp one, the shades of the smooth one.
    let px = rows(size[0], size[1], |x, y| {
        let index = y * size[0] + x;
        let mut p = [0.0; 3];
        for (channel, p) in p.iter_mut().enumerate() {
            *p = 0.6 * sharp.px[index][channel] + 0.4 * smooth.px[index][channel];
        }
        p
    });
    let made = Picture { px, ..smooth };
    // What the enlarging took from the finest strokes, back.
    let soft = made.blurred(0.8 * k);
    let px = made
        .px
        .iter()
        .zip(&soft.px)
        .map(|(p, soft)| {
            let mut out = [0.0; 3];
            for channel in 0..3 {
                let more = (p[channel] - soft[channel]).clamp(-0.08, 0.08);
                out[channel] = (p[channel] + 0.45 * more).clamp(0.0, 1.0);
            }
            out
        })
        .collect();
    Picture { px, ..made }
}

/// One step of a coherence-enhancing shock filter (Weickert): across the strokes, dark
/// spreads on the dark side of an edge and light on the light one. `fine` is the size of
/// the noise it does not see, `wide` how far a stroke's way is told from.
fn drawn_together(picture: &Picture, fine: f32, wide: f32, step: f32) -> Picture {
    let light = |p: [f32; 3]| 0.3 * p[0] + 0.59 * p[1] + 0.11 * p[2];
    let seen = picture.blurred(fine);
    let at = |x: isize, y: isize| light(seen.near(x, y));
    let slopes = rows(picture.w, picture.h, |x, y| {
        let (x, y) = (x as isize, y as isize);
        let dx = (at(x + 1, y) - at(x - 1, y)) / 2.0;
        let dy = (at(x, y + 1) - at(x, y - 1)) / 2.0;
        [dx * dx, dx * dy, dy * dy]
    });
    let ways = Picture {
        px: slopes,
        ..*picture
    }
    .blurred(wide);
    let px = rows(picture.w, picture.h, |x, y| {
        let index = y * picture.w + x;
        let [a, b, c] = ways.px[index];
        // The way across the stroke: the tensor's main axis.
        let turn = 0.5 * (2.0 * b).atan2(a - c);
        let (sin, cos) = turn.sin_cos();
        let (x, y) = (x as isize, y as isize);
        let m = at(x, y);
        let xx = at(x + 1, y) - 2.0 * m + at(x - 1, y);
        let yy = at(x, y + 1) - 2.0 * m + at(x, y - 1);
        let xy = (at(x + 1, y + 1) - at(x + 1, y - 1) - at(x - 1, y + 1) + at(x - 1, y - 1)) / 4.0;
        let bend = cos * cos * xx + 2.0 * cos * sin * xy + sin * sin * yy;
        // Flat ground stays as it is.
        let force = -(bend * 400.0).clamp(-1.0, 1.0) * step;
        let mid = picture.px[index];
        let [left, right, up, down] =
            [[-1, 0], [1, 0], [0, -1], [0, 1]].map(|[dx, dy]| picture.near(x + dx, y + dy));
        let mut out = mid;
        for channel in 0..3 {
            let m = mid[channel];
            let [l, r, u, d] = [left, right, up, down].map(|p| p[channel]);
            // Upwind: only from the side it grows from.
            let slope = |a: f32, b: f32| {
                if force > 0.0 {
                    (a - m).max(b - m).max(0.0)
                } else {
                    (m - a).max(m - b).max(0.0)
                }
            };
            let steep = slope(l, r).hypot(slope(u, d));
            out[channel] = (m + force * steep).clamp(0.0, 1.0);
        }
        out
    });
    Picture { px, ..*picture }
}
