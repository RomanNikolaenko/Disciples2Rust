//! The faction's spell book over the dimmed map, opened by "Spells" on the map. Each
//! spell of the book (see [`super::spells`]) shows on a card, a row for each level: its
//! name, its level and what a cast costs, what it does, and what learning it costs or
//! why it cannot be learned now; "Learn" under the card learns it for its mana. Under a
//! learned spell "Cast" closes the book to aim it at a tile on the map (see
//! [`super::spells::aim_at`]). Spells from outside the book bought at a wizard's tower
//! join their level's row once known. "Back" or Esc returns to the map.
//!
//! UI coordinates are 1920x1080 reference pixels on the centered canvas (see
//! [`widgets::canvas_origin`]).

use super::battle_view::draw_frame;
use super::buildings::Buildings;
use super::economy::Mana;
use super::economy::Treasury;
use super::spells::{Casting, Spell, Spellbook, Standing, TOP_LEVEL, every_spell};
use crate::engine::render::ui_renderer::{LabelId, TextAlign, TextStyle, UiFrame, UiRenderer};
use crate::engine::ui::geometry::Rect;
use crate::engine::ui::hit::{Hit, topmost_hit};
use crate::game::locale::Language;
use crate::game::menus::widgets::{
    self, STONE_BUTTON_SIZE, StoneButton, UiKit, canvas_origin, canvas_scaled, palette,
};

/// Pointer ids from the base: "Back", then each spell's "Learn" or "Cast" (whichever its
/// card shows) in [`every_spell`] order.
const BACK: usize = 0;
const FIRST_ACTION: usize = 1;
/// The most spells of one level, which share a row: each card is as wide as its button.
pub const MOST_IN_ROW: usize =
    ((ROW_WIDTH + CARD_GAP[0]) / (STONE_BUTTON_SIZE[0] + CARD_GAP[0])) as usize;
/// How many pointer ids the book takes from its base.
pub const IDS: usize = FIRST_ACTION + MOST_IN_ROW * TOP_LEVEL as usize;

const TITLE: &str = "SPELLS";
const HINT: &str = "Learn one spell a turn; cast each learned spell once a turn";
const LEARN_TEXT: &str = "Learn";
const CAST_TEXT: &str = "Cast";
const BACK_TEXT: &str = "Back";
const KNOWN: &str = "Learned";
const CAST_THIS_TURN: &str = "Learned · cast this turn";
const CAST_TOO_DEAR: &str = "Learned · not enough mana";
const NEXT_TURN: &str = "One spell a turn";
const TOO_DEAR: &str = "Not enough mana";
const ELSEWHERE: &str = "Sold at wizard's towers";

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
/// The widest a row of cards gets: more cards in a row are narrower.
const ROW_WIDTH: f32 = 1840.0;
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
    /// Aim the spell at a tile on the map.
    Cast(&'static Spell),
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
    /// Every spell of the game, in [`every_spell`] order; per spell below.
    spells: Vec<&'static Spell>,
    /// The spells the book shows, by index into `spells`: the book's own, then those
    /// known from elsewhere. Set by [`Self::refresh`], placed by [`Self::layout`].
    cards: Vec<usize>,
    /// Per spell: its name, level and cast, effect, and learning or state.
    names: Vec<LabelId>,
    infos: Vec<LabelId>,
    effects: Vec<LabelId>,
    states: Vec<LabelId>,
    /// Where each spell stands, and whether it can be cast, as last refreshed.
    standings: Vec<Standing>,
    castings: Vec<Casting>,
    /// Texts the labels show now: the mana, then the states (the rest never change).
    shown: Vec<String>,
    /// Per card, "Learn" under a spell not learned yet and "Cast" under a learned one, in
    /// the same place.
    learns: Vec<StoneButton>,
    casts: Vec<StoneButton>,
    back: StoneButton,
    scale: f32,
    origin: [f32; 2],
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
        let spells: Vec<&'static Spell> = every_spell().collect();
        let mut buttons = |text| -> Vec<StoneButton> {
            spells
                .iter()
                .map(|_| {
                    let button = StoneButton::new(renderer, text, false);
                    button.relabel(renderer, language);
                    button
                })
                .collect()
        };
        let learns = buttons(LEARN_TEXT);
        let casts = buttons(CAST_TEXT);
        let label =
            |renderer: &mut UiRenderer, text: &str, style| renderer.create_label(text, style);
        let names = spells
            .iter()
            .map(|spell| label(renderer, language.tr(spell.name), bold))
            .collect();
        let infos = spells
            .iter()
            .map(|spell| {
                label(
                    renderer,
                    &language.spell_info(spell.level, spell.mana_for(mana), spell.cast),
                    centered,
                )
            })
            .collect();
        let effects = spells
            .iter()
            .map(|spell| label(renderer, &language.spell_effect(spell.effect), centered))
            .collect();
        let states = spells
            .iter()
            .map(|_| label(renderer, "", centered))
            .collect();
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
            standings: vec![Standing::Known; spells.len()],
            castings: vec![Casting::Unknown; spells.len()],
            shown: vec![String::new(); 1 + spells.len()],
            cards: Vec::new(),
            spells,
            learns,
            casts,
            back,
            scale: 1.0,
            origin: [0.0; 2],
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Opens over the map; refresh it before the next frame.
    pub fn open(&mut self) {
        self.open = true;
        self.back.reset_animation();
        for button in self.learns.iter_mut().chain(&mut self.casts) {
            button.reset_animation();
        }
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    /// Where each spell stands for the faction's `book`, with the capital's `buildings`
    /// and `treasury`: "Learn" is open for those that can be learned now, "Cast" for
    /// those that can be cast. Also which cards show: the book's own and those known
    /// from elsewhere (only a tower adds one, while the book is closed); lay the book out
    /// after a refresh that changes them.
    pub fn refresh(&mut self, book: &Spellbook, buildings: &Buildings, treasury: &Treasury) {
        self.cards.clear();
        for (index, spell) in self.spells.iter().copied().enumerate() {
            self.standings[index] = book.standing(spell, buildings, treasury);
            self.castings[index] = book.casting(spell, treasury);
            self.learns[index].enabled = self.standings[index] == Standing::Ready;
            self.casts[index].enabled = self.castings[index] == Casting::Ready;
            if self.standings[index] != Standing::Elsewhere {
                self.cards.push(index);
            }
        }
    }

    /// The button card `index` shows: "Cast" once the spell is learned, "Learn" before.
    fn action(&self, index: usize) -> &StoneButton {
        if self.standings[index] == Standing::Known {
            &self.casts[index]
        } else {
            &self.learns[index]
        }
    }

    pub fn layout(&mut self, scale: f32, viewport: [f32; 2], kit: &UiKit) {
        self.scale = scale;
        self.origin = canvas_origin(scale, viewport);
        let [w, h] = STONE_BUTTON_SIZE;
        let rect = self.at(CENTER_X - w / 2.0, BACK_TOP, w, h);
        self.back.place(rect, &kit.button);
        for place in 0..self.cards.len() {
            let [x, y, card_w] = card_spot(&self.levels(), place);
            let rect = self.at(x + (card_w - w) / 2.0, y + CARD[1] + LEARN_GAP, w, h);
            let index = self.cards[place];
            self.learns[index].place(rect, &kit.button);
            self.casts[index].place(rect, &kit.button);
        }
    }

    /// The levels of the cards shown, in order.
    fn levels(&self) -> Vec<u32> {
        self.cards
            .iter()
            .map(|&index| self.spells[index].level)
            .collect()
    }

    /// "Back" and each spell's "Learn" or "Cast", from the id base given to
    /// [`Self::new`].
    pub fn hit_test(&self, x: f32, y: f32, kit: &UiKit) -> Hit {
        let back = self.back.hit_target(self.base + BACK, &kit.button);
        let actions = self.cards.iter().map(|&index| {
            self.action(index)
                .hit_target(self.base + FIRST_ACTION + index, &kit.button)
        });
        topmost_hit(std::iter::once(back).chain(actions), x, y)
    }

    /// What a click on `id` (from [`Self::hit_test`]) asks for, if anything.
    pub fn click(&self, id: Option<usize>) -> Option<SpellsEvent> {
        let local = id?.checked_sub(self.base)?;
        if local == BACK {
            return Some(SpellsEvent::Back);
        }
        let index = local.checked_sub(FIRST_ACTION)?;
        if !self.cards.contains(&index) {
            return None;
        }
        let spell = *self.spells.get(index)?;
        let event = if self.standings[index] == Standing::Known {
            SpellsEvent::Cast(spell)
        } else {
            SpellsEvent::Learn(spell)
        };
        self.action(index).enabled.then_some(event)
    }

    pub fn animate(&mut self, hovered: Option<usize>, pressed: Option<usize>, dt: f32) {
        let back = Some(self.base + BACK);
        self.back.animate(hovered == back, pressed == back, dt);
        for index in 0..self.spells.len() {
            let id = Some(self.base + FIRST_ACTION + index);
            let (hover, press) = (hovered == id, pressed == id);
            // Only the button shown lights up.
            let known = self.standings[index] == Standing::Known;
            self.learns[index].animate(hover && !known, press && !known, dt);
            self.casts[index].animate(hover && known, press && known, dt);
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

        // Texts that change: set again only when they do.
        let mana = self.mana;
        let mut texts = vec![language.resource(language.tr(mana.name()), treasury.mana(mana), 0)];
        texts.extend(
            self.spells
                .iter()
                .zip(self.standings.iter().zip(&self.castings))
                .map(|(spell, (standing, casting))| {
                    state_text(spell, mana, *standing, *casting, language)
                }),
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

        let levels = self.levels();
        for (place, &index) in self.cards.iter().enumerate() {
            let standing = &self.standings[index];
            let [x, y, w] = card_spot(&levels, place);
            let rect = self.at(x, y, w, CARD[1]);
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
                Standing::Known if self.castings[index] == Casting::TooDear => REFUSED,
                Standing::Known => KNOWN_BORDER,
                Standing::Ready => palette::TEXT,
                Standing::TooDear => REFUSED,
                Standing::Needs(_) | Standing::NextTurn | Standing::Elsewhere => {
                    palette::TEXT_DISABLED
                }
            };
            for (label, line, color) in [
                (self.names[index], NAME_ROW, palette::HEADING),
                (self.infos[index], INFO_ROW, palette::TEXT_DISABLED),
                (self.effects[index], EFFECT_ROW, palette::TEXT),
                (self.states[index], STATE_ROW, state_color),
            ] {
                widgets::push_label(frame, label, inner(line), text_size(line[2]), color, true);
            }
            self.action(index).draw(frame, &kit.button, scale);
        }
        self.back.draw(frame, &kit.button, scale);
    }

    fn at(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        canvas_scaled(self.scale, self.origin, x, y, w, h)
    }
}

/// The top left and width of the card at `place` among cards of `levels` (reference
/// px): a row for each level, the cards of a row centered, narrower when more than
/// [`ROW_WIDTH`] holds at full width.
fn card_spot(levels: &[u32], place: usize) -> [f32; 3] {
    let level = levels[place];
    let in_row = |other: &&u32| **other == level;
    let count = levels.iter().filter(in_row).count().max(1) as f32;
    let before = levels[..place].iter().filter(in_row).count() as f32;
    let w = CARD[0].min((ROW_WIDTH - (count - 1.0) * CARD_GAP[0]) / count);
    let row_width = count * w + (count - 1.0) * CARD_GAP[0];
    let step = CARD[1] + LEARN_GAP + STONE_BUTTON_SIZE[1] + CARD_GAP[1];
    [
        CENTER_X - row_width / 2.0 + before * (w + CARD_GAP[0]),
        CARDS_TOP + (level - 1) as f32 * step,
        w,
    ]
}

/// What learning a spell costs (in the faction's `mana`), or why it cannot be learned
/// now; once learned, why it cannot be cast now, if it cannot.
fn state_text(
    spell: &Spell,
    mana: Mana,
    standing: Standing,
    casting: Casting,
    language: Language,
) -> String {
    let price = language.mana_amount(spell.mana_for(mana), spell.learn);
    match standing {
        Standing::Known => language
            .tr(match casting {
                Casting::CastThisTurn => CAST_THIS_TURN,
                Casting::TooDear => CAST_TOO_DEAR,
                Casting::Ready | Casting::Unknown => KNOWN,
            })
            .to_owned(),
        Standing::Ready => language.learning_price(&price),
        Standing::Needs(building) => language.needs_building(language.tr(building.name)),
        Standing::NextTurn => format!("{price} · {}", language.tr(NEXT_TURN)),
        Standing::TooDear => format!("{price} · {}", language.tr(TOO_DEAR)),
        Standing::Elsewhere => language.tr(ELSEWHERE).to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::world::samples::{MAGE_TOWER, RADIANT_JUDGEMENT, SUNLANCE};

    #[test]
    fn every_text_is_translated() {
        for text in [
            TITLE,
            HINT,
            LEARN_TEXT,
            CAST_TEXT,
            BACK_TEXT,
            KNOWN,
            CAST_THIS_TURN,
            CAST_TOO_DEAR,
            NEXT_TURN,
            TOO_DEAR,
            ELSEWHERE,
        ] {
            assert_ne!(Language::Ukrainian.tr(text), text, "{text}");
        }
    }

    #[test]
    fn a_card_tells_the_price_or_why_not() {
        let english = Language::English;
        assert_eq!(
            state_text(
                &SUNLANCE,
                Mana::Dawn,
                Standing::Ready,
                Casting::Unknown,
                english
            ),
            "Learning costs 20 Dawn mana"
        );
        assert_eq!(
            state_text(
                &SUNLANCE,
                Mana::Dawn,
                Standing::Known,
                Casting::Ready,
                english
            ),
            "Learned"
        );
        assert_eq!(
            state_text(
                &SUNLANCE,
                Mana::Dawn,
                Standing::TooDear,
                Casting::Unknown,
                english
            ),
            "20 Dawn mana · Not enough mana"
        );
        assert_eq!(
            state_text(
                &RADIANT_JUDGEMENT,
                Mana::Dawn,
                Standing::Needs(&MAGE_TOWER),
                Casting::Unknown,
                english
            ),
            "Needs the Mage Tower first"
        );
        let ukrainian = Language::Ukrainian;
        assert_eq!(
            state_text(
                &SUNLANCE,
                Mana::Dawn,
                Standing::NextTurn,
                Casting::Unknown,
                ukrainian
            ),
            "20 мани Світанку · Одне заклинання за хід"
        );
        assert_eq!(
            state_text(
                &SUNLANCE,
                Mana::Dawn,
                Standing::Ready,
                Casting::Unknown,
                ukrainian
            ),
            "Вивчення: 20 мани Світанку"
        );
        assert_eq!(
            state_text(
                &SUNLANCE,
                Mana::Dawn,
                Standing::Known,
                Casting::CastThisTurn,
                ukrainian
            ),
            "Вивчено · уже чаровано цього ходу"
        );
        assert_eq!(
            state_text(
                &SUNLANCE,
                Mana::Dawn,
                Standing::Known,
                Casting::TooDear,
                english
            ),
            "Learned · not enough mana"
        );
    }

    #[test]
    fn the_cards_of_a_level_share_a_row_and_fit_the_screen() {
        // The book alone, and with every spell from elsewhere known.
        let book: Vec<u32> = every_spell()
            .filter(|spell| spell.mana.is_some())
            .map(|spell| spell.level)
            .collect();
        let all: Vec<u32> = every_spell().map(|spell| spell.level).collect();
        // And as many as the data files may hold.
        let most: Vec<u32> = (1..=TOP_LEVEL)
            .flat_map(|level| [level; MOST_IN_ROW])
            .collect();
        for levels in [book, all, most] {
            let mut rows = Vec::new();
            for place in 0..levels.len() {
                let [x, y, w] = card_spot(&levels, place);
                assert!(x >= 0.0 && x + w <= 1920.0, "card {place} across");
                assert!(w >= STONE_BUTTON_SIZE[0], "card {place} holds its button");
                if place > 0 && levels[place - 1] == levels[place] {
                    let [before, _, _] = card_spot(&levels, place - 1);
                    assert!(before + w < x, "card {place} clear of the one before");
                }
                let learn_bottom = y + CARD[1] + LEARN_GAP + STONE_BUTTON_SIZE[1];
                assert!(learn_bottom < BACK_TOP, "card {place} above Back");
                rows.push((levels[place], y));
            }
            for (level, y) in &rows {
                for (other, other_y) in &rows {
                    assert_eq!(level == other, y == other_y);
                }
            }
        }
        // The book alone keeps its full width.
        assert_eq!(card_spot(&[1, 1, 1, 2, 2], 0)[2], CARD[0]);
    }
}
