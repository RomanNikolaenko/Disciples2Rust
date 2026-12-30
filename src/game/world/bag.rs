//! What a hero wears and carries, as its window shows it (see [`super::hero_window`]):
//! the items worn in the round places beside the hero, and those in the bag under it,
//! each with its picture. The bag has no bottom: past what shows at once it scrolls, a
//! row at a time. The item pointed at tells what it is, what it gives and how it is used.
//!
//! What a click or a drop does is told in [`super::squad_view`]. The places and the
//! bag's cells are painted in the window's own picture (drawn by `tools/ui`, whose
//! geometry the numbers here repeat); of its ten round places the four a hero wears
//! items in are used (see [`PLACES`]).

use super::battle::Effect;
use super::hero_window::CORNER;
use super::items::{Gear, Item, PLACES, Slot, Use};
use crate::engine::render::ui_renderer::{LabelId, TextAlign, TextStyle, UiFrame, UiRenderer};
use crate::engine::ui::geometry::Rect;
use crate::engine::ui::hit::{HitShape, HitTarget};
use crate::game::locale::Language;
use crate::game::menus::gothic::{self, Picture, fitted};
use crate::game::menus::widgets::{self, UiKit, canvas_scaled, palette, push_flat};

/// The middles of the round places in the window, in the order of their signs
/// ([`gothic::push_sign`]), and which of them each of [`PLACES`] is: the sword's, the
/// cuirass's and the two at the top. (Nothing goes to the others yet.)
const ROUND: [[f32; 2]; 10] = [
    [1001.0, 146.0],
    [1151.0, 146.0],
    [870.0, 232.0],
    [1282.0, 232.0],
    [858.0, 392.0],
    [1294.0, 392.0],
    [870.0, 556.0],
    [1282.0, 556.0],
    [938.0, 710.0],
    [1214.0, 710.0],
];
const ROUND_OF: [usize; PLACES.len()] = [3, 5, 0, 1];
/// How far a round place's floor reaches from its middle, and the sides of an item's
/// picture and of a sign there.
const FLOOR: f32 = 47.0;
const WORN_SIDE: f32 = 98.0;
const SIGN_SIDE: f32 = 88.0;
/// The bag's cells: the first one's corner, the step to the next, a side, and how many to
/// a row and rows show.
const CELLS: [f32; 2] = [62.0, 863.0];
const STEP: f32 = 74.0;
const CELL: f32 = 69.0;
const COLUMNS: usize = 13;
const ROWS: usize = 2;
const SHOWN: usize = COLUMNS * ROWS;
/// The rail beside them, with what slides on it: its middle, top and foot, how wide the
/// slide is and the least it is long; and how far from its middle a click finds it.
const RAIL: [f32; 3] = [1034.0, 894.0, 976.0];
const SLIDE: [f32; 2] = [10.0, 20.0];
const RAIL_REACH: f32 = 14.0;

/// Pointer ids: the places, the cells shown, and the rail's two halves.
const FIRST_CELL: usize = PLACES.len();
const EARLIER: usize = FIRST_CELL + SHOWN;
const LATER: usize = EARLIER + 1;
pub const IDS: usize = LATER + 1;

/// The item pointed at is told of beside it: how wide that is, its lines (the first's
/// top, each one's height and its text's size: the name, what it is, how it is used and
/// whether it goes into battle), the room under them and how far it stands from the item.
const TOLD_WIDTH: f32 = 400.0;
const TOLD_TOP: f32 = 16.0;
const TOLD_LINES: [[f32; 2]; 4] = [[32.0, 23.0], [28.0, 18.0], [24.0, 16.0], [24.0, 16.0]];
const TOLD_FOOT: f32 = 14.0;
const TOLD_GAP: f32 = 14.0;
/// Its panel's edge (to its picture's own).
const TOLD_BORDER: f32 = 0.42;

/// Lights: under a place or a cell something may be dropped on, the same pointed at, and
/// under an item merely pointed at.
const LIGHT_OPEN: [u8; 4] = [206, 150, 66, 120];
const LIGHT_AIMED: [u8; 4] = [255, 206, 112, 190];
const LIGHT_POINTED: [u8; 4] = [150, 176, 190, 130];

const WEAR_HOW: &str = "Double-click it or drag it onto the hero to put it on";
const OFF_HOW: &str = "Double-click it or drag it into the bag to take it off";
pub const HEAL_HOW: &str = "Drag it onto a wounded fighter";
const TAKEN: &str = "It goes into battle with the hero";
const LEFT: &str = "Two kinds go into battle: drag it before them";

/// The items to wear by their keys, in the order of their pictures.
const PICTURED: [&str; 8] = [
    "tempered_sword",
    "dawnsteel_blade",
    "riveted_hauberk",
    "bastion_plate",
    "wayfarer_charm",
    "quickening_locket",
    "seal_of_command",
    "warding_stone",
];

/// What of it the pointer is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    /// A place items are worn in.
    Worn(usize),
    /// The bag's cell of this index, whether an item lies there or not.
    Bag(usize),
    /// The rail's upper half, and its lower.
    Earlier,
    Later,
}

pub struct Bag {
    language: Language,
    /// The first row shown.
    row: usize,
    told: [LabelId; TOLD_LINES.len()],
    /// Texts the labels show now.
    shown: [String; TOLD_LINES.len()],
    scale: f32,
    origin: [f32; 2],
}

impl Bag {
    pub fn new(renderer: &mut UiRenderer, language: Language) -> Self {
        Self {
            language,
            row: 0,
            told: [true, false, false, false].map(|bold| {
                let align = TextAlign::Center;
                gothic::label(renderer, "", TextStyle { bold, align })
            }),
            shown: Default::default(),
            scale: 1.0,
            origin: [0.0; 2],
        }
    }

    pub fn layout(&mut self, scale: f32, origin: [f32; 2]) {
        self.scale = scale;
        self.origin = origin;
    }

    /// Shows the bag from its beginning.
    pub fn open(&mut self) {
        self.row = 0;
    }

    /// Scrolls `rows` down (up if negative) a bag of `items` items.
    pub fn scroll(&mut self, rows: i32, items: usize) {
        let row = i64::try_from(self.row).unwrap_or(0) + i64::from(rows);
        let last = last_row(items);
        self.row = usize::try_from(row.max(0)).map_or(last, |row| row.min(last));
    }

    /// The places, the cells and the rail, with ids from `base`.
    pub fn hit_targets(&self, base: usize) -> Vec<HitTarget<'static>> {
        let places = (0..PLACES.len()).map(|place| HitShape::Ellipse(self.place_rect(place)));
        let cells = (0..SHOWN).map(|cell| HitShape::Rectangle(self.cell_rect(cell)));
        let [x, top, foot] = RAIL;
        let half = (foot - top) / 2.0;
        let rail = [top, top + half].map(|top| {
            let [left, wide] = [x - RAIL_REACH, 2.0 * RAIL_REACH];
            HitShape::Rectangle(self.at(left, top, wide, half))
        });
        (places.chain(cells).chain(rail))
            .enumerate()
            .map(move |(id, shape)| HitTarget {
                id: base + id,
                shape,
                interactive: true,
            })
            .collect()
    }

    /// What the pointer id `local` (from its base) stands for.
    pub fn spot(&self, local: usize) -> Option<Spot> {
        match local {
            EARLIER => Some(Spot::Earlier),
            LATER => Some(Spot::Later),
            _ if local < FIRST_CELL => Some(Spot::Worn(local)),
            _ if local < EARLIER => Some(Spot::Bag(self.row * COLUMNS + local - FIRST_CELL)),
            _ => None,
        }
    }

    /// Where something let go at the screen position (`x`, `y`) would land: on a place,
    /// or at an index of the bag (the gaps between its cells are theirs too).
    pub fn landing(&self, x: f32, y: f32) -> Option<Spot> {
        let place =
            (0..PLACES.len()).find(|&at| HitShape::Ellipse(self.place_rect(at)).contains(x, y));
        if let Some(place) = place {
            return Some(Spot::Worn(place));
        }
        let bag = self.bag_rect();
        if !bag.contains(x, y) {
            return None;
        }
        let part = |at: f32, from: f32, long: f32, parts: usize| {
            (((at - from) / long * parts as f32) as usize).min(parts - 1)
        };
        let column = part(x, bag.x, bag.w, COLUMNS);
        let row = part(y, bag.y, bag.h, ROWS);
        Some(Spot::Bag((self.row + row) * COLUMNS + column))
    }

    /// Draws `gear` over the window's picture. `pointed` is what the pointer is on;
    /// `away` the item dragged, out of its place; `open` tells what it may be dropped on.
    pub fn draw(
        &self,
        frame: &mut UiFrame,
        kit: &UiKit,
        gear: &Gear,
        pointed: Option<Spot>,
        away: Option<Spot>,
        open: impl Fn(Spot) -> bool,
    ) {
        let art = &kit.gothic;
        // What comes from the bag may always go back into it: that lights up only where
        // the pointer is.
        let carried = matches!(away, Some(Spot::Bag(_)));
        let light = |spot: Spot, item: bool| match (open(spot), pointed == Some(spot)) {
            (true, true) => Some(LIGHT_AIMED),
            (true, false) if matches!(spot, Spot::Bag(_)) && (carried || item) => None,
            (true, false) => Some(LIGHT_OPEN),
            (false, true) if item && away.is_none() => Some(LIGHT_POINTED),
            _ => None,
        };
        for (round, &middle) in ROUND.iter().enumerate() {
            let place = ROUND_OF.iter().position(|&of| of == round);
            let bare = place.is_none_or(|place| {
                away == Some(Spot::Worn(place)) || gear.worn()[place].is_none()
            });
            if bare {
                let rect = self.round_rect(middle, SIGN_SIDE);
                gothic::push_sign(&mut frame.group_sprites, art, rect, round);
            }
        }
        for (place, worn) in gear.worn().iter().enumerate() {
            let spot = Spot::Worn(place);
            let item = worn.filter(|_| away != Some(spot));
            let rect = self.place_rect(place);
            if let Some(color) = light(spot, item.is_some()) {
                gothic::push_spot(&mut frame.group_sprites, art, rect, color);
            }
            if let Some(item) = item {
                let rect = self.round_rect(ROUND[ROUND_OF[place]], WORN_SIDE);
                gothic::push_picture(&mut frame.group_sprites, art, rect, picture_of(item));
            }
        }
        for cell in 0..SHOWN {
            let index = self.row * COLUMNS + cell;
            let spot = Spot::Bag(index);
            let item = gear.bag().get(index).filter(|_| away != Some(spot));
            let rect = self.cell_rect(cell);
            if let Some(color) = light(spot, item.is_some()) {
                gothic::push_spot(&mut frame.group_sprites, art, rect, color);
            }
            if let Some(item) = item {
                gothic::push_picture(&mut frame.group_sprites, art, rect, picture_of(item));
            }
        }

        // The slide shows only when there is somewhere to go.
        let rows = rows(gear.bag().len());
        if rows > ROWS {
            let [x, top, foot] = RAIL;
            let [wide, least] = SLIDE;
            let long = (foot - top) * ROWS as f32 / rows as f32;
            let long = long.max(least);
            let gone = self.row as f32 / (rows - ROWS) as f32;
            let top = top + gone.min(1.0) * (foot - top - long);
            let rect = self.at(x - wide / 2.0, top, wide, long);
            let rim = self.scale.round().max(1.0);
            let sprites = &mut frame.group_sprites;
            push_flat(sprites, kit, gothic::grown(rect, rim), [20, 15, 9, 255]);
            push_flat(sprites, kit, rect, [150, 112, 58, 255]);
            let shine = Rect {
                w: (rect.w * 0.35).round(),
                ..rect
            };
            push_flat(sprites, kit, shine, [226, 190, 128, 170]);
        }
    }

    /// The item dragged, under the pointer at (`x`, `y`), over everything.
    pub fn draw_dragged(&self, frame: &mut UiFrame, kit: &UiKit, item: &Item, [x, y]: [f32; 2]) {
        let art = &kit.gothic;
        let side = (WORN_SIDE * self.scale).round();
        let rect = Rect::new(x - side / 2.0, y - side / 2.0, side, side);
        let sprites = &mut frame.overlay_sprites;
        gothic::push_spot(sprites, art, gothic::grown(rect, 0.15 * side), LIGHT_OPEN);
        gothic::push_picture(sprites, art, rect, picture_of(item));
    }

    /// Tells of the item of `gear` at `spot`, if one is there, beside it and over
    /// everything.
    pub fn tell(
        &mut self,
        renderer: &mut UiRenderer,
        frame: &mut UiFrame,
        kit: &UiKit,
        gear: &Gear,
        spot: Spot,
    ) {
        let (item, beside) = match spot {
            Spot::Worn(place) => (
                gear.worn().get(place).copied().flatten(),
                self.place_rect(place),
            ),
            Spot::Bag(index) => (
                gear.bag().get(index).copied(),
                self.cell_rect(index.saturating_sub(self.row * COLUMNS)),
            ),
            Spot::Earlier | Spot::Later => return,
        };
        let Some(item) = item else {
            return;
        };
        let texts = told(item, matches!(spot, Spot::Worn(_)), gear, self.language);
        for ((label, text), shown) in self.told.into_iter().zip(&texts).zip(&mut self.shown) {
            if text != shown {
                renderer.set_label_text(label, text);
                shown.clone_from(text);
            }
        }

        let scale = self.scale;
        let size = |reference: f32| (reference * scale).round();
        let high: f32 = (TOLD_LINES.iter().zip(&texts))
            .filter(|(_, text)| !text.is_empty())
            .map(|([high, _], _)| high)
            .sum();
        let [wide, high] = [TOLD_WIDTH, TOLD_TOP + high + TOLD_FOOT].map(size);
        // Over the item, or under it where the window's edge is near; within the window.
        let window = self.at(0.0, 0.0, gothic::HERO[0], gothic::HERO[1]);
        let gap = size(TOLD_GAP);
        let above = beside.y - gap - high;
        let y = if above >= window.y {
            above
        } else {
            beside.y + beside.h + gap
        };
        let x = (beside.x + beside.w / 2.0 - wide / 2.0)
            .min(window.x + window.w - wide - gap)
            .max(window.x + gap)
            .round();
        // (These pieces are drawn into the group layer: the overlay stands in for it.)
        std::mem::swap(&mut frame.group_sprites, &mut frame.overlay_sprites);
        std::mem::swap(&mut frame.group_labels, &mut frame.overlay_labels);
        let panel = Rect::new(x, y, wide, high);
        gothic::push_panel(frame, &kit.gothic, panel, scale, TOLD_BORDER);
        let colors = [gothic::GOLD, palette::TEXT, gothic::SILVER, gothic::SILVER];
        let mut top = y + size(TOLD_TOP);
        for (index, [line, text]) in TOLD_LINES.into_iter().enumerate() {
            if texts[index].is_empty() {
                continue;
            }
            let rect = Rect::new(x + gap, top, wide - 2.0 * gap, size(line));
            let text = fitted(size(text), &texts[index], rect.w * 1.15);
            widgets::push_label(frame, self.told[index], rect, text, colors[index], true);
            top += rect.h;
        }
        std::mem::swap(&mut frame.group_sprites, &mut frame.overlay_sprites);
        std::mem::swap(&mut frame.group_labels, &mut frame.overlay_labels);
    }

    fn at(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        canvas_scaled(self.scale, self.origin, CORNER[0] + x, CORNER[1] + y, w, h)
    }

    /// The floor of one of [`PLACES`].
    fn place_rect(&self, place: usize) -> Rect {
        self.round_rect(ROUND[ROUND_OF[place]], 2.0 * FLOOR)
    }

    /// The square of this `side` round the middle of a round place.
    fn round_rect(&self, [x, y]: [f32; 2], side: f32) -> Rect {
        self.at(x - side / 2.0, y - side / 2.0, side, side)
    }

    /// The `cell`th cell shown.
    fn cell_rect(&self, cell: usize) -> Rect {
        let [x, y] = CELLS;
        let (column, row) = ((cell % COLUMNS) as f32, (cell / COLUMNS) as f32);
        self.at(x + column * STEP, y + row * STEP, CELL, CELL)
    }

    /// All the cells shown, half a gap round them too.
    fn bag_rect(&self) -> Rect {
        let [x, y] = CELLS;
        let half = (STEP - CELL) / 2.0;
        let [wide, high] = [COLUMNS, ROWS].map(|cells| cells as f32 * STEP);
        self.at(x - half, y - half, wide, high)
    }
}

/// The rows of a bag of `items` items.
fn rows(items: usize) -> usize {
    items.div_ceil(COLUMNS)
}

/// The furthest it scrolls: its last row at the foot.
fn last_row(items: usize) -> usize {
    rows(items).saturating_sub(ROWS)
}

/// What is told of `item`, `worn` or in the bag of `gear`: its name, what it is and does,
/// how it is used and whether it goes into battle; empty where there is nothing to say.
fn told(item: &Item, worn: bool, gear: &Gear, language: Language) -> [String; TOLD_LINES.len()] {
    let (how, battle) = match item.kind {
        Use::Worn(..) if worn => (OFF_HOW, None),
        Use::Worn(..) => (WEAR_HOW, None),
        Use::Supply(effect) => {
            let how = if matches!(effect, Effect::Heal(_)) {
                HEAL_HOW
            } else {
                ""
            };
            let taken = gear.supplies().contains(&effect);
            (how, Some(if taken { TAKEN } else { LEFT }))
        }
    };
    let text = |text: &'static str| {
        if text.is_empty() {
            String::new()
        } else {
            language.tr(text).to_owned()
        }
    };
    [
        text(item.name),
        detail(item, language),
        text(how),
        text(battle.unwrap_or_default()),
    ]
}

/// What an item is and what it gives or does: "Amulet · Armor +10%", "Potion · Heals
/// 50".
fn detail(item: &Item, language: Language) -> String {
    let does = match item.kind {
        Use::Worn(_, boost) => language.boost(boost),
        Use::Supply(effect) => language.effect(effect),
    };
    format!("{} · {does}", language.tr(item.kind_name()))
}

/// An item's picture; one that has none of its own has that of the first of its kind.
fn picture_of(item: &Item) -> Picture {
    match item.kind {
        Use::Supply(effect) => Picture::Supply(supply_icon(effect)),
        Use::Worn(slot, _) => {
            let own = PICTURED.iter().position(|&key| key == item.key);
            Picture::Worn(own.unwrap_or(match slot {
                Slot::Weapon => 0,
                Slot::Armor => 2,
                Slot::Amulet => 4,
            }))
        }
    }
}

/// The place of a supply's picture in `assets/ui/gothic/supplies.webp`.
pub fn supply_icon(effect: Effect) -> usize {
    match effect {
        Effect::Heal(_) => 0,
        Effect::Cleanse => 1,
        Effect::Might(_) => 2,
        Effect::Ward(_) => 3,
        Effect::Fire(_) => 4,
        Effect::Storm(_) => 5,
        Effect::Bind => 6,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::world::items;

    #[test]
    fn every_text_is_translated() {
        for text in [WEAR_HOW, OFF_HOW, HEAL_HOW, TAKEN, LEFT] {
            assert!(crate::game::locale::is_translated(text), "{text}");
        }
        let detail = |key, language| detail(items::named(key).unwrap(), language);
        assert_eq!(
            detail("warding_stone", Language::English),
            "Amulet · Armor +10%"
        );
        assert_eq!(
            detail("warding_stone", Language::Ukrainian),
            "Амулет · Броня +10%"
        );
        assert_eq!(
            detail("draught_of_might", Language::English),
            "Potion · Blows +25% for 3 turns"
        );
        assert_eq!(
            detail("draught_of_might", Language::Ukrainian),
            "Зілля · Удари +25% на 3 ходи"
        );
    }

    #[test]
    fn a_supply_tells_whether_it_goes_into_battle() {
        let mut gear = Gear::default();
        let [heal, cure, fire, sword] = [
            "healing_draught",
            "purifying_draught",
            "scroll_of_fire",
            "tempered_sword",
        ]
        .map(|key| items::named(key).unwrap());
        for item in [heal, cure, fire, sword] {
            gear.carry(item);
        }
        let last = |item, worn| {
            let [.., how, battle] = told(item, worn, &gear, Language::English);
            [how, battle]
        };
        assert_eq!(last(heal, false), [HEAL_HOW, TAKEN]);
        assert_eq!(last(cure, false), ["", TAKEN]);
        assert_eq!(last(fire, false), ["", LEFT]);
        assert_eq!(last(sword, false), [WEAR_HOW, ""]);
        assert_eq!(last(sword, true), [OFF_HOW, ""]);
        assert!(LEFT.starts_with("Two") && items::SOCKETS == 2);
    }

    #[test]
    fn every_item_has_a_picture_of_its_own() {
        let mut found: Vec<Picture> = Vec::new();
        for item in items::all() {
            let picture = picture_of(item);
            assert!(!found.contains(&picture), "{}", item.key);
            found.push(picture);
            let own = item.slot().is_none() || PICTURED.contains(&item.key);
            assert!(own, "{}", item.key);
        }
    }

    #[test]
    fn a_long_bag_scrolls_to_its_last_row_and_no_further() {
        assert_eq!((last_row(0), last_row(SHOWN)), (0, 0));
        assert_eq!(last_row(SHOWN + 1), 1);
        assert_eq!(last_row(SHOWN + COLUMNS + 1), 2);
    }

    #[test]
    fn its_parts_lie_where_the_window_has_them_painted() {
        const {
            // The bag's rows, the rail beside them, then the buttons' corner (1086).
            let cells = CELLS[0] + (COLUMNS - 1) as f32 * STEP + CELL;
            assert!(cells < RAIL[0] - RAIL_REACH);
            assert!(RAIL[0] + RAIL_REACH < 1086.0);
            assert!(CELLS[1] + ROWS as f32 * STEP <= gothic::HERO[1] - 20.0);
            assert!(RAIL[1] > CELLS[1] && RAIL[2] < CELLS[1] + ROWS as f32 * STEP);
            assert!(FLOOR * 2.0 <= WORN_SIDE);
        }
        // The places lie within the hero's chamber or on its frame, apart from another.
        for (index, [x, y]) in ROUND.into_iter().enumerate() {
            assert!(x + FLOOR < gothic::HERO[0] && y - FLOOR > 0.0);
            for [other_x, other_y] in &ROUND[..index] {
                assert!((x - other_x).hypot(y - other_y) > 2.0 * FLOOR + 10.0);
            }
        }
    }
}
