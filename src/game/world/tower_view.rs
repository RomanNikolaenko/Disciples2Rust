//! A wizard's tower over the dimmed map (see [`super::towers`]), opened when a hero of
//! the player's stands on the tower's tile. A row for each spell it sells: the name, its
//! level, what a cast costs and does, and its price in gold or that it is known. A click
//! on a spell the treasury can pay for buys it into the faction's book (a spell it cannot
//! pay for shows its price in red and takes no clicks). "Back" or Esc returns to the map.
//!
//! UI coordinates are 1920x1080 reference pixels on the centered canvas (see
//! [`widgets::canvas_origin`]).

use super::battle_view::draw_frame;
use super::economy::Mana;
use super::spells::{Offer, Spell, Spellbook};
use super::towers::{MOST_SPELLS, Tower};
use crate::engine::render::ui_renderer::{LabelId, TextAlign, TextStyle, UiFrame, UiRenderer};
use crate::engine::ui::geometry::Rect;
use crate::engine::ui::hit::{Hit, HitShape, HitTarget, topmost_hit};
use crate::game::locale::Language;
use crate::game::menus::widgets::{
    self, STONE_BUTTON_SIZE, StoneButton, UiKit, canvas_origin, canvas_scaled, palette, push_flat,
};

/// Pointer ids from the base: "Back", then the spells' rows.
const BACK: usize = 0;
const FIRST_SPELL: usize = 1;
/// How many pointer ids the tower takes from its base.
pub const IDS: usize = FIRST_SPELL + MOST_SPELLS;

const TITLE: &str = "WIZARD'S TOWER";
const HINT: &str =
    "Click a spell to learn it for gold: any level, as many a turn as the gold pays for";
const BACK_TEXT: &str = "Back";
const KNOWN: &str = "Learned";
const TOO_DEAR: &str = "Not enough gold";

// Reference layout, centered on x = 960.
const CENTER_X: f32 = 960.0;
/// Top, height and text size of the title, the treasury's gold and the hint (or what
/// the last purchase did).
const TITLE_ROW: [f32; 3] = [92.0, 64.0, 46.0];
const GOLD_ROW: [f32; 3] = [160.0, 36.0, 26.0];
const HINT_ROW: [f32; 3] = [204.0, 30.0, 19.0];
/// The rows' width and first top; a row and the gap between rows. In a row: the name,
/// the level with a cast's price and what it does, and the price or state.
const ROW_WIDTH: f32 = 1100.0;
const ROWS_TOP: f32 = 256.0;
const ROW_HEIGHT: f32 = 92.0;
const ROW_GAP: f32 = 10.0;
const NAME_LINE: [f32; 3] = [6.0, 32.0, 22.0];
const INFO_LINE: [f32; 3] = [40.0, 24.0, 17.0];
const STATE_LINE: [f32; 3] = [64.0, 24.0, 17.0];
const BACK_TOP: f32 = 950.0;

const CARD_FILL: [u8; 4] = [16, 13, 11, 235];
const HOVER_BORDER: [u8; 4] = [190, 140, 86, 255];
const KNOWN_BORDER: [u8; 4] = [222, 168, 76, 255];
const TOO_DEAR_BORDER: [u8; 4] = [60, 45, 27, 255];
const REFUSED: [u8; 4] = [226, 120, 96, 255];

/// What the world screen has to act on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TowerEvent {
    Back,
    /// Buy this spell into the faction's book.
    Buy(&'static Spell),
}

pub struct TowerView {
    open: bool,
    base: usize,
    language: Language,
    /// The faction's own mana: a neutral spell's casts take it.
    mana: Mana,
    title: LabelId,
    gold: LabelId,
    hint: LabelId,
    /// Per row: the spell's name, its level with a cast and effect, and its price or
    /// state.
    names: [LabelId; MOST_SPELLS],
    infos: [LabelId; MOST_SPELLS],
    states: [LabelId; MOST_SPELLS],
    /// Texts the labels show now, in [`Self::labels`] order.
    shown: Vec<String>,
    back: StoneButton,
    /// As last refreshed: the spells the tower sells, where each stands, and the gold.
    spells: Vec<&'static Spell>,
    offers: Vec<Offer>,
    treasury_gold: u32,
    /// What the last purchase did, until the next click.
    note: Option<String>,
    scale: f32,
    origin: [f32; 2],
    viewport: [f32; 2],
}

impl TowerView {
    /// Pointer ids run from `base`, [`IDS`] of them (see [`Self::hit_test`]). `mana` is
    /// the faction's own.
    pub fn new(renderer: &mut UiRenderer, language: Language, mana: Mana, base: usize) -> Self {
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
            mana,
            title: renderer.create_label(language.tr(TITLE), bold),
            gold: renderer.create_label("", centered),
            hint: renderer.create_label("", centered),
            names: [(); MOST_SPELLS].map(|_| renderer.create_label("", bold)),
            infos: [(); MOST_SPELLS].map(|_| renderer.create_label("", centered)),
            states: [(); MOST_SPELLS].map(|_| renderer.create_label("", centered)),
            shown: Vec::new(),
            back,
            spells: Vec::new(),
            offers: Vec::new(),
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

    /// Opens over the map; refresh it before the next frame.
    pub fn open(&mut self) {
        self.open = true;
        self.note = None;
        self.back.reset_animation();
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    /// Shows what the last purchase did under the title.
    pub fn tell(&mut self, text: String) {
        self.note = Some(text);
    }

    /// The spells `tower` sells, where each stands for the faction's `book`, and the
    /// treasury's `gold`.
    pub fn refresh(&mut self, tower: &Tower, book: &Spellbook, gold: u32) {
        self.spells.clear();
        self.spells.extend_from_slice(tower.spells());
        self.offers.clear();
        self.offers
            .extend(self.spells.iter().map(|spell| book.offer(spell, gold)));
        self.treasury_gold = gold;
    }

    pub fn layout(&mut self, scale: f32, viewport: [f32; 2], kit: &UiKit) {
        self.scale = scale;
        self.viewport = viewport;
        self.origin = canvas_origin(scale, viewport);
        let [w, h] = STONE_BUTTON_SIZE;
        let rect = self.at(CENTER_X - w / 2.0, BACK_TOP, w, h);
        self.back.place(rect, &kit.button);
    }

    /// "Back" and the spells' rows (only those that can be bought take clicks), from
    /// the id base given to [`Self::new`].
    pub fn hit_test(&self, x: f32, y: f32, kit: &UiKit) -> Hit {
        let back = self.back.hit_target(self.base + BACK, &kit.button);
        let rows = self
            .offers
            .iter()
            .enumerate()
            .map(|(row, offer)| HitTarget {
                id: self.base + FIRST_SPELL + row,
                shape: HitShape::Rectangle(self.row_rect(row)),
                interactive: *offer == Offer::Ready,
            });
        topmost_hit(std::iter::once(back).chain(rows), x, y)
    }

    /// What a click on `id` (from [`Self::hit_test`]) asks for, if anything.
    pub fn click(&mut self, id: Option<usize>) -> Option<TowerEvent> {
        let local = id?.checked_sub(self.base)?;
        self.note = None;
        if local == BACK {
            return Some(TowerEvent::Back);
        }
        let row = local.checked_sub(FIRST_SPELL).filter(|_| local < IDS)?;
        let spell = self.spells.get(row)?;
        (self.offers.get(row) == Some(&Offer::Ready)).then_some(TowerEvent::Buy(spell))
    }

    pub fn animate(&mut self, hovered: Option<usize>, pressed: Option<usize>, dt: f32) {
        let back = Some(self.base + BACK);
        self.back.animate(hovered == back, pressed == back, dt);
    }

    /// Draws the tower over the map; `hovered` is the pointer's target.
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
            language.gold(self.treasury_gold, 0),
            self.note
                .clone()
                .unwrap_or_else(|| language.tr(HINT).to_owned()),
        ];
        let row = |index: usize| self.spells.get(index).zip(self.offers.get(index));
        texts.extend((0..MOST_SPELLS).map(|index| {
            row(index).map_or_else(String::new, |(spell, _)| language.tr(spell.name).to_owned())
        }));
        texts.extend((0..MOST_SPELLS).map(|index| {
            row(index).map_or_else(String::new, |(spell, _)| info(spell, self.mana, language))
        }));
        texts.extend((0..MOST_SPELLS).map(|index| {
            row(index).map_or_else(String::new, |(spell, offer)| {
                offer_text(spell, *offer, language)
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
        let line = |[top, h, _]: [f32; 3]| self.at(CENTER_X - 760.0, top, 1520.0, h);
        let hint_color = if self.note.is_some() {
            palette::HEADING
        } else {
            palette::TEXT_DISABLED
        };
        for (label, spot, color) in [
            (self.title, TITLE_ROW, palette::TEXT),
            (self.gold, GOLD_ROW, palette::HEADING),
            (self.hint, HINT_ROW, hint_color),
        ] {
            widgets::push_label(frame, label, line(spot), text_size(spot[2]), color, true);
        }

        for (index, offer) in self.offers.iter().enumerate() {
            let rect = self.row_rect(index);
            let hovered = hovered == Some(self.base + FIRST_SPELL + index);
            let border = match offer {
                Offer::Known => KNOWN_BORDER,
                Offer::TooDear => TOO_DEAR_BORDER,
                Offer::Ready if hovered => HOVER_BORDER,
                Offer::Ready => palette::ROW_LINE,
            };
            draw_frame(frame, kit, rect, scale, border, CARD_FILL);
            let (name_color, state_color) = match offer {
                Offer::Ready => (palette::HEADING, palette::TEXT),
                Offer::Known => (palette::HEADING, KNOWN_BORDER),
                Offer::TooDear => (palette::TEXT_DISABLED, REFUSED),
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
        [self.gold, self.hint]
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

/// A spell's level, what a cast costs (in `faction` mana for a neutral one) and what it
/// does: "Level 2 · A cast: 20 Dawn mana · 35 damage to each fighter of an enemy squad".
fn info(spell: &Spell, faction: Mana, language: Language) -> String {
    let cast = language.spell_info(spell.level, spell.mana_for(faction), spell.cast);
    format!("{cast} · {}", language.spell_effect(spell.effect))
}

/// What the tower asks for a spell, or that it is known.
fn offer_text(spell: &Spell, offer: Offer, language: Language) -> String {
    let price = language.gold_amount(spell.price);
    match offer {
        Offer::Ready => price,
        Offer::Known => language.tr(KNOWN).to_owned(),
        Offer::TooDear => format!("{price} · {}", language.tr(TOO_DEAR)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::world::spells::{HAILSTORM, SUNLANCE};

    #[test]
    fn every_text_is_translated() {
        for text in [TITLE, HINT, BACK_TEXT, KNOWN, TOO_DEAR] {
            assert!(crate::game::locale::is_translated(text), "{text}");
        }
        let english = Language::English;
        assert_eq!(
            info(&HAILSTORM, Mana::Dawn, english),
            "Level 2 · A cast: 20 Dawn mana · 35 damage to each fighter of an enemy squad"
        );
        assert_eq!(offer_text(&HAILSTORM, Offer::Ready, english), "350 gold");
        let ukrainian = Language::Ukrainian;
        assert_eq!(
            offer_text(&SUNLANCE, Offer::TooDear, ukrainian),
            "150 золота · Бракує золота"
        );
        assert_eq!(offer_text(&SUNLANCE, Offer::Known, ukrainian), "Вивчено");
    }

    #[test]
    fn the_rows_fit_between_the_hint_and_back() {
        const {
            let rows = ROWS_TOP + MOST_SPELLS as f32 * (ROW_HEIGHT + ROW_GAP);
            assert!(ROWS_TOP > HINT_ROW[0] + HINT_ROW[1]);
            assert!(rows < BACK_TOP);
            assert!(STATE_LINE[0] + STATE_LINE[1] <= ROW_HEIGHT);
        }
    }
}
