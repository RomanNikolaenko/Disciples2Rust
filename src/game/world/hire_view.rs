//! The capital's hiring window over the dimmed map (see [`super::hire`]), opened from the
//! capital's screen (see [`super::squad_view`]): by a click on an empty place of the
//! garrison or of the hero's squad, for a fighter to stand there, or on the empty hero's
//! card of a capital nobody stands in, for a hero. Each kind for hire shows on a card:
//! its portrait, name, health and damage, its price, and why it cannot come now if it
//! cannot; "Hire" under the card hires it. "Back" returns to the capital's screen.
//!
//! UI coordinates are 1920x1080 reference pixels on the centered canvas (see
//! [`widgets::canvas_origin`]).

use super::battle_view::draw_frame;
use super::figure::FigureKind;
use super::hire::{FIGHTERS, HEROES, Offer, Standing};
use super::squad::{Cell, Grid};
use crate::engine::render::ui_renderer::{
    LabelId, SpriteMaterial, TextAlign, TextStyle, TextureSetId, UiFrame, UiRenderer,
};
use crate::engine::ui::geometry::Rect;
use crate::engine::ui::hit::{Hit, topmost_hit};
use crate::game::locale::Language;
use crate::game::menus::widgets::{
    self, FULL_UV, STONE_BUTTON_SIZE, StoneButton, UiKit, canvas_origin, canvas_scaled, palette,
    push_flat, push_image,
};

/// Pointer ids from the base: "Back", then each card's "Hire".
const BACK: usize = 0;
const FIRST_HIRE: usize = 1;
/// The most cards a window shows: the longer of the lists for hire.
const SLOTS: usize = if FIGHTERS.len() > HEROES.len() {
    FIGHTERS.len()
} else {
    HEROES.len()
};
/// How many pointer ids the window takes from its base.
pub const IDS: usize = FIRST_HIRE + SLOTS;

const TITLE: &str = "HIRE";
const FOR_GARRISON: &str = "A fighter for the capital's garrison";
const FOR_SQUAD: &str = "A fighter for the hero's squad";
const FOR_HERO: &str = "A hero comes out onto the capital's tile";
const HIRE_TEXT: &str = "Hire";
const BACK_TEXT: &str = "Back";
const TOO_DEAR: &str = "Not enough gold";
const GOLD: &str = "Gold";

// Reference layout, centered on x = 960.
const CENTER_X: f32 = 960.0;
/// Top, height and text size of the title, the treasury's gold and what is hired.
const TITLE_ROW: [f32; 3] = [150.0, 64.0, 46.0];
const GOLD_ROW: [f32; 3] = [222.0, 36.0, 26.0];
const HINT_ROW: [f32; 3] = [268.0, 30.0, 20.0];
/// A card, the gap between cards and their top.
const CARD: [f32; 2] = [600.0, 216.0];
const CARD_GAP: f32 = 40.0;
const CARDS_TOP: f32 = 336.0;
/// The portrait on a card's left (a portrait's shape, 7:8) and the card's inset.
const PORTRAIT: [f32; 2] = [168.0, 192.0];
const INSET: f32 = 12.0;
/// Right of the portrait: top, height and text size of the name, the health and damage,
/// the price, and why it cannot come.
const NAME_ROW: [f32; 3] = [24.0, 38.0, 28.0];
const STATS_ROW: [f32; 3] = [74.0, 30.0, 19.0];
const PRICE_ROW: [f32; 3] = [116.0, 30.0, 19.0];
const WHY_ROW: [f32; 3] = [154.0, 30.0, 19.0];
/// Between a card and its "Hire".
const HIRE_GAP: f32 = 14.0;
const BACK_TOP: f32 = 950.0;

const CARD_FILL: [u8; 4] = [16, 13, 11, 235];
const NO_PORTRAIT: [u8; 4] = [44, 36, 30, 255];
const REFUSED: [u8; 4] = [226, 120, 96, 255];

/// Whom the window hires: a fighter into a place of the capital's garrison or of the
/// hero's squad there, or a hero.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HireFor {
    Place(Grid, Cell),
    Hero,
}

impl HireFor {
    /// The kinds for hire, in the order of their cards.
    pub fn offers(self) -> &'static [Offer] {
        match self {
            HireFor::Place(..) => &FIGHTERS,
            HireFor::Hero => &HEROES,
        }
    }
}

/// What the world screen has to act on.
#[derive(Debug, Clone, Copy)]
pub enum HireEvent {
    Back,
    Hire(&'static Offer),
}

pub struct HireView {
    target: Option<HireFor>,
    base: usize,
    language: Language,
    title: LabelId,
    gold: LabelId,
    hint: LabelId,
    /// Per card: the kind's name, its health and damage, its price, and why it cannot
    /// come.
    names: [LabelId; SLOTS],
    stats: [LabelId; SLOTS],
    prices: [LabelId; SLOTS],
    whys: [LabelId; SLOTS],
    /// Whether each card's kind can come, as last refreshed.
    standings: [Standing; SLOTS],
    /// Texts the labels show now: the gold, the hint, then the names, stats, prices and
    /// reasons.
    shown: Vec<String>,
    hires: [StoneButton; SLOTS],
    back: StoneButton,
    scale: f32,
    origin: [f32; 2],
    viewport: [f32; 2],
}

impl HireView {
    /// Pointer ids run from `base`, 1 + the most cards of them (see [`Self::hit_test`]).
    pub fn new(renderer: &mut UiRenderer, language: Language, base: usize) -> Self {
        let centered = TextStyle::CENTERED;
        let bold = TextStyle {
            bold: true,
            align: TextAlign::Center,
        };
        let back = StoneButton::new(renderer, BACK_TEXT, true);
        back.relabel(renderer, language);
        let hires = [(); SLOTS].map(|_| {
            let button = StoneButton::new(renderer, HIRE_TEXT, false);
            button.relabel(renderer, language);
            button
        });
        Self {
            target: None,
            base,
            language,
            title: renderer.create_label(language.tr(TITLE), bold),
            gold: renderer.create_label("", centered),
            hint: renderer.create_label("", centered),
            names: [(); SLOTS].map(|_| renderer.create_label("", bold)),
            stats: [(); SLOTS].map(|_| renderer.create_label("", centered)),
            prices: [(); SLOTS].map(|_| renderer.create_label("", centered)),
            whys: [(); SLOTS].map(|_| renderer.create_label("", centered)),
            standings: [Standing::TooDear; SLOTS],
            shown: vec![String::new(); 2 + 4 * SLOTS],
            hires,
            back,
            scale: 1.0,
            origin: [0.0; 2],
            viewport: [0.0; 2],
        }
    }

    pub fn is_open(&self) -> bool {
        self.target.is_some()
    }

    /// Whom the open window hires.
    pub fn target(&self) -> Option<HireFor> {
        self.target
    }

    /// Opens over the capital's screen for `target`; refresh it and lay it out again
    /// before the next frame (the cards are centered by their count).
    pub fn open(&mut self, target: HireFor) {
        self.target = Some(target);
        self.back.reset_animation();
        for button in &mut self.hires {
            button.reset_animation();
        }
    }

    pub fn close(&mut self) {
        self.target = None;
    }

    /// Whether each card's kind can come now, in the order of the target's offers:
    /// "Hire" is open for those that can.
    pub fn refresh(&mut self, standings: impl IntoIterator<Item = Standing>) {
        for ((slot, button), standing) in self
            .standings
            .iter_mut()
            .zip(&mut self.hires)
            .zip(standings)
        {
            *slot = standing;
            button.enabled = standing == Standing::Ready;
        }
    }

    pub fn layout(&mut self, scale: f32, viewport: [f32; 2], kit: &UiKit) {
        self.scale = scale;
        self.viewport = viewport;
        self.origin = canvas_origin(scale, viewport);
        let [w, h] = STONE_BUTTON_SIZE;
        let rect = self.at(CENTER_X - w / 2.0, BACK_TOP, w, h);
        self.back.place(rect, &kit.button);
        for index in 0..self.hires.len() {
            let [x, y] = self.card_spot(index);
            let rect = self.at(x + (CARD[0] - w) / 2.0, y + CARD[1] + HIRE_GAP, w, h);
            self.hires[index].place(rect, &kit.button);
        }
    }

    fn cards(&self) -> usize {
        self.target.map_or(0, |target| target.offers().len())
    }

    /// "Back" and each card's "Hire", from the id base given to [`Self::new`].
    pub fn hit_test(&self, x: f32, y: f32, kit: &UiKit) -> Hit {
        let back = self.back.hit_target(self.base + BACK, &kit.button);
        let hires = self.hires[..self.cards()]
            .iter()
            .enumerate()
            .map(|(index, button)| button.hit_target(self.base + FIRST_HIRE + index, &kit.button));
        topmost_hit(std::iter::once(back).chain(hires), x, y)
    }

    /// What a click on `id` (from [`Self::hit_test`]) asks for, if anything.
    pub fn click(&self, id: Option<usize>) -> Option<HireEvent> {
        let local = id?.checked_sub(self.base)?;
        if local == BACK {
            return Some(HireEvent::Back);
        }
        let index = local.checked_sub(FIRST_HIRE)?;
        let offer = self.target?.offers().get(index)?;
        self.hires[index].enabled.then_some(HireEvent::Hire(offer))
    }

    pub fn animate(&mut self, hovered: Option<usize>, pressed: Option<usize>, dt: f32) {
        let back = Some(self.base + BACK);
        self.back.animate(hovered == back, pressed == back, dt);
        for (index, button) in self.hires.iter_mut().enumerate() {
            let id = Some(self.base + FIRST_HIRE + index);
            button.animate(hovered == id, pressed == id, dt);
        }
    }

    /// Draws the kinds for hire over the map; `gold` is the treasury's.
    pub fn draw(
        &mut self,
        renderer: &mut UiRenderer,
        frame: &mut UiFrame,
        kit: &UiKit,
        gold: u32,
        portraits: &[(&'static FigureKind, TextureSetId)],
    ) {
        let Some(target) = self.target else {
            return;
        };
        let offers = target.offers();
        let scale = self.scale;
        let language = self.language;
        push_flat(
            &mut frame.group_sprites,
            kit,
            Rect::new(0.0, 0.0, self.viewport[0], self.viewport[1]),
            palette::OVERLAY,
        );

        // Texts: set again only when they change.
        let hint = match target {
            HireFor::Place(Grid::Garrison, _) => FOR_GARRISON,
            HireFor::Place(Grid::Squad, _) => FOR_SQUAD,
            HireFor::Hero => FOR_HERO,
        };
        let mut texts = vec![
            format!("{}: {gold}", language.tr(GOLD)),
            language.tr(hint).to_owned(),
        ];
        let mut names = vec![String::new(); SLOTS];
        let mut stats = vec![String::new(); SLOTS];
        let mut prices = vec![String::new(); SLOTS];
        let mut whys = vec![String::new(); SLOTS];
        for (index, offer) in offers.iter().enumerate() {
            names[index] = language.tr(offer.kind.name).to_owned();
            stats[index] = language.fighter_stats(offer.kind.health, offer.kind.damage);
            prices[index] = language.building_price(offer.price);
            whys[index] = why_not(self.standings[index], language);
        }
        texts.extend(names);
        texts.extend(stats);
        texts.extend(prices);
        texts.extend(whys);
        let labels = [self.gold, self.hint]
            .into_iter()
            .chain(self.names)
            .chain(self.stats)
            .chain(self.prices)
            .chain(self.whys);
        for ((label, text), shown) in labels.zip(&texts).zip(&mut self.shown) {
            if text != shown {
                renderer.set_label_text(label, text);
                shown.clone_from(text);
            }
        }

        let text_size = |size: f32| (size * scale).round();
        let row = |[top, h, _]: [f32; 3]| self.at(CENTER_X - 600.0, top, 1200.0, h);
        for (label, line, color) in [
            (self.title, TITLE_ROW, palette::TEXT),
            (self.gold, GOLD_ROW, palette::HEADING),
            (self.hint, HINT_ROW, palette::TEXT_DISABLED),
        ] {
            widgets::push_label(frame, label, row(line), text_size(line[2]), color, true);
        }

        for (index, offer) in offers.iter().enumerate() {
            let [x, y] = self.card_spot(index);
            let rect = self.at(x, y, CARD[0], CARD[1]);
            draw_frame(frame, kit, rect, scale, palette::ROW_LINE, CARD_FILL);
            let [portrait_w, portrait_h] = PORTRAIT;
            let picture = self.at(
                x + INSET,
                y + (CARD[1] - portrait_h) / 2.0,
                portrait_w,
                portrait_h,
            );
            let portrait = portraits
                .iter()
                .find(|(known, _)| std::ptr::eq(*known, offer.kind))
                .map(|(_, texture)| *texture);
            match portrait {
                Some(texture) => push_image(
                    &mut frame.group_sprites,
                    texture,
                    picture,
                    FULL_UV,
                    SpriteMaterial::PLAIN,
                ),
                None => push_flat(&mut frame.group_sprites, kit, picture, NO_PORTRAIT),
            }
            // The texts fill the card right of the portrait.
            let text_x = x + INSET + portrait_w + INSET;
            let text_w = CARD[0] - (text_x - x) - INSET;
            for (label, [top, h, size], color) in [
                (self.names[index], NAME_ROW, palette::HEADING),
                (self.stats[index], STATS_ROW, palette::TEXT),
                (self.prices[index], PRICE_ROW, palette::TEXT),
                (self.whys[index], WHY_ROW, REFUSED),
            ] {
                let line = self.at(text_x, y + top, text_w, h);
                widgets::push_label(frame, label, line, text_size(size), color, true);
            }
            self.hires[index].draw(frame, &kit.button, scale);
        }
        self.back.draw(frame, &kit.button, scale);
    }

    /// The top left of card `index` (reference px): one row, centered.
    fn card_spot(&self, index: usize) -> [f32; 2] {
        let count = self.cards().max(1) as f32;
        let row_width = count * CARD[0] + (count - 1.0) * CARD_GAP;
        [
            CENTER_X - row_width / 2.0 + index as f32 * (CARD[0] + CARD_GAP),
            CARDS_TOP,
        ]
    }

    fn at(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        canvas_scaled(self.scale, self.origin, x, y, w, h)
    }
}

/// Why a kind cannot come now, if it cannot (empty if it can).
fn why_not(standing: Standing, language: Language) -> String {
    match standing {
        Standing::Ready => String::new(),
        Standing::TooDear => language.tr(TOO_DEAR).to_owned(),
        Standing::NoRoom(why) => language.tr(why).to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::world::hire::NO_LEADERSHIP;

    #[test]
    fn every_text_is_translated() {
        for text in [
            TITLE,
            FOR_GARRISON,
            FOR_SQUAD,
            FOR_HERO,
            HIRE_TEXT,
            BACK_TEXT,
            TOO_DEAR,
            GOLD,
        ] {
            assert!(crate::game::locale::is_translated(text), "{text}");
        }
    }

    #[test]
    fn a_card_tells_why_a_kind_cannot_come() {
        let english = Language::English;
        assert_eq!(why_not(Standing::Ready, english), "");
        assert_eq!(why_not(Standing::TooDear, english), "Not enough gold");
        assert_eq!(
            why_not(Standing::NoRoom(NO_LEADERSHIP), Language::Ukrainian),
            "Загону бракує лідерства для нього"
        );
    }

    #[test]
    fn the_cards_and_buttons_fit_above_back() {
        const {
            assert!(CARDS_TOP > HINT_ROW[0] + HINT_ROW[1]);
            assert!(CARDS_TOP + CARD[1] + HIRE_GAP + STONE_BUTTON_SIZE[1] < BACK_TOP);
            assert!(WHY_ROW[0] + WHY_ROW[1] <= CARD[1]);
            assert!(PORTRAIT[1] + 2.0 * INSET <= CARD[1]);
            // The widest row of cards fits the canvas.
            assert!(SLOTS as f32 * (CARD[0] + CARD_GAP) - CARD_GAP <= 1920.0);
        }
    }
}
