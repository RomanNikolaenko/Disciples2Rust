//! The hero's equipment over the dimmed map (see [`super::items`]), opened by
//! "Equipment" on the squad screen (see [`super::squad_view`]). On the left, the four
//! places the hero wears items in; on the right, its bag, a page at a time. A click on an
//! item in the bag puts it on (what was worn there goes into the bag), a click on a worn
//! one takes it off; a change the squad's leadership forbids is refused with the reason.
//! A click on a healing potion lists the squad in the places' stead: a click on one of
//! its wounded drinks it there (a click on the potion again puts it back); other potions
//! and scrolls are for battle. Over both, the hero as its items leave it: health,
//! damage, initiative, armor and movement. "Back" returns to the squad screen.
//!
//! UI coordinates are 1920x1080 reference pixels on the centered canvas (see
//! [`widgets::canvas_origin`]).

use super::battle::{Effect, Side};
use super::battle_view::draw_frame;
use super::figure::Figure;
use super::items::{self, Item, PLACES, Use};
use super::squad::Member;
use crate::engine::render::ui_renderer::{LabelId, TextAlign, TextStyle, UiFrame, UiRenderer};
use crate::engine::ui::geometry::Rect;
use crate::engine::ui::hit::{Hit, HitShape, HitTarget, topmost_hit};
use crate::game::locale::Language;
use crate::game::menus::widgets::{
    self, FlatButton, STONE_BUTTON_SIZE, StoneButton, UiKit, canvas_origin, canvas_scaled, palette,
    push_flat,
};

/// Pointer ids from the base: "Back", the bag's "Previous" and "Next", the worn places,
/// the bag's rows on the page, then the squad's members a potion may heal.
const BACK: usize = 0;
const PREVIOUS: usize = 1;
const NEXT: usize = 2;
const FIRST_PLACE: usize = 3;
const FIRST_ROW: usize = FIRST_PLACE + PLACES.len();
/// The bag's rows on a page.
const BAG_ROWS: usize = 6;
const FIRST_MEMBER: usize = FIRST_ROW + BAG_ROWS;
/// The most a squad holds: its hero and five units.
const MEMBERS: usize = 6;
pub const IDS: usize = FIRST_MEMBER + MEMBERS;

const TITLE: &str = "EQUIPMENT";
const WORN: &str = "Worn";
const BAG: &str = "Bag";
const EMPTY: &str = "Empty";
const EMPTY_BAG: &str = "The bag is empty";
const HINT: &str = "Click an item in the bag to wear or drink it, or a worn one to take it off";
const HEAL_WHOM: &str = "Heal whom?";
const HEAL_HINT: &str = "Click a wounded fighter to heal, or the potion again to put it away";
const BACK_TEXT: &str = "Back";
const PREVIOUS_TEXT: &str = "Previous";
const NEXT_TEXT: &str = "Next";

// Reference layout.
const CENTER_X: f32 = 960.0;
/// Top, height and text size of the title, the hero's name and level, its stats and the
/// columns' headers.
const TITLE_ROW: [f32; 3] = [92.0, 64.0, 46.0];
const HERO_ROW: [f32; 3] = [160.0, 36.0, 26.0];
const STATS_ROW: [f32; 3] = [200.0, 30.0, 19.0];
const HEADER_ROW: [f32; 3] = [252.0, 32.0, 22.0];
/// The middles of the worn column and of the bag's, and their width.
const WORN_X: f32 = 620.0;
const BAG_X: f32 = 1300.0;
const COLUMN: f32 = 600.0;
const COLUMNS_TOP: f32 = 296.0;
/// A worn place's card and the gap between; in it the place's slot, the item's name and
/// what it gives (top, height and text size).
const PLACE_HEIGHT: f32 = 100.0;
const PLACE_GAP: f32 = 14.0;
const SLOT_LINE: [f32; 3] = [8.0, 24.0, 16.0];
const NAME_LINE: [f32; 3] = [32.0, 34.0, 24.0];
const BOOST_LINE: [f32; 3] = [66.0, 26.0, 18.0];
/// A bag's row and the gap between; in it the item's name, and its slot and boost.
const ROW_HEIGHT: f32 = 66.0;
const ROW_GAP: f32 = 10.0;
const ROW_NAME: [f32; 3] = [4.0, 32.0, 22.0];
const ROW_DETAIL: [f32; 3] = [36.0, 26.0, 17.0];
/// The page buttons under the bag (and the page between them).
const PAGE_TOP: f32 = 760.0;
const PAGE_BUTTON: [f32; 2] = [200.0, 38.0];
const HINT_ROW: [f32; 3] = [896.0, 30.0, 20.0];
const BACK_TOP: f32 = 950.0;

const CARD_FILL: [u8; 4] = [16, 13, 11, 235];
const EMPTY_FILL: [u8; 4] = [10, 8, 7, 170];
const EMPTY_BORDER: [u8; 4] = [60, 45, 27, 255];
const HOVER_BORDER: [u8; 4] = [190, 140, 86, 255];
const REFUSED: [u8; 4] = [226, 120, 96, 255];

/// What the world screen has to act on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GearEvent {
    Back,
    /// Put on the bag's item at this index.
    Wear(usize),
    /// Take off the item worn at this place (of [`PLACES`]).
    TakeOff(usize),
    /// Drink the healing potion at this index of the bag for this member of the squad.
    Drink {
        index: usize,
        member: Member,
    },
}

/// One of the squad as the potion's list shows it: who, its name, health and whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct MemberRow {
    member: Member,
    name: &'static str,
    health: u32,
    whole: u32,
}

impl MemberRow {
    fn wounded(&self) -> bool {
        self.health < self.whole
    }
}

pub struct GearView {
    open: bool,
    base: usize,
    language: Language,
    title: LabelId,
    hero: LabelId,
    stats: LabelId,
    worn_header: LabelId,
    bag_header: LabelId,
    page_label: LabelId,
    hint: LabelId,
    empty_bag: LabelId,
    /// Per worn place: its slot, the item's name and what it gives.
    slots: [LabelId; PLACES.len()],
    names: [LabelId; PLACES.len()],
    boosts: [LabelId; PLACES.len()],
    /// Per bag row: the item's name, and its slot and what it gives.
    row_names: [LabelId; BAG_ROWS],
    row_details: [LabelId; BAG_ROWS],
    /// Per member a potion may heal: its name, and its health.
    member_names: [LabelId; MEMBERS],
    member_details: [LabelId; MEMBERS],
    /// Texts the labels show now, in [`Self::labels`] order.
    shown: Vec<String>,
    back: StoneButton,
    previous: FlatButton,
    next: FlatButton,
    /// The bag's page shown, from 0.
    page: usize,
    /// As last refreshed: which places have an item, what each item in the bag is for,
    /// and the squad.
    filled: [bool; PLACES.len()],
    bag_len: usize,
    bag_uses: Vec<Use>,
    members: Vec<MemberRow>,
    /// The healing potion chosen (its index in the bag): the squad is listed.
    healing: Option<usize>,
    /// Why the last change was refused, until the next click.
    refused: Option<&'static str>,
    scale: f32,
    origin: [f32; 2],
    viewport: [f32; 2],
}

impl GearView {
    /// Pointer ids run from `base`, [`IDS`] of them (see [`Self::hit_test`]).
    pub fn new(renderer: &mut UiRenderer, language: Language, base: usize) -> Self {
        let centered = TextStyle::CENTERED;
        let bold = TextStyle {
            bold: true,
            align: TextAlign::Center,
        };
        let back = StoneButton::new(renderer, BACK_TEXT, true);
        back.relabel(renderer, language);
        let page_button = |renderer: &mut UiRenderer, text| {
            let mut button = FlatButton::new(renderer);
            button.set_text(renderer, language.tr(text));
            button.size = PAGE_BUTTON;
            button
        };
        let previous = page_button(renderer, PREVIOUS_TEXT);
        let next = page_button(renderer, NEXT_TEXT);
        let mut view = Self {
            open: false,
            base,
            language,
            title: renderer.create_label(language.tr(TITLE), bold),
            hero: renderer.create_label("", centered),
            stats: renderer.create_label("", centered),
            worn_header: renderer.create_label("", bold),
            bag_header: renderer.create_label("", bold),
            page_label: renderer.create_label("", centered),
            hint: renderer.create_label("", centered),
            empty_bag: renderer.create_label(language.tr(EMPTY_BAG), centered),
            slots: [(); PLACES.len()].map(|_| renderer.create_label("", centered)),
            names: [(); PLACES.len()].map(|_| renderer.create_label("", bold)),
            boosts: [(); PLACES.len()].map(|_| renderer.create_label("", centered)),
            row_names: [(); BAG_ROWS].map(|_| renderer.create_label("", bold)),
            row_details: [(); BAG_ROWS].map(|_| renderer.create_label("", centered)),
            member_names: [(); MEMBERS].map(|_| renderer.create_label("", bold)),
            member_details: [(); MEMBERS].map(|_| renderer.create_label("", centered)),
            shown: Vec::new(),
            back,
            previous,
            next,
            page: 0,
            filled: [false; PLACES.len()],
            bag_len: 0,
            bag_uses: Vec::new(),
            members: Vec::new(),
            healing: None,
            refused: None,
            scale: 1.0,
            origin: [0.0; 2],
            viewport: [0.0; 2],
        };
        view.shown = vec![String::new(); view.labels().count()];
        view
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Opens over the squad screen at the bag's first page; refresh it and lay it out
    /// again before the next frame.
    pub fn open(&mut self) {
        self.open = true;
        self.page = 0;
        self.refused = None;
        self.healing = None;
        self.back.reset_animation();
        self.previous.reset_animation();
        self.next.reset_animation();
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    /// A change was refused for `reason` (a text to translate).
    pub fn refuse(&mut self, reason: &'static str) {
        self.refused = Some(reason);
    }

    /// What the hero wears and carries now, and its squad: what the places and rows
    /// answer to, and the pages (kept on one the bag still reaches).
    pub fn refresh(&mut self, figure: &Figure) {
        let gear = &figure.gear;
        self.filled = gear.worn().map(|worn| worn.is_some());
        self.bag_len = gear.bag().len();
        self.bag_uses.clear();
        self.bag_uses
            .extend(gear.bag().iter().map(|item| item.kind));
        self.members.clear();
        self.members.push(MemberRow {
            member: Member::Leader,
            name: figure.kind().name,
            health: figure.health,
            whole: figure.max_health(),
        });
        let units = figure.squad.units().iter().enumerate();
        self.members
            .extend(units.take(MEMBERS - 1).map(|(index, unit)| MemberRow {
                member: Member::Unit(index),
                name: unit.kind.name,
                health: unit.health,
                whole: unit.max_health(),
            }));
        if self.healing.is_some_and(|index| !self.heals(index)) {
            self.healing = None;
        }
        self.page = self.page.min(pages(self.bag_len) - 1);
        self.previous.enabled = self.page > 0;
        self.next.enabled = self.page + 1 < pages(self.bag_len);
    }

    pub fn layout(&mut self, scale: f32, viewport: [f32; 2], kit: &UiKit) {
        self.scale = scale;
        self.viewport = viewport;
        self.origin = canvas_origin(scale, viewport);
        let [w, h] = STONE_BUTTON_SIZE;
        let rect = self.at(CENTER_X - w / 2.0, BACK_TOP, w, h);
        self.back.place(rect, &kit.button);
        let [w, h] = PAGE_BUTTON;
        let left = BAG_X - COLUMN / 2.0;
        self.previous.place(self.at(left, PAGE_TOP, w, h));
        self.next.place(self.at(left + COLUMN - w, PAGE_TOP, w, h));
    }

    /// "Back", the page buttons when the bag has more than a page, the worn items and
    /// the bag's rows on the page, from the id base given to [`Self::new`].
    pub fn hit_test(&self, x: f32, y: f32, kit: &UiKit) -> Hit {
        let back = self.back.hit_target(self.base + BACK, &kit.button);
        let paged = pages(self.bag_len) > 1;
        let page_buttons = [
            self.previous.hit_target(self.base + PREVIOUS),
            self.next.hit_target(self.base + NEXT),
        ]
        .into_iter()
        .filter(|_| paged);
        let healing = self.healing.is_some();
        let members = self
            .members
            .iter()
            .enumerate()
            .filter(|_| healing)
            .map(|(row, member)| HitTarget {
                id: self.base + FIRST_MEMBER + row,
                shape: HitShape::Rectangle(self.member_rect(row)),
                interactive: member.wounded(),
            });
        let places = (0..PLACES.len())
            .filter(|&place| self.filled[place] && !healing)
            .map(|place| HitTarget {
                id: self.base + FIRST_PLACE + place,
                shape: HitShape::Rectangle(self.place_rect(place)),
                interactive: true,
            });
        let rows = (0..self.rows_on_page()).map(|row| HitTarget {
            id: self.base + FIRST_ROW + row,
            shape: HitShape::Rectangle(self.row_rect(row)),
            interactive: true,
        });
        topmost_hit(
            std::iter::once(back)
                .chain(page_buttons)
                .chain(places)
                .chain(rows)
                .chain(members),
            x,
            y,
        )
    }

    /// What a click on `id` (from [`Self::hit_test`]) asks for, if anything; the page
    /// buttons turn the bag's page here.
    pub fn click(&mut self, id: Option<usize>) -> Option<GearEvent> {
        self.refused = None;
        let local = id?.checked_sub(self.base)?;
        match local {
            BACK => Some(GearEvent::Back),
            PREVIOUS => {
                self.page = self.page.saturating_sub(1);
                None
            }
            NEXT => {
                if self.page + 1 < pages(self.bag_len) {
                    self.page += 1;
                }
                None
            }
            _ if (FIRST_PLACE..FIRST_ROW).contains(&local) => {
                let place = local - FIRST_PLACE;
                (self.filled[place] && self.healing.is_none()).then_some(GearEvent::TakeOff(place))
            }
            _ if (FIRST_ROW..FIRST_MEMBER).contains(&local) => {
                let row = local - FIRST_ROW;
                if row >= self.rows_on_page() {
                    return None;
                }
                let index = self.page * BAG_ROWS + row;
                match self.bag_uses.get(index)? {
                    Use::Worn(..) => {
                        self.healing = None;
                        Some(GearEvent::Wear(index))
                    }
                    // A click on the chosen potion puts it back.
                    Use::Supply(Effect::Heal(_)) => {
                        self.healing = (self.healing != Some(index)).then_some(index);
                        None
                    }
                    Use::Supply(_) => {
                        self.refused = Some(items::IN_BATTLE_ONLY);
                        None
                    }
                }
            }
            _ => {
                let row = local.checked_sub(FIRST_MEMBER)?;
                let index = self.healing?;
                let member = self.members.get(row)?;
                if !member.wounded() {
                    return None;
                }
                self.healing = None;
                Some(GearEvent::Drink {
                    index,
                    member: member.member,
                })
            }
        }
    }

    /// Whether the bag's item at `index` is a healing potion.
    fn heals(&self, index: usize) -> bool {
        matches!(self.bag_uses.get(index), Some(Use::Supply(Effect::Heal(_))))
    }

    pub fn animate(&mut self, hovered: Option<usize>, pressed: Option<usize>, dt: f32) {
        let back = Some(self.base + BACK);
        self.back.animate(hovered == back, pressed == back, dt);
        let previous = Some(self.base + PREVIOUS);
        self.previous
            .animate(hovered == previous, pressed == previous, dt);
        let next = Some(self.base + NEXT);
        self.next.animate(hovered == next, pressed == next, dt);
    }

    /// Draws `figure`'s equipment over the map; `hovered` is the pointer's target.
    pub fn draw(
        &mut self,
        renderer: &mut UiRenderer,
        frame: &mut UiFrame,
        kit: &UiKit,
        figure: &Figure,
        hovered: Option<usize>,
    ) {
        if !self.open {
            return;
        }
        let scale = self.scale;
        let language = self.language;
        let gear = &figure.gear;
        push_flat(
            &mut frame.group_sprites,
            kit,
            Rect::new(0.0, 0.0, self.viewport[0], self.viewport[1]),
            palette::OVERLAY,
        );

        // Texts: set again only when they change.
        let fighter = figure.fighter(Side::Player);
        let on_page: Vec<&'static Item> = gear
            .bag()
            .iter()
            .skip(self.page * BAG_ROWS)
            .take(BAG_ROWS)
            .copied()
            .collect();
        let mut texts = vec![
            language.reached_level(language.tr(figure.kind().name), figure.rank.level),
            language.hero_stats(
                [figure.health, fighter.max_health],
                fighter.damage,
                fighter.initiative,
                fighter.armor,
                figure.move_points(),
            ),
            format!("{}: {}", language.tr(BAG), gear.bag().len()),
            format!("{} / {}", self.page + 1, pages(gear.bag().len())),
            language
                .tr(self.refused.unwrap_or(if self.healing.is_some() {
                    HEAL_HINT
                } else {
                    HINT
                }))
                .to_owned(),
            language
                .tr(if self.healing.is_some() {
                    HEAL_WHOM
                } else {
                    WORN
                })
                .to_owned(),
        ];
        texts.extend(
            PLACES
                .iter()
                .map(|slot| language.tr(slot.name()).to_owned()),
        );
        texts.extend(gear.worn().iter().map(|worn| match worn {
            Some(item) => language.tr(item.name).to_owned(),
            None => language.tr(EMPTY).to_owned(),
        }));
        texts.extend(gear.worn().iter().map(|worn| match worn {
            Some(item) => use_text(item, language),
            None => String::new(),
        }));
        let row_text = |row: usize, text: fn(&'static Item, Language) -> String| {
            on_page
                .get(row)
                .map_or_else(String::new, |item| text(item, language))
        };
        texts.extend((0..BAG_ROWS).map(|row| row_text(row, |item, l| l.tr(item.name).to_owned())));
        texts.extend((0..BAG_ROWS).map(|row| row_text(row, detail)));
        let member = |row: usize| self.members.get(row).filter(|_| self.healing.is_some());
        texts.extend((0..MEMBERS).map(|row| {
            member(row).map_or_else(String::new, |member| language.tr(member.name).to_owned())
        }));
        texts.extend((0..MEMBERS).map(|row| {
            member(row).map_or_else(String::new, |member| {
                language.health(member.health, member.whole)
            })
        }));
        let labels: Vec<LabelId> = self.labels().collect();
        for ((label, text), shown) in labels.into_iter().zip(&texts).zip(&mut self.shown) {
            if text != shown {
                renderer.set_label_text(label, text);
                shown.clone_from(text);
            }
        }

        let text_size = |size: f32| (size * scale).round();
        let row = |[top, h, _]: [f32; 3]| self.at(CENTER_X - 760.0, top, 1520.0, h);
        let header = |x: f32| self.at(x - COLUMN / 2.0, HEADER_ROW[0], COLUMN, HEADER_ROW[1]);
        for (label, rect, size, color) in [
            (self.title, row(TITLE_ROW), TITLE_ROW[2], palette::TEXT),
            (self.hero, row(HERO_ROW), HERO_ROW[2], palette::HEADING),
            (self.stats, row(STATS_ROW), STATS_ROW[2], palette::TEXT),
            (
                self.worn_header,
                header(WORN_X),
                HEADER_ROW[2],
                palette::HEADING,
            ),
            (
                self.bag_header,
                header(BAG_X),
                HEADER_ROW[2],
                palette::HEADING,
            ),
            (
                self.hint,
                row(HINT_ROW),
                HINT_ROW[2],
                if self.refused.is_some() {
                    REFUSED
                } else {
                    palette::TEXT_DISABLED
                },
            ),
        ] {
            widgets::push_label(frame, label, rect, text_size(size), color, true);
        }

        let is_hovered = |id: usize| hovered == Some(self.base + id);
        let shown_places = if self.healing.is_some() {
            0
        } else {
            PLACES.len()
        };
        for (row, member) in self.members.iter().enumerate() {
            if self.healing.is_none() {
                break;
            }
            let wounded = member.wounded();
            let border = match (wounded, is_hovered(FIRST_MEMBER + row)) {
                (true, true) => HOVER_BORDER,
                (true, false) => palette::ROW_LINE,
                (false, _) => EMPTY_BORDER,
            };
            draw_frame(frame, kit, self.member_rect(row), scale, border, CARD_FILL);
            let top = self.row_top(row);
            let (name_color, detail_color) = if wounded {
                (palette::HEADING, palette::TEXT)
            } else {
                (palette::TEXT_DISABLED, palette::TEXT_DISABLED)
            };
            for (label, line, color) in [
                (self.member_names[row], ROW_NAME, name_color),
                (self.member_details[row], ROW_DETAIL, detail_color),
            ] {
                let rect = self.in_column(WORN_X, top + line[0], line[1]);
                widgets::push_label(frame, label, rect, text_size(line[2]), color, true);
            }
        }
        for (place, worn) in gear.worn().iter().enumerate().take(shown_places) {
            let rect = self.place_rect(place);
            let (border, fill) = match worn {
                Some(_) if is_hovered(FIRST_PLACE + place) => (HOVER_BORDER, CARD_FILL),
                Some(_) => (palette::ROW_LINE, CARD_FILL),
                None => (EMPTY_BORDER, EMPTY_FILL),
            };
            draw_frame(frame, kit, rect, scale, border, fill);
            let top = self.place_top(place);
            let name_color = if worn.is_some() {
                palette::HEADING
            } else {
                palette::TEXT_DISABLED
            };
            for (label, line, color) in [
                (self.slots[place], SLOT_LINE, palette::TEXT_DISABLED),
                (self.names[place], NAME_LINE, name_color),
                (self.boosts[place], BOOST_LINE, palette::TEXT),
            ] {
                let rect = self.in_column(WORN_X, top + line[0], line[1]);
                widgets::push_label(frame, label, rect, text_size(line[2]), color, true);
            }
        }

        if on_page.is_empty() {
            let rect = self.in_column(BAG_X, COLUMNS_TOP + ROW_NAME[0], ROW_NAME[1]);
            let size = text_size(ROW_NAME[2]);
            widgets::push_label(
                frame,
                self.empty_bag,
                rect,
                size,
                palette::TEXT_DISABLED,
                true,
            );
        }
        for row in 0..on_page.len() {
            let border = if self.healing == Some(self.page * BAG_ROWS + row) {
                palette::HEADING
            } else if is_hovered(FIRST_ROW + row) {
                HOVER_BORDER
            } else {
                palette::ROW_LINE
            };
            draw_frame(frame, kit, self.row_rect(row), scale, border, CARD_FILL);
            let top = self.row_top(row);
            for (label, line, color) in [
                (self.row_names[row], ROW_NAME, palette::HEADING),
                (self.row_details[row], ROW_DETAIL, palette::TEXT),
            ] {
                let rect = self.in_column(BAG_X, top + line[0], line[1]);
                widgets::push_label(frame, label, rect, text_size(line[2]), color, true);
            }
        }
        if pages(gear.bag().len()) > 1 {
            self.previous.draw(frame, kit, scale);
            self.next.draw(frame, kit, scale);
            let rect = self.in_column(BAG_X, PAGE_TOP, PAGE_BUTTON[1]);
            let size = text_size(HINT_ROW[2]);
            widgets::push_label(frame, self.page_label, rect, size, palette::TEXT, true);
        }
        self.back.draw(frame, &kit.button, scale);
    }

    /// The labels whose texts change, in the order [`Self::draw`] lists their texts.
    fn labels(&self) -> impl Iterator<Item = LabelId> + use<> {
        [
            self.hero,
            self.stats,
            self.bag_header,
            self.page_label,
            self.hint,
            self.worn_header,
        ]
        .into_iter()
        .chain(self.slots)
        .chain(self.names)
        .chain(self.boosts)
        .chain(self.row_names)
        .chain(self.row_details)
        .chain(self.member_names)
        .chain(self.member_details)
    }

    fn rows_on_page(&self) -> usize {
        self.bag_len
            .saturating_sub(self.page * BAG_ROWS)
            .min(BAG_ROWS)
    }

    fn place_top(&self, place: usize) -> f32 {
        COLUMNS_TOP + place as f32 * (PLACE_HEIGHT + PLACE_GAP)
    }

    fn row_top(&self, row: usize) -> f32 {
        COLUMNS_TOP + row as f32 * (ROW_HEIGHT + ROW_GAP)
    }

    fn place_rect(&self, place: usize) -> Rect {
        self.in_column(WORN_X, self.place_top(place), PLACE_HEIGHT)
    }

    fn row_rect(&self, row: usize) -> Rect {
        self.in_column(BAG_X, self.row_top(row), ROW_HEIGHT)
    }

    /// A member of the squad a potion may heal, in the places' column.
    fn member_rect(&self, row: usize) -> Rect {
        self.in_column(WORN_X, self.row_top(row), ROW_HEIGHT)
    }

    /// A band of the column around `middle` (reference px), `h` high from `top`.
    fn in_column(&self, middle: f32, top: f32, h: f32) -> Rect {
        self.at(middle - COLUMN / 2.0, top, COLUMN, h)
    }

    fn at(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        canvas_scaled(self.scale, self.origin, x, y, w, h)
    }
}

/// The bag's pages: at least one, even empty.
fn pages(items: usize) -> usize {
    items.div_ceil(BAG_ROWS).max(1)
}

/// What an item is and what it gives or does: "Amulet · Armor +10%", "Potion · Heals
/// 50".
fn detail(item: &'static Item, language: Language) -> String {
    format!(
        "{} · {}",
        language.tr(item.kind_name()),
        use_text(item, language)
    )
}

/// What an item gives (worn) or does (used up).
fn use_text(item: &'static Item, language: Language) -> String {
    match item.kind {
        Use::Worn(_, boost) => language.boost(boost),
        Use::Supply(effect) => language.effect(effect),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::world::items;

    #[test]
    fn every_text_is_translated() {
        for text in [
            TITLE,
            WORN,
            BAG,
            EMPTY,
            EMPTY_BAG,
            HINT,
            HEAL_WHOM,
            HEAL_HINT,
            BACK_TEXT,
            PREVIOUS_TEXT,
            NEXT_TEXT,
        ] {
            assert!(crate::game::locale::is_translated(text), "{text}");
        }
        let stone = items::named("warding_stone").unwrap();
        assert_eq!(detail(stone, Language::English), "Amulet · Armor +10%");
        assert_eq!(detail(stone, Language::Ukrainian), "Амулет · Броня +10%");
        let might = items::named("draught_of_might").unwrap();
        assert_eq!(
            detail(might, Language::English),
            "Potion · Blows +25% for 3 turns"
        );
        assert_eq!(
            detail(might, Language::Ukrainian),
            "Зілля · Удари +25% на 3 ходи"
        );
    }

    #[test]
    fn the_bag_pages_by_rows() {
        assert_eq!(pages(0), 1);
        assert_eq!(pages(BAG_ROWS), 1);
        assert_eq!(pages(BAG_ROWS + 1), 2);
    }

    #[test]
    fn the_columns_fit_between_the_headers_and_the_hint() {
        const {
            let worn = COLUMNS_TOP + PLACES.len() as f32 * (PLACE_HEIGHT + PLACE_GAP);
            let bag = COLUMNS_TOP + BAG_ROWS as f32 * (ROW_HEIGHT + ROW_GAP);
            // The squad, listed in the places' stead, fits where they do.
            let members = COLUMNS_TOP + MEMBERS as f32 * (ROW_HEIGHT + ROW_GAP);
            assert!(members < HINT_ROW[0]);
            assert!(COLUMNS_TOP > HEADER_ROW[0] + HEADER_ROW[1]);
            assert!(worn < HINT_ROW[0]);
            assert!(bag < PAGE_TOP);
            assert!(PAGE_TOP + PAGE_BUTTON[1] < HINT_ROW[0]);
            assert!(HINT_ROW[0] + HINT_ROW[1] < BACK_TOP);
            assert!(BOOST_LINE[0] + BOOST_LINE[1] <= PLACE_HEIGHT);
            assert!(ROW_DETAIL[0] + ROW_DETAIL[1] <= ROW_HEIGHT);
            // The columns stand apart, within the canvas.
            assert!(WORN_X + COLUMN / 2.0 < BAG_X - COLUMN / 2.0);
            assert!(WORN_X - COLUMN / 2.0 > 0.0 && BAG_X + COLUMN / 2.0 < 1920.0);
        }
    }
}
