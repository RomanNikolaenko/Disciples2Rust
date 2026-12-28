//! A resource market over the dimmed map (see [`super::markets`]), opened when a hero
//! of the player's stands on the market's tile. Under the title: the treasury's gold
//! and mana, a hint (or what the last deal did), and the day the new stock comes. A row
//! for each deal the market offers, buying or selling a kind of mana: a swatch of the
//! mana's color, what a click trades, the rate with the market's stock (or the
//! treasury's mana), and the gold it costs or brings, or why it cannot be made. A click
//! on a deal that can be made makes it. "Back" or Esc returns to the map.
//!
//! UI coordinates are 1920x1080 reference pixels on the centered canvas (see
//! [`widgets::canvas_origin`]).

use super::battle_view::draw_frame;
use super::economy::{MANA_KINDS, Mana, Treasury};
use super::markets::{Deal, Offer, Standing};
use crate::engine::render::ui_renderer::{LabelId, TextAlign, TextStyle, UiFrame, UiRenderer};
use crate::engine::ui::geometry::Rect;
use crate::engine::ui::hit::{Hit, HitShape, HitTarget, topmost_hit};
use crate::game::locale::Language;
use crate::game::menus::widgets::{
    self, STONE_BUTTON_SIZE, StoneButton, UiKit, canvas_origin, canvas_scaled, palette, push_flat,
};

/// The most rows: buying and selling each kind of mana.
const ROWS: usize = 2 * MANA_KINDS;
/// Pointer ids from the base: "Back", then the rows.
const BACK: usize = 0;
const FIRST_ROW: usize = 1;
/// How many pointer ids the market takes from its base.
pub const IDS: usize = FIRST_ROW + ROWS;

const TITLE: &str = "MARKET";
const HINT: &str = "Click a row to buy or sell mana, up to 10 a click";
const BACK_TEXT: &str = "Back";
const TOO_DEAR: &str = "Not enough gold";
const SOLD_OUT: &str = "Sold out this week";
const NO_MANA: &str = "No mana to sell";

// Reference layout, centered on x = 960.
const CENTER_X: f32 = 960.0;
/// Top, height and text size of the title, the treasury, the hint (or what the last
/// deal did) and the day the new stock comes.
const TITLE_ROW: [f32; 3] = [92.0, 64.0, 46.0];
const TREASURY_ROW: [f32; 3] = [160.0, 36.0, 26.0];
const HINT_ROW: [f32; 3] = [204.0, 30.0, 19.0];
const WEEK_ROW: [f32; 3] = [236.0, 30.0, 19.0];
/// The rows' width and first top; a row and the gap between rows. In a row, right of
/// the swatch: what a click trades, the rate with the stock, and the gold or why the
/// deal cannot be made.
const ROW_WIDTH: f32 = 1100.0;
const ROWS_TOP: f32 = 284.0;
const ROW_HEIGHT: f32 = 92.0;
const ROW_GAP: f32 = 10.0;
/// The swatch of the mana's color at a row's left, and its inset.
const SWATCH: f32 = 56.0;
const INSET: f32 = 18.0;
const NAME_LINE: [f32; 3] = [6.0, 32.0, 22.0];
const INFO_LINE: [f32; 3] = [40.0, 24.0, 17.0];
const STATE_LINE: [f32; 3] = [64.0, 24.0, 17.0];
const BACK_TOP: f32 = 950.0;

const CARD_FILL: [u8; 4] = [16, 13, 11, 235];
const HOVER_BORDER: [u8; 4] = [190, 140, 86, 255];
const REFUSED_BORDER: [u8; 4] = [60, 45, 27, 255];
const REFUSED: [u8; 4] = [226, 120, 96, 255];
/// The swatches: Dawn mana pale gold, Ash mana ember red.
const DAWN_SWATCH: [u8; 4] = [236, 206, 128, 255];
const ASH_SWATCH: [u8; 4] = [176, 64, 40, 255];

/// What the world screen has to act on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarketEvent {
    Back,
    /// Make this deal.
    Trade(Deal),
}

pub struct MarketView {
    open: bool,
    base: usize,
    language: Language,
    title: LabelId,
    treasury: LabelId,
    hint: LabelId,
    week: LabelId,
    /// Per row: what a click trades, the rate with the stock, and the gold or why not.
    names: [LabelId; ROWS],
    infos: [LabelId; ROWS],
    states: [LabelId; ROWS],
    /// Texts the labels show now, in [`Self::labels`] order.
    shown: Vec<String>,
    back: StoneButton,
    /// As last refreshed: the deals, the treasury and the day the new stock comes.
    offers: Vec<Offer>,
    funds: Treasury,
    next_week: u32,
    /// What the last deal did, until the next click.
    note: Option<String>,
    scale: f32,
    origin: [f32; 2],
    viewport: [f32; 2],
}

impl MarketView {
    /// Pointer ids run from `base`, [`IDS`] of them (see [`Self::hit_test`]).
    pub fn new(renderer: &mut UiRenderer, language: Language, base: usize) -> Self {
        let centered = TextStyle::CENTERED;
        let bold = TextStyle {
            bold: true,
            align: TextAlign::Center,
        };
        let back = StoneButton::new(renderer, BACK_TEXT, true);
        back.relabel(renderer, language);
        let mut view = Self {
            open: false,
            base,
            language,
            title: renderer.create_label(language.tr(TITLE), bold),
            treasury: renderer.create_label("", centered),
            hint: renderer.create_label("", centered),
            week: renderer.create_label("", centered),
            names: [(); ROWS].map(|_| renderer.create_label("", bold)),
            infos: [(); ROWS].map(|_| renderer.create_label("", centered)),
            states: [(); ROWS].map(|_| renderer.create_label("", centered)),
            shown: Vec::new(),
            back,
            offers: Vec::new(),
            funds: Treasury::default(),
            next_week: 0,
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

    /// Opens over the map; refresh it before the next frame.
    pub fn open(&mut self) {
        self.open = true;
        self.note = None;
        self.back.reset_animation();
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    /// Shows what the last deal did under the title.
    pub fn tell(&mut self, text: String) {
        self.note = Some(text);
    }

    /// The deals the market offers (see [`super::markets::Market::offers`]), the
    /// treasury and the day the market's new stock comes.
    pub fn refresh(&mut self, mut offers: Vec<Offer>, funds: Treasury, next_week: u32) {
        offers.truncate(ROWS);
        self.offers = offers;
        self.funds = funds;
        self.next_week = next_week;
    }

    pub fn layout(&mut self, scale: f32, viewport: [f32; 2], kit: &UiKit) {
        self.scale = scale;
        self.viewport = viewport;
        self.origin = canvas_origin(scale, viewport);
        let [w, h] = STONE_BUTTON_SIZE;
        let rect = self.at(CENTER_X - w / 2.0, BACK_TOP, w, h);
        self.back.place(rect, &kit.button);
    }

    /// "Back" and the rows (only deals that can be made take clicks), from the id base
    /// given to [`Self::new`].
    pub fn hit_test(&self, x: f32, y: f32, kit: &UiKit) -> Hit {
        let back = self.back.hit_target(self.base + BACK, &kit.button);
        let rows = self
            .offers
            .iter()
            .enumerate()
            .map(|(row, offer)| HitTarget {
                id: self.base + FIRST_ROW + row,
                shape: HitShape::Rectangle(self.row_rect(row)),
                interactive: offer.standing == Standing::Ready,
            });
        topmost_hit(std::iter::once(back).chain(rows), x, y)
    }

    /// What a click on `id` (from [`Self::hit_test`]) asks for, if anything.
    pub fn click(&mut self, id: Option<usize>) -> Option<MarketEvent> {
        let local = id?.checked_sub(self.base)?;
        self.note = None;
        if local == BACK {
            return Some(MarketEvent::Back);
        }
        let row = local.checked_sub(FIRST_ROW).filter(|_| local < IDS)?;
        let offer = self.offers.get(row)?;
        (offer.standing == Standing::Ready).then_some(MarketEvent::Trade(offer.deal))
    }

    pub fn animate(&mut self, hovered: Option<usize>, pressed: Option<usize>, dt: f32) {
        let back = Some(self.base + BACK);
        self.back.animate(hovered == back, pressed == back, dt);
    }

    /// Draws the market over the map; `hovered` is the pointer's target.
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
        let mut texts = vec![
            treasury_text(&self.funds, language),
            self.note
                .clone()
                .unwrap_or_else(|| language.tr(HINT).to_owned()),
            language.new_stock(self.next_week),
        ];
        let offer = |index: usize| self.offers.get(index);
        texts.extend((0..ROWS).map(|index| {
            offer(index).map_or_else(String::new, |offer| deal_text(offer, language))
        }));
        texts.extend((0..ROWS).map(|index| {
            offer(index).map_or_else(String::new, |offer| {
                language.market_rate(offer.rate, matches!(offer.deal, Deal::Buy(_)), offer.have)
            })
        }));
        texts.extend((0..ROWS).map(|index| {
            offer(index).map_or_else(String::new, |offer| state_text(offer, language))
        }));
        let labels: Vec<LabelId> = self.labels().collect();
        for ((label, text), shown) in labels.into_iter().zip(&texts).zip(&mut self.shown) {
            if text != shown {
                renderer.set_label_text(label, text);
                shown.clone_from(text);
            }
        }

        let text_size = |size: f32| (size * scale).round();
        let line = |[top, h, _]: [f32; 3]| self.at(CENTER_X - 760.0, top, 1520.0, h);
        let hint_color = if self.note.is_some() {
            palette::HEADING
        } else {
            palette::TEXT_DISABLED
        };
        for (label, spot, color) in [
            (self.title, TITLE_ROW, palette::TEXT),
            (self.treasury, TREASURY_ROW, palette::HEADING),
            (self.hint, HINT_ROW, hint_color),
            (self.week, WEEK_ROW, palette::TEXT),
        ] {
            widgets::push_label(frame, label, line(spot), text_size(spot[2]), color, true);
        }

        for (index, offer) in self.offers.iter().enumerate() {
            let rect = self.row_rect(index);
            let ready = offer.standing == Standing::Ready;
            let hovered = hovered == Some(self.base + FIRST_ROW + index);
            let border = match (ready, hovered) {
                (false, _) => REFUSED_BORDER,
                (true, true) => HOVER_BORDER,
                (true, false) => palette::ROW_LINE,
            };
            draw_frame(frame, kit, rect, scale, border, CARD_FILL);
            let swatch = Rect::new(
                rect.x + INSET * scale,
                rect.y + (ROW_HEIGHT - SWATCH) / 2.0 * scale,
                SWATCH * scale,
                SWATCH * scale,
            );
            let color = match offer.deal.kind() {
                Mana::Dawn => DAWN_SWATCH,
                Mana::Ash => ASH_SWATCH,
            };
            push_flat(&mut frame.group_sprites, kit, swatch, color);
            let (name_color, state_color) = if ready {
                (palette::HEADING, palette::TEXT)
            } else {
                (palette::TEXT_DISABLED, REFUSED)
            };
            for (label, spot, color) in [
                (self.names[index], NAME_LINE, name_color),
                (self.infos[index], INFO_LINE, palette::TEXT_DISABLED),
                (self.states[index], STATE_LINE, state_color),
            ] {
                let inner = Rect::new(rect.x, rect.y + spot[0] * scale, rect.w, spot[1] * scale);
                widgets::push_label(frame, label, inner, text_size(spot[2]), color, true);
            }
        }
        self.back.draw(frame, &kit.button, scale);
    }

    /// The labels whose texts change, in the order [`Self::draw`] lists their texts.
    fn labels(&self) -> impl Iterator<Item = LabelId> + use<> {
        [self.treasury, self.hint, self.week]
            .into_iter()
            .chain(self.names)
            .chain(self.infos)
            .chain(self.states)
    }

    fn row_rect(&self, row: usize) -> Rect {
        let top = ROWS_TOP + row as f32 * (ROW_HEIGHT + ROW_GAP);
        self.at(CENTER_X - ROW_WIDTH / 2.0, top, ROW_WIDTH, ROW_HEIGHT)
    }

    fn at(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        canvas_scaled(self.scale, self.origin, x, y, w, h)
    }
}

/// The treasury's gold and each kind of mana: "Gold: 840 · Dawn mana: 25 · Ash mana: 0".
fn treasury_text(funds: &Treasury, language: Language) -> String {
    std::iter::once(language.gold(funds.gold, 0))
        .chain(
            Mana::ALL
                .into_iter()
                .map(|kind| language.resource(language.tr(kind.name()), funds.mana(kind), 0)),
        )
        .collect::<Vec<_>>()
        .join(" · ")
}

/// What a click trades: "Buy 10 Dawn mana".
fn deal_text(offer: &Offer, language: Language) -> String {
    let mana = language.mana_amount(offer.deal.kind(), offer.amount);
    language.market_deal(matches!(offer.deal, Deal::Buy(_)), &mana)
}

/// The gold a deal costs or brings, or why it cannot be made.
fn state_text(offer: &Offer, language: Language) -> String {
    let gold = language.gold_amount(offer.gold);
    match (offer.deal, offer.standing) {
        (Deal::Buy(_), Standing::Ready) => gold,
        (Deal::Sell(_), Standing::Ready) => format!("+{gold}"),
        (_, Standing::TooDear) => format!("{gold} · {}", language.tr(TOO_DEAR)),
        (_, Standing::SoldOut) => language.tr(SOLD_OUT).to_owned(),
        (_, Standing::NoMana) => language.tr(NO_MANA).to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::world::markets::{Market, Rate};

    #[test]
    fn every_text_is_translated() {
        for text in [TITLE, HINT, BACK_TEXT, TOO_DEAR, SOLD_OUT, NO_MANA] {
            assert!(crate::game::locale::is_translated(text), "{text}");
        }
        let market = Market::new(
            (0, 0),
            [Rate {
                kind: Mana::Dawn,
                buy: 10,
                sell: 5,
                stock: 40,
            }],
        );
        let mut funds = Treasury::of_gold(60);
        funds.add(Treasury::of_mana(Mana::Ash, 7));
        let offers = market.offers(&funds);
        let english = Language::English;
        assert_eq!(
            treasury_text(&funds, english),
            "Gold: 60 · Dawn mana: 0 · Ash mana: 7"
        );
        assert_eq!(deal_text(&offers[0], english), "Buy 10 Dawn mana");
        assert_eq!(
            state_text(&offers[0], english),
            "100 gold · Not enough gold"
        );
        assert_eq!(state_text(&offers[1], english), "No mana to sell");
        let ukrainian = Language::Ukrainian;
        assert_eq!(deal_text(&offers[1], ukrainian), "Продати 10 мани Світанку");
        assert_eq!(
            ukrainian.market_rate(offers[0].rate, true, offers[0].have),
            "10 золота за одиницю · у запасі 40"
        );
        let rich = Treasury::of_mana(Mana::Dawn, 3);
        let sale = market.offers(&rich)[1];
        assert_eq!(state_text(&sale, ukrainian), "+15 золота");
    }

    #[test]
    fn the_rows_fit_between_the_header_and_back() {
        const {
            let rows = ROWS_TOP + ROWS as f32 * (ROW_HEIGHT + ROW_GAP);
            assert!(ROWS_TOP > WEEK_ROW[0] + WEEK_ROW[1]);
            assert!(WEEK_ROW[0] >= HINT_ROW[0] + HINT_ROW[1]);
            assert!(rows < BACK_TOP);
            assert!(STATE_LINE[0] + STATE_LINE[1] <= ROW_HEIGHT);
            assert!(SWATCH <= ROW_HEIGHT);
        }
    }
}
