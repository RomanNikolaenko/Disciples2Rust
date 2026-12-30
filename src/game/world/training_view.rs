//! A training camp over the dimmed map (see [`super::training`]), opened when a hero of
//! the player's stands on the camp's tile. Under the title: the treasury's gold and a
//! hint (or what the last lesson did). A row for the hero and for each fighter it leads:
//! its portrait, its name with its level and experience, the experience a lesson adds
//! and what it grows into, and the lesson's price, or the price in red, or the building
//! its branch waits for. A click on a fighter whose lesson can be had trains it. "Back"
//! or Esc returns to the map.
//!
//! UI coordinates are 1920x1080 reference pixels on the centered canvas (see
//! [`widgets::canvas_origin`]).

use super::battle_view::draw_frame;
use super::experience::{self, Growth};
use super::figure::FigureKind;
use super::squad::LANES;
use super::training::{Pupil, Standing, Trainee};
use crate::engine::render::ui_renderer::{
    LabelId, SpriteMaterial, TextAlign, TextStyle, UiFrame, UiRenderer,
};
use crate::engine::ui::geometry::Rect;
use crate::engine::ui::hit::{Hit, HitShape, HitTarget, topmost_hit};
use crate::game::locale::Language;
use crate::game::menus::gothic::Portrait;
use crate::game::menus::widgets::{
    self, FULL_UV, STONE_BUTTON_SIZE, StoneButton, UiKit, canvas_origin, canvas_scaled, palette,
    push_flat, push_image,
};

/// The most rows: the hero and a fighter in each other place of its squad.
const ROWS: usize = 2 * LANES;
/// Pointer ids from the base: "Back", then the rows.
const BACK: usize = 0;
const FIRST_ROW: usize = 1;
/// How many pointer ids the camp takes from its base.
pub const IDS: usize = FIRST_ROW + ROWS;

const TITLE: &str = "TRAINING CAMP";
const HINT: &str =
    "Click a fighter to fill its experience bar for gold: it grows as after a battle";
const BACK_TEXT: &str = "Back";
const TOO_DEAR: &str = "Not enough gold";

// Reference layout, centered on x = 960.
const CENTER_X: f32 = 960.0;
/// Top, height and text size of the title, the treasury's gold and the hint (or what
/// the last lesson did).
const TITLE_ROW: [f32; 3] = [92.0, 64.0, 46.0];
const GOLD_ROW: [f32; 3] = [160.0, 36.0, 26.0];
const HINT_ROW: [f32; 3] = [204.0, 30.0, 19.0];
/// The rows' width and first top; a row and the gap between rows. In a row, right of
/// the portrait: the name with the level and experience, the lesson, and its price or
/// why it cannot be had.
const ROW_WIDTH: f32 = 1100.0;
const ROWS_TOP: f32 = 256.0;
const ROW_HEIGHT: f32 = 92.0;
const ROW_GAP: f32 = 10.0;
/// The portrait at a row's left (a portrait's shape, 7:8) and its inset.
const PORTRAIT: [f32; 2] = [70.0, 80.0];
const INSET: f32 = 6.0;
const NAME_LINE: [f32; 3] = [6.0, 32.0, 22.0];
const INFO_LINE: [f32; 3] = [40.0, 24.0, 17.0];
const STATE_LINE: [f32; 3] = [64.0, 24.0, 17.0];
const BACK_TOP: f32 = 950.0;

const CARD_FILL: [u8; 4] = [16, 13, 11, 235];
const HOVER_BORDER: [u8; 4] = [190, 140, 86, 255];
const HERO_BORDER: [u8; 4] = [222, 168, 76, 255];
const REFUSED_BORDER: [u8; 4] = [60, 45, 27, 255];
const REFUSED: [u8; 4] = [226, 120, 96, 255];
const NO_PORTRAIT: [u8; 4] = [40, 33, 26, 255];

/// What the world screen has to act on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrainingEvent {
    Back,
    /// Fill this fighter's bar.
    Train(Trainee),
}

pub struct TrainingView {
    open: bool,
    base: usize,
    language: Language,
    title: LabelId,
    gold: LabelId,
    hint: LabelId,
    /// Per row: the name with the level and experience, the lesson, and its price or
    /// state.
    names: [LabelId; ROWS],
    infos: [LabelId; ROWS],
    states: [LabelId; ROWS],
    /// Texts the labels show now, in [`Self::labels`] order.
    shown: Vec<String>,
    back: StoneButton,
    /// As last refreshed: what the hero is called, it and its fighters, and the treasury's
    /// gold.
    hero: String,
    pupils: Vec<Pupil>,
    treasury_gold: u32,
    /// What the last lesson did, until the next click.
    note: Option<String>,
    scale: f32,
    origin: [f32; 2],
}

impl TrainingView {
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
            gold: renderer.create_label("", centered),
            hint: renderer.create_label("", centered),
            names: [(); ROWS].map(|_| renderer.create_label("", bold)),
            infos: [(); ROWS].map(|_| renderer.create_label("", centered)),
            states: [(); ROWS].map(|_| renderer.create_label("", centered)),
            shown: Vec::new(),
            back,
            hero: String::new(),
            pupils: Vec::new(),
            treasury_gold: 0,
            note: None,
            scale: 1.0,
            origin: [0.0; 2],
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

    /// Shows what the last lesson did under the title.
    pub fn tell(&mut self, text: String) {
        self.note = Some(text);
    }

    /// The hero, called `hero`, and its fighters with their lessons (see
    /// [`super::training::pupils`]), and the treasury's `gold`.
    pub fn refresh(&mut self, hero: &str, mut pupils: Vec<Pupil>, gold: u32) {
        if self.hero != hero {
            hero.clone_into(&mut self.hero);
        }
        pupils.truncate(ROWS);
        self.pupils = pupils;
        self.treasury_gold = gold;
    }

    pub fn layout(&mut self, scale: f32, viewport: [f32; 2], kit: &UiKit) {
        self.scale = scale;
        self.origin = canvas_origin(scale, viewport);
        let [w, h] = STONE_BUTTON_SIZE;
        let rect = self.at(CENTER_X - w / 2.0, BACK_TOP, w, h);
        self.back.place(rect, &kit.button);
    }

    /// "Back" and the rows (only those whose lesson can be had take clicks), from the id
    /// base given to [`Self::new`].
    pub fn hit_test(&self, x: f32, y: f32, kit: &UiKit) -> Hit {
        let back = self.back.hit_target(self.base + BACK, &kit.button);
        let rows = self
            .pupils
            .iter()
            .enumerate()
            .map(|(row, pupil)| HitTarget {
                id: self.base + FIRST_ROW + row,
                shape: HitShape::Rectangle(self.row_rect(row)),
                interactive: pupil.standing == Standing::Ready,
            });
        topmost_hit(std::iter::once(back).chain(rows), x, y)
    }

    /// What a click on `id` (from [`Self::hit_test`]) asks for, if anything.
    pub fn click(&mut self, id: Option<usize>) -> Option<TrainingEvent> {
        let local = id?.checked_sub(self.base)?;
        self.note = None;
        if local == BACK {
            return Some(TrainingEvent::Back);
        }
        let row = local.checked_sub(FIRST_ROW).filter(|_| local < IDS)?;
        let pupil = self.pupils.get(row)?;
        (pupil.standing == Standing::Ready).then_some(TrainingEvent::Train(pupil.trainee))
    }

    pub fn animate(&mut self, hovered: Option<usize>, pressed: Option<usize>, dt: f32) {
        let back = Some(self.base + BACK);
        self.back.animate(hovered == back, pressed == back, dt);
    }

    /// Draws the camp over the map; `hovered` is the pointer's target, `portraits` the
    /// pictures of the kinds that have one.
    pub fn draw(
        &mut self,
        renderer: &mut UiRenderer,
        frame: &mut UiFrame,
        kit: &UiKit,
        hovered: Option<usize>,
        portraits: &[(&'static FigureKind, Portrait)],
    ) {
        if !self.open {
            return;
        }
        let scale = self.scale;
        let language = self.language;

        // Texts: set again only when they change.
        let mut texts = vec![
            language.gold(self.treasury_gold, 0),
            self.note
                .clone()
                .unwrap_or_else(|| language.tr(HINT).to_owned()),
        ];
        let pupil = |index: usize| self.pupils.get(index);
        texts.extend(
            (0..ROWS).map(|index| {
                pupil(index).map_or_else(String::new, |p| name(p, &self.hero, language))
            }),
        );
        texts.extend((0..ROWS).map(|index| {
            pupil(index).map_or_else(String::new, |p| {
                language.lesson(p.lesson.points, &grows_into(p.lesson.growth, language))
            })
        }));
        texts.extend(
            (0..ROWS).map(|index| pupil(index).map_or_else(String::new, |p| state(p, language))),
        );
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

        for (index, pupil) in self.pupils.iter().enumerate() {
            let rect = self.row_rect(index);
            let ready = pupil.standing == Standing::Ready;
            let hovered = hovered == Some(self.base + FIRST_ROW + index);
            let border = match (ready, hovered, pupil.trainee) {
                (false, _, _) => REFUSED_BORDER,
                (true, true, _) => HOVER_BORDER,
                (true, false, Trainee::Hero) => HERO_BORDER,
                (true, false, Trainee::Unit(_)) => palette::ROW_LINE,
            };
            draw_frame(frame, kit, rect, scale, border, CARD_FILL);
            let [portrait_w, portrait_h] = PORTRAIT;
            let picture = Rect::new(
                rect.x + INSET * scale,
                rect.y + (ROW_HEIGHT - portrait_h) / 2.0 * scale,
                portrait_w * scale,
                portrait_h * scale,
            );
            let portrait = portraits
                .iter()
                .find(|(known, _)| std::ptr::eq(*known, pupil.kind))
                .map(|(_, portrait)| portrait.picture);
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

/// A pupil's name (`hero` the hero's), level and experience: "Aegis Knight · Level 1 · 30 /
/// 100".
fn name(pupil: &Pupil, hero: &str, language: Language) -> String {
    let rank = pupil.rank;
    let needed = experience::needed(pupil.kind, rank.level);
    format!(
        "{} · {}",
        match pupil.trainee {
            Trainee::Hero => hero,
            Trainee::Unit(_) => language.tr(pupil.kind.name),
        },
        language.rank(rank.level, rank.experience, needed)
    )
}

/// What a lesson makes of a fighter: its next level, or the next kind of its branch.
pub fn grows_into(growth: Growth, language: Language) -> String {
    match growth {
        Growth::Same => String::new(),
        Growth::Level(level) => language.level(level),
        Growth::Became(kind) | Growth::Waits(kind) => language.tr(kind.name).to_owned(),
    }
}

/// A lesson's price, or why it cannot be had.
fn state(pupil: &Pupil, language: Language) -> String {
    let price = language.gold_amount(pupil.lesson.price);
    match pupil.standing {
        Standing::Ready => price,
        Standing::TooDear => format!("{price} · {}", language.tr(TOO_DEAR)),
        Standing::Closed(building) => language.needs_building(language.tr(building.name)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::world::buildings::Buildings;
    use crate::game::world::experience::{Branches, Rank};
    use crate::game::world::figure::{AEGIS_KNIGHT, PALADIN};
    use crate::game::world::squad::{Cell, Squad};
    use crate::game::world::training::pupils;

    #[test]
    fn every_text_is_translated() {
        for text in [TITLE, HINT, BACK_TEXT, TOO_DEAR] {
            assert!(crate::game::locale::is_translated(text), "{text}");
        }
        let mut squad = Squad::new(&PALADIN, Cell::FRONT_MIDDLE);
        squad
            .add_ranked(&AEGIS_KNIGHT, Rank::new(1, 30), u32::MAX, Cell::all()[0])
            .unwrap();
        let buildings = Buildings::default();
        let pupils = pupils(
            &PALADIN,
            Rank::new(1, 40),
            &squad,
            Branches::Built(&buildings),
            100,
        );
        let english = Language::English;
        let hero = &pupils[0];
        let called = "Paladin the Bold";
        assert_eq!(
            name(hero, called, english),
            "Paladin the Bold · Level 1 · 40 / 150"
        );
        assert_eq!(
            name(&pupils[1], called, english),
            "Aegis Knight · Level 1 · 30 / 100"
        );
        assert_eq!(
            english.lesson(hero.lesson.points, &grows_into(hero.lesson.growth, english)),
            "+110 experience → level 2"
        );
        assert_eq!(state(hero, english), "110 gold · Not enough gold");
        let ukrainian = Language::Ukrainian;
        let knight = &pupils[1];
        assert_eq!(
            ukrainian.lesson(
                knight.lesson.points,
                &grows_into(knight.lesson.growth, ukrainian)
            ),
            format!("+70 досвіду → {}", ukrainian.tr("Gilded Aegis"))
        );
        assert_eq!(
            state(knight, ukrainian),
            ukrainian.needs_building(ukrainian.tr("Gilded Hall"))
        );
    }

    #[test]
    fn the_rows_fit_between_the_hint_and_back() {
        const {
            let rows = ROWS_TOP + ROWS as f32 * (ROW_HEIGHT + ROW_GAP);
            assert!(ROWS_TOP > HINT_ROW[0] + HINT_ROW[1]);
            assert!(rows < BACK_TOP);
            assert!(STATE_LINE[0] + STATE_LINE[1] <= ROW_HEIGHT);
            assert!(PORTRAIT[1] <= ROW_HEIGHT);
        }
    }
}
