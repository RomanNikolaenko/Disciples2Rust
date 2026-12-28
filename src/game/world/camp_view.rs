//! A mercenary camp over the dimmed map (see [`super::camps`]), opened when a hero of
//! the player's stands on the camp's tile. Under the title: the treasury's gold, a hint
//! (or what the last hiring did), and the hero's leadership with the day new mercenaries
//! come. A row for each mercenary still in the camp: its portrait, its name and level,
//! its health, damage and reach, and its price, or the price in red and why it cannot
//! come. A click on a mercenary who can come hires it into the hero's squad. "Back" or
//! Esc returns to the map.
//!
//! UI coordinates are 1920x1080 reference pixels on the centered canvas (see
//! [`widgets::canvas_origin`]).

use super::battle_view::draw_frame;
use super::camps::{Camp, MOST_MERCENARIES, Mercenary};
use super::figure::FigureKind;
use super::hire::Standing;
use crate::engine::render::ui_renderer::{
    LabelId, SpriteMaterial, TextAlign, TextStyle, TextureSetId, UiFrame, UiRenderer,
};
use crate::engine::ui::geometry::Rect;
use crate::engine::ui::hit::{Hit, HitShape, HitTarget, topmost_hit};
use crate::game::locale::Language;
use crate::game::menus::widgets::{
    self, FULL_UV, STONE_BUTTON_SIZE, StoneButton, UiKit, canvas_origin, canvas_scaled, palette,
    push_flat, push_image,
};

/// Pointer ids from the base: "Back", then the mercenaries' rows.
const BACK: usize = 0;
const FIRST_MERCENARY: usize = 1;
/// How many pointer ids the camp takes from its base.
pub const IDS: usize = FIRST_MERCENARY + MOST_MERCENARIES;

const TITLE: &str = "MERCENARY CAMP";
const HINT: &str = "Click a mercenary to hire it into the hero's squad";
const EMPTY: &str = "Every mercenary is hired this week";
const BACK_TEXT: &str = "Back";
const TOO_DEAR: &str = "Not enough gold";

// Reference layout, centered on x = 960.
const CENTER_X: f32 = 960.0;
/// Top, height and text size of the title, the treasury's gold, the hint (or what the
/// last hiring did) and the squad's leadership with the next week.
const TITLE_ROW: [f32; 3] = [92.0, 64.0, 46.0];
const GOLD_ROW: [f32; 3] = [160.0, 36.0, 26.0];
const HINT_ROW: [f32; 3] = [204.0, 30.0, 19.0];
const SQUAD_ROW: [f32; 3] = [236.0, 30.0, 19.0];
/// The rows' width and first top; a row and the gap between rows. In a row, right of
/// the portrait: the name and level, the health, damage and reach, and the price or
/// why it cannot come.
const ROW_WIDTH: f32 = 1100.0;
const ROWS_TOP: f32 = 284.0;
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
const REFUSED_BORDER: [u8; 4] = [60, 45, 27, 255];
const REFUSED: [u8; 4] = [226, 120, 96, 255];
const NO_PORTRAIT: [u8; 4] = [40, 33, 26, 255];

/// What the world screen has to act on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CampEvent {
    Back,
    /// Hire the camp's mercenary at this index into the hero's squad.
    Hire(usize),
}

/// The hero's squad as the camp's header shows it, and the day the next week begins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Header {
    pub gold: u32,
    pub used: u32,
    pub leadership: u32,
    pub next_week: u32,
}

pub struct CampView {
    open: bool,
    base: usize,
    language: Language,
    title: LabelId,
    gold: LabelId,
    hint: LabelId,
    squad: LabelId,
    /// Per row: the mercenary's name and level, its stats, and its price or state.
    names: [LabelId; MOST_MERCENARIES],
    infos: [LabelId; MOST_MERCENARIES],
    states: [LabelId; MOST_MERCENARIES],
    /// Texts the labels show now, in [`Self::labels`] order.
    shown: Vec<String>,
    back: StoneButton,
    /// As last refreshed: the camp's mercenaries, where each stands, and the header.
    mercenaries: Vec<Mercenary>,
    standings: Vec<Standing>,
    header: Header,
    /// What the last hiring did, until the next click.
    note: Option<String>,
    scale: f32,
    origin: [f32; 2],
    viewport: [f32; 2],
}

impl CampView {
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
            squad: renderer.create_label("", centered),
            names: [(); MOST_MERCENARIES].map(|_| renderer.create_label("", bold)),
            infos: [(); MOST_MERCENARIES].map(|_| renderer.create_label("", centered)),
            states: [(); MOST_MERCENARIES].map(|_| renderer.create_label("", centered)),
            shown: Vec::new(),
            back,
            mercenaries: Vec::new(),
            standings: Vec::new(),
            header: Header::default(),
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

    /// Shows what the last hiring did under the title.
    pub fn tell(&mut self, text: String) {
        self.note = Some(text);
    }

    /// The mercenaries `camp` has left, where each stands for the hero's squad
    /// (`standing`, see [`Camp::standing`]), and the `header`.
    pub fn refresh(
        &mut self,
        camp: &Camp,
        standing: impl Fn(usize) -> Option<Standing>,
        header: Header,
    ) {
        self.mercenaries.clear();
        self.mercenaries.extend_from_slice(camp.left());
        self.standings.clear();
        self.standings.extend(
            (0..self.mercenaries.len()).map(|index| standing(index).unwrap_or(Standing::TooDear)),
        );
        self.header = header;
    }

    pub fn layout(&mut self, scale: f32, viewport: [f32; 2], kit: &UiKit) {
        self.scale = scale;
        self.viewport = viewport;
        self.origin = canvas_origin(scale, viewport);
        let [w, h] = STONE_BUTTON_SIZE;
        let rect = self.at(CENTER_X - w / 2.0, BACK_TOP, w, h);
        self.back.place(rect, &kit.button);
    }

    /// "Back" and the mercenaries' rows (only those who can come take clicks), from the
    /// id base given to [`Self::new`].
    pub fn hit_test(&self, x: f32, y: f32, kit: &UiKit) -> Hit {
        let back = self.back.hit_target(self.base + BACK, &kit.button);
        let rows = self
            .standings
            .iter()
            .enumerate()
            .map(|(row, standing)| HitTarget {
                id: self.base + FIRST_MERCENARY + row,
                shape: HitShape::Rectangle(self.row_rect(row)),
                interactive: *standing == Standing::Ready,
            });
        topmost_hit(std::iter::once(back).chain(rows), x, y)
    }

    /// What a click on `id` (from [`Self::hit_test`]) asks for, if anything.
    pub fn click(&mut self, id: Option<usize>) -> Option<CampEvent> {
        let local = id?.checked_sub(self.base)?;
        self.note = None;
        if local == BACK {
            return Some(CampEvent::Back);
        }
        let row = local.checked_sub(FIRST_MERCENARY).filter(|_| local < IDS)?;
        (self.standings.get(row) == Some(&Standing::Ready)).then_some(CampEvent::Hire(row))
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
        portraits: &[(&'static FigureKind, TextureSetId)],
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
        let header = self.header;
        let hint = match &self.note {
            Some(note) => note.clone(),
            None if self.mercenaries.is_empty() => language.tr(EMPTY).to_owned(),
            None => language.tr(HINT).to_owned(),
        };
        let mut texts = vec![
            language.gold(header.gold, 0),
            hint,
            language.camp_squad(header.used, header.leadership, header.next_week),
        ];
        let row = |index: usize| self.mercenaries.get(index).zip(self.standings.get(index));
        texts.extend((0..MOST_MERCENARIES).map(|index| {
            row(index).map_or_else(String::new, |(mercenary, _)| {
                language.mercenary(language.tr(mercenary.kind.name), mercenary.level)
            })
        }));
        texts.extend((0..MOST_MERCENARIES).map(|index| {
            row(index).map_or_else(String::new, |(mercenary, _)| info(mercenary, language))
        }));
        texts.extend((0..MOST_MERCENARIES).map(|index| {
            row(index).map_or_else(String::new, |(mercenary, standing)| {
                standing_text(mercenary, *standing, language)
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
            (self.squad, SQUAD_ROW, palette::TEXT),
        ] {
            widgets::push_label(frame, label, line(spot), text_size(spot[2]), color, true);
        }

        for (index, (mercenary, standing)) in
            self.mercenaries.iter().zip(&self.standings).enumerate()
        {
            let rect = self.row_rect(index);
            let ready = *standing == Standing::Ready;
            let hovered = hovered == Some(self.base + FIRST_MERCENARY + index);
            let border = match (ready, hovered) {
                (false, _) => REFUSED_BORDER,
                (true, true) => HOVER_BORDER,
                (true, false) => palette::ROW_LINE,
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
                .find(|(known, _)| std::ptr::eq(*known, mercenary.kind))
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
        [self.gold, self.hint, self.squad]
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

/// A mercenary's health, damage and reach at its level: "Health 110 · Damage 19–30 ·
/// Melee".
fn info(mercenary: &Mercenary, language: Language) -> String {
    let (health, damage) = mercenary.stats();
    format!(
        "{} · {}",
        language.fighter_stats(health, damage),
        language.reach(mercenary.kind.reach)
    )
}

/// What the camp asks for a mercenary, and why it cannot come if it cannot.
fn standing_text(mercenary: &Mercenary, standing: Standing, language: Language) -> String {
    let price = language.gold_amount(mercenary.price());
    match standing {
        Standing::Ready => price,
        Standing::TooDear => format!("{price} · {}", language.tr(TOO_DEAR)),
        Standing::NoRoom(why) => format!("{price} · {}", language.tr(why)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::world::camps::NO_PLACE;
    use crate::game::world::figure::{CRIMSON_HARBINGER, UNDERDARK_BLADE_DANCER};
    use crate::game::world::hire::NO_LEADERSHIP;

    #[test]
    fn every_text_is_translated() {
        for text in [TITLE, HINT, EMPTY, BACK_TEXT, TOO_DEAR, NO_PLACE] {
            assert!(crate::game::locale::is_translated(text), "{text}");
        }
        let dancer = Mercenary::new(&UNDERDARK_BLADE_DANCER, 2);
        let english = Language::English;
        assert_eq!(info(&dancer, english), "Health 110 · Damage 19–30 · Melee");
        assert_eq!(standing_text(&dancer, Standing::Ready, english), "185 gold");
        let ukrainian = Language::Ukrainian;
        let caster = Mercenary::new(&CRIMSON_HARBINGER, 1);
        assert_eq!(
            info(&caster, ukrainian),
            "Здоров'я 80 · Шкода 10–16 · Магія по всьому загону"
        );
        assert_eq!(
            standing_text(&caster, Standing::NoRoom(NO_LEADERSHIP), ukrainian),
            format!(
                "120 золота · {}",
                crate::game::locale::Language::Ukrainian.tr(NO_LEADERSHIP)
            )
        );
        assert_eq!(
            standing_text(&caster, Standing::TooDear, ukrainian),
            "120 золота · Бракує золота"
        );
    }

    #[test]
    fn the_rows_fit_between_the_header_and_back() {
        const {
            let rows = ROWS_TOP + MOST_MERCENARIES as f32 * (ROW_HEIGHT + ROW_GAP);
            assert!(ROWS_TOP > SQUAD_ROW[0] + SQUAD_ROW[1]);
            assert!(SQUAD_ROW[0] >= HINT_ROW[0] + HINT_ROW[1]);
            assert!(rows < BACK_TOP);
            assert!(STATE_LINE[0] + STATE_LINE[1] <= ROW_HEIGHT);
            assert!(PORTRAIT[1] <= ROW_HEIGHT);
        }
    }
}
