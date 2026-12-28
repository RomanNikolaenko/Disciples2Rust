//! A merchant's stall over the dimmed map (see [`super::merchants`]), opened when a hero
//! of the player's stands on the merchant's tile. On the left, the merchant's wares with
//! their prices; on the right, the hero's bag with what the merchant pays for each, each
//! a page at a time. A click on a ware buys it (a ware the treasury cannot pay for shows
//! its price in red and takes no clicks); a click on an item of the bag sells it. Worn
//! items are taken off on the equipment screen first. "Back" or Esc returns to the map.
//!
//! UI coordinates are 1920x1080 reference pixels on the centered canvas (see
//! [`widgets::canvas_origin`]).

use super::battle_view::draw_frame;
use super::figure::Figure;
use super::items::{Item, Use};
use super::merchants::{self, Merchant};
use crate::engine::render::ui_renderer::{LabelId, TextAlign, TextStyle, UiFrame, UiRenderer};
use crate::engine::ui::geometry::Rect;
use crate::engine::ui::hit::{Hit, HitShape, HitTarget, topmost_hit};
use crate::game::locale::Language;
use crate::game::menus::widgets::{
    self, FlatButton, STONE_BUTTON_SIZE, StoneButton, UiKit, canvas_origin, canvas_scaled, palette,
    push_flat,
};

/// Pointer ids from the base: "Back", the wares' "Previous" and "Next", the bag's, then
/// the wares' rows on the page and the bag's.
const BACK: usize = 0;
const WARES_PREVIOUS: usize = 1;
const WARES_NEXT: usize = 2;
const BAG_PREVIOUS: usize = 3;
const BAG_NEXT: usize = 4;
const FIRST_WARE: usize = 5;
/// The rows of a column on a page.
const ROWS: usize = 6;
const FIRST_BAG: usize = FIRST_WARE + ROWS;
/// How many pointer ids the stall takes from its base.
pub const IDS: usize = FIRST_BAG + ROWS;

const TITLE: &str = "MERCHANT";
const WARES: &str = "Wares";
const BAG: &str = "Bag";
const SOLD_OUT: &str = "Nothing is left for sale";
const EMPTY_BAG: &str = "The bag is empty";
const HINT: &str = "Click a ware to buy it, or an item of the bag to sell it; worn items come off on the equipment screen";
const BACK_TEXT: &str = "Back";
const PREVIOUS_TEXT: &str = "Previous";
const NEXT_TEXT: &str = "Next";

// Reference layout.
const CENTER_X: f32 = 960.0;
/// Top, height and text size of the title, the treasury's gold, the hero and the
/// columns' headers.
const TITLE_ROW: [f32; 3] = [92.0, 64.0, 46.0];
const GOLD_ROW: [f32; 3] = [160.0, 36.0, 26.0];
const HERO_ROW: [f32; 3] = [200.0, 30.0, 19.0];
const HEADER_ROW: [f32; 3] = [252.0, 32.0, 22.0];
/// The middles of the wares' column and of the bag's, and their width.
const WARES_X: f32 = 620.0;
const BAG_X: f32 = 1300.0;
const COLUMN: f32 = 600.0;
const COLUMNS_TOP: f32 = 296.0;
/// A row and the gap between; in it the item's name, and what it is, does and costs.
const ROW_HEIGHT: f32 = 66.0;
const ROW_GAP: f32 = 10.0;
const ROW_NAME: [f32; 3] = [4.0, 32.0, 22.0];
const ROW_DETAIL: [f32; 3] = [36.0, 26.0, 17.0];
/// The page buttons under each column (and the page between them).
const PAGE_TOP: f32 = 760.0;
const PAGE_BUTTON: [f32; 2] = [200.0, 38.0];
const HINT_ROW: [f32; 3] = [896.0, 30.0, 20.0];
const BACK_TOP: f32 = 950.0;

const CARD_FILL: [u8; 4] = [16, 13, 11, 235];
const HOVER_BORDER: [u8; 4] = [190, 140, 86, 255];
const TOO_DEAR_BORDER: [u8; 4] = [60, 45, 27, 255];
const REFUSED: [u8; 4] = [226, 120, 96, 255];

/// What the world screen has to act on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MerchantEvent {
    Back,
    /// Buy the ware at this index of the stall.
    Buy(usize),
    /// Sell the item at this index of the hero's bag.
    Sell(usize),
}

/// One of the two columns: the stall's wares or the hero's bag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Column {
    Wares,
    Bag,
}

impl Column {
    fn middle(self) -> f32 {
        match self {
            Column::Wares => WARES_X,
            Column::Bag => BAG_X,
        }
    }
}

pub struct MerchantView {
    open: bool,
    base: usize,
    language: Language,
    title: LabelId,
    gold: LabelId,
    hero: LabelId,
    wares_header: LabelId,
    bag_header: LabelId,
    wares_page: LabelId,
    bag_page: LabelId,
    hint: LabelId,
    sold_out: LabelId,
    empty_bag: LabelId,
    /// Per row of each column: the item's name, and what it is, does and costs.
    ware_names: [LabelId; ROWS],
    ware_details: [LabelId; ROWS],
    bag_names: [LabelId; ROWS],
    bag_details: [LabelId; ROWS],
    /// Texts the labels show now, in [`Self::labels`] order.
    shown: Vec<String>,
    back: StoneButton,
    /// Per column: "Previous" and "Next".
    wares_buttons: [FlatButton; 2],
    bag_buttons: [FlatButton; 2],
    /// The page each column shows, from 0.
    wares_page_index: usize,
    bag_page_index: usize,
    /// As last refreshed: the stall's wares, the hero's bag, the hero and the gold.
    wares: Vec<&'static Item>,
    bag: Vec<&'static Item>,
    hero_text: String,
    treasury_gold: u32,
    /// What the last deal did (or why it was refused), until the next click.
    note: Option<(String, bool)>,
    scale: f32,
    origin: [f32; 2],
    viewport: [f32; 2],
}

impl MerchantView {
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
        let page_buttons = |renderer: &mut UiRenderer| {
            [
                page_button(renderer, PREVIOUS_TEXT),
                page_button(renderer, NEXT_TEXT),
            ]
        };
        let wares_buttons = page_buttons(renderer);
        let bag_buttons = page_buttons(renderer);
        let mut view = Self {
            open: false,
            base,
            language,
            title: renderer.create_label(language.tr(TITLE), bold),
            gold: renderer.create_label("", centered),
            hero: renderer.create_label("", centered),
            wares_header: renderer.create_label("", bold),
            bag_header: renderer.create_label("", bold),
            wares_page: renderer.create_label("", centered),
            bag_page: renderer.create_label("", centered),
            hint: renderer.create_label("", centered),
            sold_out: renderer.create_label(language.tr(SOLD_OUT), centered),
            empty_bag: renderer.create_label(language.tr(EMPTY_BAG), centered),
            ware_names: [(); ROWS].map(|_| renderer.create_label("", bold)),
            ware_details: [(); ROWS].map(|_| renderer.create_label("", centered)),
            bag_names: [(); ROWS].map(|_| renderer.create_label("", bold)),
            bag_details: [(); ROWS].map(|_| renderer.create_label("", centered)),
            shown: Vec::new(),
            back,
            wares_buttons,
            bag_buttons,
            wares_page_index: 0,
            bag_page_index: 0,
            wares: Vec::new(),
            bag: Vec::new(),
            hero_text: String::new(),
            treasury_gold: 0,
            note: None,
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

    /// Opens over the map at each column's first page; refresh it before the next
    /// frame.
    pub fn open(&mut self) {
        self.open = true;
        self.wares_page_index = 0;
        self.bag_page_index = 0;
        self.note = None;
        self.back.reset_animation();
        for button in self.wares_buttons.iter_mut().chain(&mut self.bag_buttons) {
            button.reset_animation();
        }
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    /// Shows what the last deal did (`refused`: why it was not made) under the columns.
    pub fn tell(&mut self, text: String, refused: bool) {
        self.note = Some((text, refused));
    }

    /// The stall's wares, the hero's bag and the treasury's `gold` now: what the rows
    /// answer to, and the pages (kept on one each column still reaches).
    pub fn refresh(&mut self, merchant: &Merchant, figure: &Figure, gold: u32) {
        self.wares.clear();
        self.wares.extend_from_slice(merchant.wares());
        self.bag.clear();
        self.bag.extend_from_slice(figure.gear.bag());
        self.hero_text = self
            .language
            .reached_level(self.language.tr(figure.kind().name), figure.rank.level);
        self.treasury_gold = gold;
        self.wares_page_index = self.wares_page_index.min(pages(self.wares.len()) - 1);
        self.bag_page_index = self.bag_page_index.min(pages(self.bag.len()) - 1);
        for (buttons, page, len) in [
            (
                &mut self.wares_buttons,
                self.wares_page_index,
                self.wares.len(),
            ),
            (&mut self.bag_buttons, self.bag_page_index, self.bag.len()),
        ] {
            buttons[0].enabled = page > 0;
            buttons[1].enabled = page + 1 < pages(len);
        }
    }

    pub fn layout(&mut self, scale: f32, viewport: [f32; 2], kit: &UiKit) {
        self.scale = scale;
        self.viewport = viewport;
        self.origin = canvas_origin(scale, viewport);
        let [w, h] = STONE_BUTTON_SIZE;
        let rect = self.at(CENTER_X - w / 2.0, BACK_TOP, w, h);
        self.back.place(rect, &kit.button);
        let [w, h] = PAGE_BUTTON;
        for (column, buttons) in [
            (Column::Wares, &mut self.wares_buttons),
            (Column::Bag, &mut self.bag_buttons),
        ] {
            let left = column.middle() - COLUMN / 2.0;
            let place = |x: f32| canvas_scaled(scale, self.origin, x, PAGE_TOP, w, h);
            buttons[0].place(place(left));
            buttons[1].place(place(left + COLUMN - w));
        }
    }

    /// "Back", a column's page buttons when it has more than a page, the wares the
    /// treasury can pay for and the bag's items on the page, from the id base given to
    /// [`Self::new`].
    pub fn hit_test(&self, x: f32, y: f32, kit: &UiKit) -> Hit {
        let back = self.back.hit_target(self.base + BACK, &kit.button);
        let paged = |len: usize| pages(len) > 1;
        let wares_buttons = [
            self.wares_buttons[0].hit_target(self.base + WARES_PREVIOUS),
            self.wares_buttons[1].hit_target(self.base + WARES_NEXT),
        ]
        .into_iter()
        .filter(|_| paged(self.wares.len()));
        let bag_buttons = [
            self.bag_buttons[0].hit_target(self.base + BAG_PREVIOUS),
            self.bag_buttons[1].hit_target(self.base + BAG_NEXT),
        ]
        .into_iter()
        .filter(|_| paged(self.bag.len()));
        let wares = self
            .on_page(Column::Wares)
            .iter()
            .enumerate()
            .map(|(row, item)| HitTarget {
                id: self.base + FIRST_WARE + row,
                shape: HitShape::Rectangle(self.row_rect(Column::Wares, row)),
                interactive: item.price <= self.treasury_gold,
            });
        let bag = (0..self.on_page(Column::Bag).len()).map(|row| HitTarget {
            id: self.base + FIRST_BAG + row,
            shape: HitShape::Rectangle(self.row_rect(Column::Bag, row)),
            interactive: true,
        });
        topmost_hit(
            std::iter::once(back)
                .chain(wares_buttons)
                .chain(bag_buttons)
                .chain(wares)
                .chain(bag),
            x,
            y,
        )
    }

    /// What a click on `id` (from [`Self::hit_test`]) asks for, if anything; the page
    /// buttons turn a column's page here.
    pub fn click(&mut self, id: Option<usize>) -> Option<MerchantEvent> {
        let local = id?.checked_sub(self.base)?;
        self.note = None;
        let (wares_pages, bag_pages) = (pages(self.wares.len()), pages(self.bag.len()));
        match local {
            BACK => Some(MerchantEvent::Back),
            WARES_PREVIOUS => turn(&mut self.wares_page_index, -1, wares_pages),
            WARES_NEXT => turn(&mut self.wares_page_index, 1, wares_pages),
            BAG_PREVIOUS => turn(&mut self.bag_page_index, -1, bag_pages),
            BAG_NEXT => turn(&mut self.bag_page_index, 1, bag_pages),
            _ if (FIRST_WARE..FIRST_BAG).contains(&local) => {
                let index = self.wares_page_index * ROWS + local - FIRST_WARE;
                let item = self.wares.get(index)?;
                (item.price <= self.treasury_gold).then_some(MerchantEvent::Buy(index))
            }
            _ if (FIRST_BAG..IDS).contains(&local) => {
                let index = self.bag_page_index * ROWS + local - FIRST_BAG;
                self.bag.get(index).map(|_| MerchantEvent::Sell(index))
            }
            _ => None,
        }
    }

    pub fn animate(&mut self, hovered: Option<usize>, pressed: Option<usize>, dt: f32) {
        let back = Some(self.base + BACK);
        self.back.animate(hovered == back, pressed == back, dt);
        let buttons = self.wares_buttons.iter_mut().chain(&mut self.bag_buttons);
        let ids = [WARES_PREVIOUS, WARES_NEXT, BAG_PREVIOUS, BAG_NEXT];
        for (button, id) in buttons.zip(ids) {
            let id = Some(self.base + id);
            button.animate(hovered == id, pressed == id, dt);
        }
    }

    /// Draws the stall over the map; `hovered` is the pointer's target.
    pub fn draw(
        &mut self,
        renderer: &mut UiRenderer,
        frame: &mut UiFrame,
        kit: &UiKit,
        hovered: Option<usize>,
    ) {
        if !self.open {
            return;
        }
        let scale = self.scale;
        let language = self.language;
        push_flat(
            &mut frame.group_sprites,
            kit,
            Rect::new(0.0, 0.0, self.viewport[0], self.viewport[1]),
            palette::OVERLAY,
        );

        // Texts: set again only when they change.
        let wares = self.on_page(Column::Wares).to_vec();
        let bag = self.on_page(Column::Bag).to_vec();
        let mut texts = vec![
            language.gold(self.treasury_gold, 0),
            self.hero_text.clone(),
            format!("{}: {}", language.tr(WARES), self.wares.len()),
            format!("{}: {}", language.tr(BAG), self.bag.len()),
            format!(
                "{} / {}",
                self.wares_page_index + 1,
                pages(self.wares.len())
            ),
            format!("{} / {}", self.bag_page_index + 1, pages(self.bag.len())),
            self.note
                .as_ref()
                .map_or_else(|| language.tr(HINT).to_owned(), |(text, _)| text.clone()),
        ];
        let name = |items: &[&'static Item], row: usize| {
            items
                .get(row)
                .map_or_else(String::new, |item| language.tr(item.name).to_owned())
        };
        let ware_detail = |row: usize| {
            wares.get(row).map_or_else(String::new, |item| {
                detail(item, language, &language.gold_amount(item.price))
            })
        };
        let bag_detail = |row: usize| {
            bag.get(row).map_or_else(String::new, |item| {
                let paid = language.gold_amount(merchants::sale_price(item));
                detail(item, language, &language.sale(&paid))
            })
        };
        texts.extend((0..ROWS).map(|row| name(&wares, row)));
        texts.extend((0..ROWS).map(ware_detail));
        texts.extend((0..ROWS).map(|row| name(&bag, row)));
        texts.extend((0..ROWS).map(bag_detail));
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
        let hint_color = match self.note {
            Some((_, true)) => REFUSED,
            Some((_, false)) => palette::HEADING,
            None => palette::TEXT_DISABLED,
        };
        for (label, rect, size, color) in [
            (self.title, row(TITLE_ROW), TITLE_ROW[2], palette::TEXT),
            (self.gold, row(GOLD_ROW), GOLD_ROW[2], palette::HEADING),
            (self.hero, row(HERO_ROW), HERO_ROW[2], palette::TEXT),
            (
                self.wares_header,
                header(WARES_X),
                HEADER_ROW[2],
                palette::HEADING,
            ),
            (
                self.bag_header,
                header(BAG_X),
                HEADER_ROW[2],
                palette::HEADING,
            ),
            (self.hint, row(HINT_ROW), HINT_ROW[2], hint_color),
        ] {
            widgets::push_label(frame, label, rect, text_size(size), color, true);
        }

        let is_hovered = |id: usize| hovered == Some(self.base + id);
        for (column, items, names, details, empty, first) in [
            (
                Column::Wares,
                &wares,
                self.ware_names,
                self.ware_details,
                self.sold_out,
                FIRST_WARE,
            ),
            (
                Column::Bag,
                &bag,
                self.bag_names,
                self.bag_details,
                self.empty_bag,
                FIRST_BAG,
            ),
        ] {
            if items.is_empty() {
                let rect = self.in_column(column, COLUMNS_TOP + ROW_NAME[0], ROW_NAME[1]);
                let size = text_size(ROW_NAME[2]);
                widgets::push_label(frame, empty, rect, size, palette::TEXT_DISABLED, true);
            }
            for (row, item) in items.iter().enumerate() {
                // A ware the treasury cannot pay for is dimmed, its price in red.
                let affordable = column == Column::Bag || item.price <= self.treasury_gold;
                let border = match (affordable, is_hovered(first + row)) {
                    (false, _) => TOO_DEAR_BORDER,
                    (true, true) => HOVER_BORDER,
                    (true, false) => palette::ROW_LINE,
                };
                draw_frame(
                    frame,
                    kit,
                    self.row_rect(column, row),
                    scale,
                    border,
                    CARD_FILL,
                );
                let top = row_top(row);
                let (name_color, detail_color) = if affordable {
                    (palette::HEADING, palette::TEXT)
                } else {
                    (palette::TEXT_DISABLED, REFUSED)
                };
                for (label, line, color) in [
                    (names[row], ROW_NAME, name_color),
                    (details[row], ROW_DETAIL, detail_color),
                ] {
                    let rect = self.in_column(column, top + line[0], line[1]);
                    widgets::push_label(frame, label, rect, text_size(line[2]), color, true);
                }
            }
        }
        for (column, buttons, len, page) in [
            (
                Column::Wares,
                &self.wares_buttons,
                self.wares.len(),
                self.wares_page,
            ),
            (
                Column::Bag,
                &self.bag_buttons,
                self.bag.len(),
                self.bag_page,
            ),
        ] {
            if pages(len) > 1 {
                for button in buttons {
                    button.draw(frame, kit, scale);
                }
                let rect = self.in_column(column, PAGE_TOP, PAGE_BUTTON[1]);
                let size = text_size(HINT_ROW[2]);
                widgets::push_label(frame, page, rect, size, palette::TEXT, true);
            }
        }
        self.back.draw(frame, &kit.button, scale);
    }

    /// The labels whose texts change, in the order [`Self::draw`] lists their texts.
    fn labels(&self) -> impl Iterator<Item = LabelId> + use<> {
        [
            self.gold,
            self.hero,
            self.wares_header,
            self.bag_header,
            self.wares_page,
            self.bag_page,
            self.hint,
        ]
        .into_iter()
        .chain(self.ware_names)
        .chain(self.ware_details)
        .chain(self.bag_names)
        .chain(self.bag_details)
    }

    /// The items `column` shows on its page.
    fn on_page(&self, column: Column) -> &[&'static Item] {
        let (items, page) = match column {
            Column::Wares => (&self.wares, self.wares_page_index),
            Column::Bag => (&self.bag, self.bag_page_index),
        };
        let start = (page * ROWS).min(items.len());
        &items[start..(start + ROWS).min(items.len())]
    }

    fn row_rect(&self, column: Column, row: usize) -> Rect {
        self.in_column(column, row_top(row), ROW_HEIGHT)
    }

    /// A band of `column`, `h` high from `top` (reference px).
    fn in_column(&self, column: Column, top: f32, h: f32) -> Rect {
        self.at(column.middle() - COLUMN / 2.0, top, COLUMN, h)
    }

    fn at(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        canvas_scaled(self.scale, self.origin, x, y, w, h)
    }
}

/// Turns `page` by `step` within `pages`; never an event.
fn turn(page: &mut usize, step: isize, pages: usize) -> Option<MerchantEvent> {
    *page = page.saturating_add_signed(step).min(pages - 1);
    None
}

fn row_top(row: usize) -> f32 {
    COLUMNS_TOP + row as f32 * (ROW_HEIGHT + ROW_GAP)
}

/// A column's pages: at least one, even empty.
fn pages(items: usize) -> usize {
    items.div_ceil(ROWS).max(1)
}

/// What an item is, what it gives or does, and `price` (in this language): "Amulet ·
/// Armor +10% · 200 gold".
fn detail(item: &'static Item, language: Language, price: &str) -> String {
    let does = match item.kind {
        Use::Worn(_, boost) => language.boost(boost),
        Use::Supply(effect) => language.effect(effect),
    };
    format!("{} · {does} · {price}", language.tr(item.kind_name()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::world::items;

    #[test]
    fn every_text_is_translated() {
        for text in [
            TITLE,
            WARES,
            BAG,
            SOLD_OUT,
            EMPTY_BAG,
            HINT,
            BACK_TEXT,
            PREVIOUS_TEXT,
            NEXT_TEXT,
        ] {
            assert!(crate::game::locale::is_translated(text), "{text}");
        }
        let stone = items::named("warding_stone").unwrap();
        let english = Language::English;
        assert_eq!(
            detail(stone, english, &english.gold_amount(stone.price)),
            "Amulet · Armor +10% · 200 gold"
        );
        let ukrainian = Language::Ukrainian;
        let paid = ukrainian.gold_amount(merchants::sale_price(stone));
        assert_eq!(
            detail(stone, ukrainian, &ukrainian.sale(&paid)),
            "Амулет · Броня +10% · продати за 50 золота"
        );
    }

    #[test]
    fn pages_turn_within_their_count() {
        assert_eq!(pages(0), 1);
        assert_eq!(pages(ROWS), 1);
        assert_eq!(pages(ROWS + 1), 2);
        let mut page = 0;
        assert_eq!(turn(&mut page, -1, 2), None);
        assert_eq!(page, 0);
        turn(&mut page, 1, 2);
        turn(&mut page, 1, 2);
        assert_eq!(page, 1);
    }

    #[test]
    fn the_columns_fit_between_the_headers_and_the_hint() {
        const {
            let rows = COLUMNS_TOP + ROWS as f32 * (ROW_HEIGHT + ROW_GAP);
            assert!(COLUMNS_TOP > HEADER_ROW[0] + HEADER_ROW[1]);
            assert!(rows < PAGE_TOP);
            assert!(PAGE_TOP + PAGE_BUTTON[1] < HINT_ROW[0]);
            assert!(HINT_ROW[0] + HINT_ROW[1] < BACK_TOP);
            assert!(ROW_DETAIL[0] + ROW_DETAIL[1] <= ROW_HEIGHT);
            assert!(WARES_X + COLUMN / 2.0 < BAG_X - COLUMN / 2.0);
            assert!(WARES_X - COLUMN / 2.0 > 0.0 && BAG_X + COLUMN / 2.0 < 1920.0);
        }
    }
}
