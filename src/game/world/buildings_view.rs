//! The capital's buildings over the dimmed map, opened by "Buildings" on the capital's
//! screen (see [`super::squad_view`]). Each building of the tree (see
//! [`super::buildings`]) shows on a card, a row for each step down the tree: its name,
//! the branch or the level of spells it opens and its price, or why it cannot go up
//! now; "Build" under the card puts it up for its gold. "Back" returns to the capital's
//! screen.
//!
//! UI coordinates are 1920x1080 reference pixels on the centered canvas (see
//! [`widgets::canvas_origin`]).

use super::battle_view::draw_frame;
use super::buildings::{self, Building, Buildings, Opens, Standing, tree};
use crate::engine::render::ui_renderer::{LabelId, TextAlign, TextStyle, UiFrame, UiRenderer};
use crate::engine::ui::geometry::Rect;
use crate::engine::ui::hit::{Hit, topmost_hit};
use crate::game::locale::Language;
use crate::game::menus::widgets::{
    self, STONE_BUTTON_SIZE, StoneButton, UiKit, canvas_origin, canvas_scaled, palette,
};

/// Pointer ids from the base: "Back", then each building's "Build" in [`tree`] order.
const BACK: usize = 0;
const FIRST_BUILD: usize = 1;
/// How many cards fit side by side (buildings as far down the tree), and how many rows
/// of them above "Back".
const MOST_IN_ROW: usize = ((1920.0 + CARD_GAP[0]) / (CARD[0] + CARD_GAP[0])) as usize;
const MOST_ROWS: usize = ((BACK_TOP - CARDS_TOP) / ROW_STEP) as usize;
/// How many pointer ids the window takes from its base.
pub const IDS: usize = FIRST_BUILD + MOST_IN_ROW * MOST_ROWS;

const TITLE: &str = "BUILDINGS";
const HINT: &str = "A building opens a branch of fighters or a level of spells";
const BUILD_TEXT: &str = "Build";
const BACK_TEXT: &str = "Back";
const BUILT: &str = "Built";
const NEXT_TURN: &str = "One building a turn";
const TOO_DEAR: &str = "Not enough gold";
const GOLD: &str = "Gold";

// Reference layout, centered on x = 960.
const CENTER_X: f32 = 960.0;
/// Top, height and text size of the title, the treasury's gold and the hint.
const TITLE_ROW: [f32; 3] = [150.0, 64.0, 46.0];
const GOLD_ROW: [f32; 3] = [222.0, 36.0, 26.0];
const HINT_ROW: [f32; 3] = [268.0, 30.0, 20.0];
/// A card, the gaps between cards (across a row, and from a row's "Build" down to the
/// next row) and the first row's top.
const CARD: [f32; 2] = [460.0, 170.0];
const CARD_GAP: [f32; 2] = [40.0, 36.0];
const CARDS_TOP: f32 = 336.0;
/// Within a card: top, height and text size of the name, the branch and the price or
/// why it cannot go up.
const NAME_ROW: [f32; 3] = [20.0, 38.0, 28.0];
const BRANCH_ROW: [f32; 3] = [66.0, 30.0, 20.0];
const STATE_ROW: [f32; 3] = [114.0, 30.0, 19.0];
/// Between a card and its "Build".
const BUILD_GAP: f32 = 14.0;
const BACK_TOP: f32 = 950.0;
/// From one row of cards to the next.
const ROW_STEP: f32 = CARD[1] + BUILD_GAP + STONE_BUTTON_SIZE[1] + CARD_GAP[1];

const CARD_FILL: [u8; 4] = [16, 13, 11, 235];
const BUILT_BORDER: [u8; 4] = [222, 168, 76, 255];
const REFUSED: [u8; 4] = [226, 120, 96, 255];

/// What the world screen has to act on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildingsEvent {
    Back,
    Build(&'static Building),
}

pub struct BuildingsView {
    open: bool,
    base: usize,
    language: Language,
    title: LabelId,
    gold: LabelId,
    hint: LabelId,
    /// Per building of [`tree`]: its name, its branch and its price or state.
    names: Vec<LabelId>,
    branches: Vec<LabelId>,
    states: Vec<LabelId>,
    /// Where each building stands, as last refreshed.
    standings: Vec<Standing>,
    /// Texts the labels show now: the gold, then the names, branches and states.
    shown: Vec<String>,
    builds: Vec<StoneButton>,
    back: StoneButton,
    scale: f32,
    origin: [f32; 2],
}

impl BuildingsView {
    /// Pointer ids run from `base`, 1 + [`tree`]'s length of them (see
    /// [`Self::hit_test`]).
    pub fn new(renderer: &mut UiRenderer, language: Language, base: usize) -> Self {
        let centered = TextStyle::CENTERED;
        let bold = TextStyle {
            bold: true,
            align: TextAlign::Center,
        };
        let count = tree().len();
        let back = StoneButton::new(renderer, BACK_TEXT, true);
        back.relabel(renderer, language);
        let builds = (0..count)
            .map(|_| {
                let button = StoneButton::new(renderer, BUILD_TEXT, false);
                button.relabel(renderer, language);
                button
            })
            .collect();
        Self {
            open: false,
            base,
            language,
            title: renderer.create_label(language.tr(TITLE), bold),
            gold: renderer.create_label("", centered),
            hint: renderer.create_label(language.tr(HINT), centered),
            names: (0..count)
                .map(|_| renderer.create_label("", bold))
                .collect(),
            branches: (0..count)
                .map(|_| renderer.create_label("", centered))
                .collect(),
            states: (0..count)
                .map(|_| renderer.create_label("", centered))
                .collect(),
            standings: vec![Standing::Built; count],
            shown: vec![String::new(); 1 + 3 * count],
            builds,
            back,
            scale: 1.0,
            origin: [0.0; 2],
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Opens over the capital's screen; refresh it before the next frame.
    pub fn open(&mut self) {
        self.open = true;
        self.back.reset_animation();
        for button in &mut self.builds {
            button.reset_animation();
        }
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    /// Where each building stands for the capital's `buildings` with `gold` in the
    /// treasury: "Build" is open for those that can go up.
    pub fn refresh(&mut self, built: &Buildings, gold: u32) {
        for ((standing, button), building) in
            self.standings.iter_mut().zip(&mut self.builds).zip(tree())
        {
            *standing = built.standing(building, gold);
            button.enabled = *standing == Standing::Ready;
        }
    }

    pub fn layout(&mut self, scale: f32, viewport: [f32; 2], kit: &UiKit) {
        self.scale = scale;
        self.origin = canvas_origin(scale, viewport);
        let [w, h] = STONE_BUTTON_SIZE;
        let rect = self.at(CENTER_X - w / 2.0, BACK_TOP, w, h);
        self.back.place(rect, &kit.button);
        for index in 0..self.builds.len() {
            let card = self.card_spot(index);
            let rect = self.at(
                card[0] + (CARD[0] - w) / 2.0,
                card[1] + CARD[1] + BUILD_GAP,
                w,
                h,
            );
            self.builds[index].place(rect, &kit.button);
        }
    }

    /// "Back" and each building's "Build", from the id base given to [`Self::new`].
    pub fn hit_test(&self, x: f32, y: f32, kit: &UiKit) -> Hit {
        let back = self.back.hit_target(self.base + BACK, &kit.button);
        let builds =
            self.builds.iter().enumerate().map(|(index, button)| {
                button.hit_target(self.base + FIRST_BUILD + index, &kit.button)
            });
        topmost_hit(std::iter::once(back).chain(builds), x, y)
    }

    /// What a click on `id` (from [`Self::hit_test`]) asks for, if anything.
    pub fn click(&self, id: Option<usize>) -> Option<BuildingsEvent> {
        let local = id?.checked_sub(self.base)?;
        if local == BACK {
            return Some(BuildingsEvent::Back);
        }
        let index = local.checked_sub(FIRST_BUILD)?;
        let building = tree().get(index)?;
        self.builds[index]
            .enabled
            .then_some(BuildingsEvent::Build(building))
    }

    pub fn animate(&mut self, hovered: Option<usize>, pressed: Option<usize>, dt: f32) {
        let back = Some(self.base + BACK);
        self.back.animate(hovered == back, pressed == back, dt);
        for (index, button) in self.builds.iter_mut().enumerate() {
            let id = Some(self.base + FIRST_BUILD + index);
            button.animate(hovered == id, pressed == id, dt);
        }
    }

    /// Draws the buildings over the map; `gold` is the treasury's.
    pub fn draw(&mut self, renderer: &mut UiRenderer, frame: &mut UiFrame, kit: &UiKit, gold: u32) {
        let scale = self.scale;
        let language = self.language;

        // Texts: set again only when they change.
        let mut texts = vec![format!("{}: {gold}", language.tr(GOLD))];
        let mut branches = Vec::with_capacity(tree().len());
        let mut states = Vec::with_capacity(tree().len());
        for (building, standing) in tree().iter().zip(&self.standings) {
            texts.push(language.tr(building.name).to_owned());
            branches.push(opens_text(building, language));
            states.push(state_text(building, *standing, language));
        }
        texts.extend(branches);
        texts.extend(states);
        let labels = std::iter::once(self.gold)
            .chain(self.names.iter().copied())
            .chain(self.branches.iter().copied())
            .chain(self.states.iter().copied());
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

        for (index, standing) in self.standings.iter().enumerate() {
            let [x, y] = self.card_spot(index);
            let rect = self.at(x, y, CARD[0], CARD[1]);
            let border = if *standing == Standing::Built {
                BUILT_BORDER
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
                Standing::Built => BUILT_BORDER,
                Standing::Ready => palette::TEXT,
                Standing::TooDear => REFUSED,
                Standing::Needs(_) | Standing::NextTurn => palette::TEXT_DISABLED,
            };
            for (label, line, color) in [
                (self.names[index], NAME_ROW, palette::HEADING),
                (self.branches[index], BRANCH_ROW, palette::TEXT),
                (self.states[index], STATE_ROW, state_color),
            ] {
                widgets::push_label(frame, label, inner(line), text_size(line[2]), color, true);
            }
            if *standing != Standing::Built {
                self.builds[index].draw(frame, &kit.button, scale);
            }
        }
        self.back.draw(frame, &kit.button, scale);
    }

    /// The top left of building `index`'s card (reference px): a row for each step down
    /// the tree, the cards of a row centered.
    fn card_spot(&self, index: usize) -> [f32; 2] {
        let depth = buildings::depth(tree()[index]);
        let in_row = |other: &Building| buildings::depth(other) == depth;
        let count = tree().iter().filter(|other| in_row(other)).count().max(1) as f32;
        let place = tree()[..index].iter().filter(|other| in_row(other)).count() as f32;
        let w = CARD[0];
        let row_width = count * w + (count - 1.0) * CARD_GAP[0];
        [
            CENTER_X - row_width / 2.0 + place * (w + CARD_GAP[0]),
            CARDS_TOP + depth as f32 * ROW_STEP,
        ]
    }

    fn at(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        canvas_scaled(self.scale, self.origin, x, y, w, h)
    }
}

/// Whether the window has room for the card of `building`, one of `tree`.
pub fn has_room(tree: &[&'static Building], building: &Building) -> bool {
    let depth = buildings::depth(building);
    let row = tree
        .iter()
        .filter(|other| buildings::depth(other) == depth)
        .count();
    depth < MOST_ROWS && row <= MOST_IN_ROW
}

/// What a building opens: "Aegis Knight → Gilded Aegis", "Spells of level 2".
fn opens_text(building: &Building, language: Language) -> String {
    match building.opens {
        Opens::Branch(kind) => {
            let next = kind.upgrade.map_or("", |next| language.tr(next.name));
            format!("{} → {next}", language.tr(kind.name))
        }
        Opens::Spells(level) => language.spells_of_level(level),
    }
}

/// A building's price, or why it cannot go up now.
fn state_text(building: &Building, standing: Standing, language: Language) -> String {
    let price = language.building_price(building.price);
    match standing {
        Standing::Built => language.tr(BUILT).to_owned(),
        Standing::Ready => price,
        Standing::Needs(parent) => language.needs_building(language.tr(parent.name)),
        Standing::NextTurn => format!("{price} · {}", language.tr(NEXT_TURN)),
        Standing::TooDear => format!("{price} · {}", language.tr(TOO_DEAR)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::world::samples::{GILDED_HALL, MAGE_TOWER};

    #[test]
    fn every_text_is_translated() {
        for text in [
            TITLE, HINT, BUILD_TEXT, BACK_TEXT, BUILT, NEXT_TURN, TOO_DEAR, GOLD,
        ] {
            assert_ne!(Language::Ukrainian.tr(text), text, "{text}");
        }
    }

    #[test]
    fn a_card_tells_what_the_building_opens() {
        assert_eq!(
            opens_text(&GILDED_HALL, Language::English),
            "Aegis Knight → Gilded Aegis"
        );
        assert_eq!(
            opens_text(&MAGE_TOWER, Language::Ukrainian),
            "Заклинання 2-го рівня"
        );
    }

    #[test]
    fn a_card_tells_the_price_or_why_not() {
        let english = Language::English;
        assert_eq!(
            state_text(&GILDED_HALL, Standing::Ready, english),
            "Costs 400 gold"
        );
        assert_eq!(state_text(&GILDED_HALL, Standing::Built, english), "Built");
        assert_eq!(
            state_text(&GILDED_HALL, Standing::TooDear, english),
            "Costs 400 gold · Not enough gold"
        );
        assert_eq!(
            state_text(&GILDED_HALL, Standing::Needs(&GILDED_HALL), english),
            "Needs the Gilded Hall first"
        );
        assert_eq!(
            state_text(&GILDED_HALL, Standing::NextTurn, Language::Ukrainian),
            "Коштує 400 золота · Одна будівля за хід"
        );
    }
}
