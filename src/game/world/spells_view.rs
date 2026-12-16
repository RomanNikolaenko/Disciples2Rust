//! The faction's spell book over the dimmed map, opened by "Spells" on the map. Each
//! spell of the book (see [`super::spells`]) shows on a card, a row for each level: its
//! name, its level and what a cast costs, what it does, and what learning it costs or
//! why it cannot be learned now; "Learn" under the card learns it for its mana. "Back"
//! or Esc returns to the map.
//!
//! UI coordinates are 1920x1080 reference pixels on the centered canvas (see
//! [`widgets::canvas_origin`]).

use super::battle_view::draw_frame;
use super::buildings::Buildings;
use super::economy::Mana;
use super::economy::Treasury;
use super::spells::{BOOK, Spell, Spellbook, Standing};
use crate::engine::render::ui_renderer::{LabelId, TextAlign, TextStyle, UiFrame, UiRenderer};
use crate::engine::ui::geometry::Rect;
use crate::engine::ui::hit::{Hit, topmost_hit};
use crate::game::locale::Language;
use crate::game::menus::widgets::{
    self, STONE_BUTTON_SIZE, StoneButton, UiKit, canvas_origin, canvas_scaled, palette, push_flat,
};

/// Pointer ids from the base: "Back", then each spell's "Learn" in [`BOOK`] order.
const BACK: usize = 0;
const FIRST_LEARN: usize = 1;
/// How many pointer ids the book takes from its base.
pub const IDS: usize = FIRST_LEARN + BOOK.len();

const TITLE: &str = "SPELLS";
const HINT: &str = "One spell a turn, learned with mana; the Mage Tower opens level 2";
const LEARN_TEXT: &str = "Learn";
const BACK_TEXT: &str = "Back";
const KNOWN: &str = "Learned";
const NEXT_TURN: &str = "One spell a turn";
const TOO_DEAR: &str = "Not enough mana";

// Reference layout, centered on x = 960.
const CENTER_X: f32 = 960.0;
/// Top, height and text size of the title, the treasury's mana and the hint.
const TITLE_ROW: [f32; 3] = [150.0, 64.0, 46.0];
const MANA_ROW: [f32; 3] = [222.0, 36.0, 26.0];
const HINT_ROW: [f32; 3] = [268.0, 30.0, 20.0];
/// A card, the gaps between cards (across a row, and from a row's "Learn" down to the
/// next row) and the first row's top.
const CARD: [f32; 2] = [460.0, 160.0];
const CARD_GAP: [f32; 2] = [40.0, 30.0];
const CARDS_TOP: f32 = 330.0;
/// Within a card: top, height and text size of the name, the level with a cast's price,
/// what it does and what learning costs or why it cannot be learned.
const NAME_ROW: [f32; 3] = [16.0, 36.0, 26.0];
const INFO_ROW: [f32; 3] = [56.0, 26.0, 17.0];
const EFFECT_ROW: [f32; 3] = [86.0, 28.0, 18.0];
const STATE_ROW: [f32; 3] = [122.0, 28.0, 17.0];
/// Between a card and its "Learn".
const LEARN_GAP: f32 = 12.0;
const BACK_TOP: f32 = 950.0;

const CARD_FILL: [u8; 4] = [16, 13, 11, 235];
const KNOWN_BORDER: [u8; 4] = [222, 168, 76, 255];
const REFUSED: [u8; 4] = [226, 120, 96, 255];

/// What the world screen has to act on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpellsEvent {
    Back,
    Learn(&'static Spell),
}

pub struct SpellsView {
    open: bool,
    base: usize,
    language: Language,
    /// The mana the book's spells are learned with.
    mana: Mana,
    title: LabelId,
    mana_label: LabelId,
    hint: LabelId,
    /// Per spell of [`BOOK`]: its name, level and cast, effect, and learning or state.
    names: Vec<LabelId>,
    infos: Vec<LabelId>,
    effects: Vec<LabelId>,
    states: Vec<LabelId>,
    /// Where each spell stands, as last refreshed.
    standings: Vec<Standing>,
    /// Texts the labels show now: the mana, then the states (the rest never change).
    shown: Vec<String>,
    learns: Vec<StoneButton>,
    back: StoneButton,
    scale: f32,
    origin: [f32; 2],
    viewport: [f32; 2],
}

impl SpellsView {
    /// Pointer ids run from `base`, [`IDS`] of them (see [`Self::hit_test`]). `mana` is
    /// the faction's, that its book's spells are learned with.
    pub fn new(renderer: &mut UiRenderer, language: Language, mana: Mana, base: usize) -> Self {
        let centered = TextStyle::CENTERED;
        let bold = TextStyle {
            bold: true,
            align: TextAlign::Center,
        };
        let back = StoneButton::new(renderer, BACK_TEXT, true);
        back.relabel(renderer, language);
        let learns = BOOK
            .iter()
            .map(|_| {
                let button = StoneButton::new(renderer, LEARN_TEXT, false);
                button.relabel(renderer, language);
                button
            })
            .collect();
        let label =
            |renderer: &mut UiRenderer, text: &str, style| renderer.create_label(text, style);
        let names = BOOK
            .iter()
            .map(|spell| label(renderer, language.tr(spell.name), bold))
            .collect();
        let infos = BOOK
            .iter()
            .map(|spell| {
                label(
                    renderer,
                    &language.spell_info(spell.level, spell.mana, spell.cast),
                    centered,
                )
            })
            .collect();
        let effects = BOOK
            .iter()
            .map(|spell| label(renderer, &language.spell_effect(spell.effect), centered))
            .collect();
        let states = BOOK.iter().map(|_| label(renderer, "", centered)).collect();
        Self {
            open: false,
            base,
            language,
            mana,
            title: renderer.create_label(language.tr(TITLE), bold),
            mana_label: renderer.create_label("", centered),
            hint: renderer.create_label(language.tr(HINT), centered),
            names,
            infos,
            effects,
            states,
            standings: vec![Standing::Known; BOOK.len()],
            shown: vec![String::new(); 1 + BOOK.len()],
            learns,
            back,
            scale: 1.0,
            origin: [0.0; 2],
            viewport: [0.0; 2],
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Opens over the map; refresh it before the next frame.
    pub fn open(&mut self) {
        self.open = true;
        self.back.reset_animation();
        for button in &mut self.learns {
            button.reset_animation();
        }
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    /// Where each spell stands for the faction's `book`, with the capital's `buildings`
    /// and `treasury`: "Learn" is open for those that can be learned now.
    pub fn refresh(&mut self, book: &Spellbook, buildings: &Buildings, treasury: &Treasury) {
        for ((standing, button), spell) in self.standings.iter_mut().zip(&mut self.learns).zip(BOOK)
        {
            *standing = book.standing(spell, buildings, treasury);
            button.enabled = *standing == Standing::Ready;
        }
    }

    pub fn layout(&mut self, scale: f32, viewport: [f32; 2], kit: &UiKit) {
        self.scale = scale;
        self.viewport = viewport;
        self.origin = canvas_origin(scale, viewport);
        let [w, h] = STONE_BUTTON_SIZE;
        let rect = self.at(CENTER_X - w / 2.0, BACK_TOP, w, h);
        self.back.place(rect, &kit.button);
        for index in 0..self.learns.len() {
            let card = card_spot(index);
            let rect = self.at(
                card[0] + (CARD[0] - w) / 2.0,
                card[1] + CARD[1] + LEARN_GAP,
                w,
                h,
            );
            self.learns[index].place(rect, &kit.button);
        }
    }

    /// "Back" and each spell's "Learn", from the id base given to [`Self::new`].
    pub fn hit_test(&self, x: f32, y: f32, kit: &UiKit) -> Hit {
        let back = self.back.hit_target(self.base + BACK, &kit.button);
        // A known spell's "Learn" is not drawn, and takes no clicks.
        let learns = self
            .learns
            .iter()
            .zip(&self.standings)
            .enumerate()
            .filter(|(_, (_, standing))| **standing != Standing::Known)
            .map(|(index, (button, _))| {
                button.hit_target(self.base + FIRST_LEARN + index, &kit.button)
            });
        topmost_hit(std::iter::once(back).chain(learns), x, y)
    }

    /// What a click on `id` (from [`Self::hit_test`]) asks for, if anything.
    pub fn click(&self, id: Option<usize>) -> Option<SpellsEvent> {
        let local = id?.checked_sub(self.base)?;
        if local == BACK {
            return Some(SpellsEvent::Back);
        }
        let index = local.checked_sub(FIRST_LEARN)?;
        let spell = BOOK.get(index)?;
        self.learns[index]
            .enabled
            .then_some(SpellsEvent::Learn(spell))
    }

    pub fn animate(&mut self, hovered: Option<usize>, pressed: Option<usize>, dt: f32) {
        let back = Some(self.base + BACK);
        self.back.animate(hovered == back, pressed == back, dt);
        for (index, button) in self.learns.iter_mut().enumerate() {
            let id = Some(self.base + FIRST_LEARN + index);
            button.animate(hovered == id, pressed == id, dt);
        }
    }

    /// Draws the book over the map; `treasury` is the faction's.
    pub fn draw(
        &mut self,
        renderer: &mut UiRenderer,
        frame: &mut UiFrame,
        kit: &UiKit,
        treasury: &Treasury,
    ) {
        let scale = self.scale;
        let language = self.language;
        push_flat(
            &mut frame.group_sprites,
            kit,
            Rect::new(0.0, 0.0, self.viewport[0], self.viewport[1]),
            palette::OVERLAY,
        );

        // Texts that change: set again only when they do.
        let mana = self.mana;
        let mut texts = vec![language.resource(language.tr(mana.name()), treasury.mana(mana), 0)];
        texts.extend(
            BOOK.iter()
                .zip(&self.standings)
                .map(|(spell, standing)| state_text(spell, *standing, language)),
        );
        let labels = std::iter::once(self.mana_label).chain(self.states.iter().copied());
        for ((label, text), shown) in labels.zip(&texts).zip(&mut self.shown) {
            if *text != *shown {
                renderer.set_label_text(label, text);
                shown.clone_from(text);
            }
        }

        let text_size = |size: f32| (size * scale).round();
        let row = |[top, h, _]: [f32; 3]| self.at(CENTER_X - 600.0, top, 1200.0, h);
        for (label, line, color) in [
            (self.title, TITLE_ROW, palette::TEXT),
            (self.mana_label, MANA_ROW, palette::HEADING),
            (self.hint, HINT_ROW, palette::TEXT_DISABLED),
        ] {
            widgets::push_label(frame, label, row(line), text_size(line[2]), color, true);
        }

        for (index, standing) in self.standings.iter().enumerate() {
            let [x, y] = card_spot(index);
            let rect = self.at(x, y, CARD[0], CARD[1]);
            let border = if *standing == Standing::Known {
                KNOWN_BORDER
            } else {
                palette::ROW_LINE
            };
            draw_frame(frame, kit, rect, scale, border, CARD_FILL);
            let inner = |[top, h, _]: [f32; 3]| {
                Rect::new(
                    rect.x + 12.0 * scale,
                    rect.y + top * scale,
                    rect.w - 24.0 * scale,
                    h * scale,
                )
            };
            let state_color = match standing {
                Standing::Known => KNOWN_BORDER,
                Standing::Ready => palette::TEXT,
                Standing::TooDear => REFUSED,
                Standing::Needs(_) | Standing::NextTurn => palette::TEXT_DISABLED,
            };
            for (label, line, color) in [
                (self.names[index], NAME_ROW, palette::HEADING),
                (self.infos[index], INFO_ROW, palette::TEXT_DISABLED),
                (self.effects[index], EFFECT_ROW, palette::TEXT),
                (self.states[index], STATE_ROW, state_color),
            ] {
                widgets::push_label(frame, label, inner(line), text_size(line[2]), color, true);
            }
            if *standing != Standing::Known {
                self.learns[index].draw(frame, &kit.button, scale);
            }
        }
        self.back.draw(frame, &kit.button, scale);
    }

    fn at(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        canvas_scaled(self.scale, self.origin, x, y, w, h)
    }
}

/// The top left of spell `index`'s card (reference px): a row for each level, the cards
/// of a row centered.
fn card_spot(index: usize) -> [f32; 2] {
    let level = BOOK[index].level;
    let in_row = |other: &&&Spell| other.level == level;
    let count = BOOK.iter().filter(in_row).count().max(1) as f32;
    let place = BOOK[..index].iter().filter(in_row).count() as f32;
    let [w, h] = CARD;
    let row_width = count * w + (count - 1.0) * CARD_GAP[0];
    let step = h + LEARN_GAP + STONE_BUTTON_SIZE[1] + CARD_GAP[1];
    [
        CENTER_X - row_width / 2.0 + place * (w + CARD_GAP[0]),
        CARDS_TOP + (level - 1) as f32 * step,
    ]
}

/// What learning a spell costs, or why it cannot be learned now.
fn state_text(spell: &Spell, standing: Standing, language: Language) -> String {
    let price = language.mana_amount(spell.mana, spell.learn);
    match standing {
        Standing::Known => language.tr(KNOWN).to_owned(),
        Standing::Ready => language.learning_price(&price),
        Standing::Needs(building) => language.needs_building(language.tr(building.name)),
        Standing::NextTurn => format!("{price} · {}", language.tr(NEXT_TURN)),
        Standing::TooDear => format!("{price} · {}", language.tr(TOO_DEAR)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::world::buildings::MAGE_TOWER;
    use crate::game::world::spells::{RADIANT_JUDGEMENT, SUNLANCE};

    #[test]
    fn every_text_is_translated() {
        for text in [
            TITLE, HINT, LEARN_TEXT, BACK_TEXT, KNOWN, NEXT_TURN, TOO_DEAR,
        ] {
            assert_ne!(Language::Ukrainian.tr(text), text, "{text}");
        }
    }

    #[test]
    fn a_card_tells_the_price_or_why_not() {
        let english = Language::English;
        assert_eq!(
            state_text(&SUNLANCE, Standing::Ready, english),
            "Learning costs 20 Dawn mana"
        );
        assert_eq!(state_text(&SUNLANCE, Standing::Known, english), "Learned");
        assert_eq!(
            state_text(&SUNLANCE, Standing::TooDear, english),
            "20 Dawn mana · Not enough mana"
        );
        assert_eq!(
            state_text(&RADIANT_JUDGEMENT, Standing::Needs(&MAGE_TOWER), english),
            "Needs the Mage Tower first"
        );
        let ukrainian = Language::Ukrainian;
        assert_eq!(
            state_text(&SUNLANCE, Standing::NextTurn, ukrainian),
            "20 мани Світанку · Одне заклинання за хід"
        );
        assert_eq!(
            state_text(&SUNLANCE, Standing::Ready, ukrainian),
            "Вивчення: 20 мани Світанку"
        );
    }

    #[test]
    fn the_cards_of_a_level_share_a_row_and_fit_the_screen() {
        let mut rows = Vec::new();
        for (index, spell) in BOOK.iter().enumerate() {
            let [x, y] = card_spot(index);
            assert!(x >= 0.0 && x + CARD[0] <= 1920.0, "card {index} across");
            let learn_bottom = y + CARD[1] + LEARN_GAP + STONE_BUTTON_SIZE[1];
            assert!(learn_bottom < BACK_TOP, "card {index} above Back");
            rows.push((spell.level, y));
        }
        for (level, y) in &rows {
            for (other, other_y) in &rows {
                assert_eq!(level == other, y == other_y);
            }
        }
    }
}
