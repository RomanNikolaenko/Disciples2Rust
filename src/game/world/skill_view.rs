//! The skill choice: over the dimmed map, a hero that gained a level is offered up to
//! three skills it has not learned (see [`super::skills`]), each on a card with its name
//! and what it does; a click on a card learns it. There is no way out but to choose: a
//! level's skill is not put off. The skills it knows already are listed below.
//!
//! UI coordinates are 1920x1080 reference pixels on the centered canvas (see
//! [`widgets::canvas_origin`]).

use super::battle_view::draw_frame;
use super::figure::Figure;
use super::skills::{OFFERED, Skill};
use crate::engine::render::ui_renderer::{LabelId, TextAlign, TextStyle, UiFrame, UiRenderer};
use crate::engine::ui::geometry::Rect;
use crate::engine::ui::hit::{Hit, HitShape, HitTarget, topmost_hit};
use crate::game::locale::Language;
use crate::game::menus::widgets::{self, UiKit, canvas_origin, canvas_scaled, palette, push_flat};

const TITLE: &str = "NEW SKILL";
const HINT: &str = "Choose a skill to learn";
/// Before the list of the skills the hero knows.
pub const SKILLS: &str = "Skills";

// Reference layout, centered on x = 960.
const CENTER_X: f32 = 960.0;
/// Top, height and text size of the title, the hero's line, the hint and the list of
/// skills known.
const TITLE_ROW: [f32; 3] = [250.0, 64.0, 46.0];
const HERO_ROW: [f32; 3] = [322.0, 36.0, 26.0];
const HINT_ROW: [f32; 3] = [372.0, 30.0, 20.0];
const KNOWN_ROW: [f32; 3] = [636.0, 30.0, 18.0];
/// A card, the gap between cards and their top.
const CARD: [f32; 2] = [420.0, 160.0];
const CARD_GAP: f32 = 30.0;
const CARDS_TOP: f32 = 436.0;
/// Within a card: the name's top, height and text size, then the description's.
const NAME_ROW: [f32; 3] = [36.0, 36.0, 26.0];
const DESCRIPTION_ROW: [f32; 3] = [92.0, 28.0, 18.0];

const CARD_FILL: [u8; 4] = [16, 13, 11, 235];
const CARD_HOVER_FILL: [u8; 4] = [34, 26, 18, 240];
const CARD_HOVER_BORDER: [u8; 4] = [190, 140, 86, 255];

pub struct SkillView {
    /// The figure choosing (an index into the world screen's figures), and its offer.
    open: Option<usize>,
    offer: Vec<Skill>,
    base: usize,
    language: Language,
    title: LabelId,
    hero: LabelId,
    hint: LabelId,
    known: LabelId,
    names: [LabelId; OFFERED],
    descriptions: [LabelId; OFFERED],
    /// Texts the labels show now: hero, known, names, descriptions.
    shown: Vec<String>,
    scale: f32,
    origin: [f32; 2],
    viewport: [f32; 2],
}

impl SkillView {
    /// Pointer ids run from `base`, a card each (see [`Self::hit_test`]).
    pub fn new(renderer: &mut UiRenderer, language: Language, base: usize) -> Self {
        let centered = TextStyle::CENTERED;
        let bold = TextStyle {
            bold: true,
            align: TextAlign::Center,
        };
        Self {
            open: None,
            offer: Vec::new(),
            base,
            language,
            title: renderer.create_label(language.tr(TITLE), bold),
            hero: renderer.create_label("", centered),
            hint: renderer.create_label(language.tr(HINT), centered),
            known: renderer.create_label("", centered),
            names: [(); OFFERED].map(|_| renderer.create_label("", bold)),
            descriptions: [(); OFFERED].map(|_| renderer.create_label("", centered)),
            shown: vec![String::new(); 2 + 2 * OFFERED],
            scale: 1.0,
            origin: [0.0; 2],
            viewport: [0.0; 2],
        }
    }

    /// The figure choosing a skill, if one is.
    pub fn figure(&self) -> Option<usize> {
        self.open
    }

    /// Offers `offer` (at most [`OFFERED`] skills) to `figure`.
    pub fn open(&mut self, figure: usize, mut offer: Vec<Skill>) {
        offer.truncate(OFFERED);
        self.open = Some(figure);
        self.offer = offer;
    }

    pub fn close(&mut self) {
        self.open = None;
        self.offer.clear();
    }

    pub fn layout(&mut self, scale: f32, viewport: [f32; 2]) {
        self.scale = scale;
        self.viewport = viewport;
        self.origin = canvas_origin(scale, viewport);
    }

    /// The cards, from the id base given to [`Self::new`].
    pub fn hit_test(&self, x: f32, y: f32) -> Hit {
        let cards = (0..self.offer.len()).map(|index| HitTarget {
            id: self.base + index,
            shape: HitShape::Rectangle(self.card_rect(index)),
            interactive: true,
        });
        topmost_hit(cards, x, y)
    }

    /// The skill a click on `id` (from [`Self::hit_test`]) chooses, if any.
    pub fn click(&self, id: Option<usize>) -> Option<Skill> {
        let local = id?.checked_sub(self.base)?;
        self.offer.get(local).copied()
    }

    /// Draws the offer to `figure` over the map; `hovered` is the pointer's id.
    pub fn draw(
        &mut self,
        renderer: &mut UiRenderer,
        frame: &mut UiFrame,
        kit: &UiKit,
        figure: &Figure,
        hovered: Option<usize>,
    ) {
        let scale = self.scale;
        let language = self.language;
        push_flat(
            &mut frame.group_sprites,
            kit,
            Rect::new(0.0, 0.0, self.viewport[0], self.viewport[1]),
            palette::OVERLAY,
        );

        // Texts: set again only when they change.
        let hero = language.reached_level(language.tr(figure.kind().name), figure.rank.level);
        let known = known_skills(&figure.skills, language);
        let mut texts = vec![hero, known];
        let mut names = vec![String::new(); OFFERED];
        let mut descriptions = vec![String::new(); OFFERED];
        for (index, skill) in self.offer.iter().enumerate() {
            names[index] = language.tr(skill.name()).to_owned();
            descriptions[index] = language.tr(skill.description()).to_owned();
        }
        texts.extend(names);
        texts.extend(descriptions);
        let labels = [self.hero, self.known]
            .into_iter()
            .chain(self.names)
            .chain(self.descriptions);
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
            (self.hero, HERO_ROW, palette::HEADING),
            (self.hint, HINT_ROW, palette::TEXT_DISABLED),
        ] {
            widgets::push_label(frame, label, row(line), text_size(line[2]), color, true);
        }
        if !figure.skills.is_empty() {
            widgets::push_label(
                frame,
                self.known,
                row(KNOWN_ROW),
                text_size(KNOWN_ROW[2]),
                palette::TEXT_DISABLED,
                true,
            );
        }

        let hovered = hovered.and_then(|id| id.checked_sub(self.base));
        for index in 0..self.offer.len() {
            let rect = self.card_rect(index);
            let (border, fill) = if hovered == Some(index) {
                (CARD_HOVER_BORDER, CARD_HOVER_FILL)
            } else {
                (palette::ROW_LINE, CARD_FILL)
            };
            draw_frame(frame, kit, rect, scale, border, fill);
            let inner = |[top, h, _]: [f32; 3]| {
                Rect::new(
                    rect.x + 12.0 * scale,
                    rect.y + top * scale,
                    rect.w - 24.0 * scale,
                    h * scale,
                )
            };
            widgets::push_label(
                frame,
                self.names[index],
                inner(NAME_ROW),
                text_size(NAME_ROW[2]),
                palette::HEADING,
                true,
            );
            widgets::push_label(
                frame,
                self.descriptions[index],
                inner(DESCRIPTION_ROW),
                text_size(DESCRIPTION_ROW[2]),
                palette::TEXT,
                true,
            );
        }
    }

    /// Card `index` of the offer, the cards centered in a row.
    fn card_rect(&self, index: usize) -> Rect {
        let [w, h] = CARD;
        let count = self.offer.len().max(1) as f32;
        let row = count * w + (count - 1.0) * CARD_GAP;
        let x = CENTER_X - row / 2.0 + index as f32 * (w + CARD_GAP);
        self.at(x, CARDS_TOP, w, h)
    }

    fn at(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        canvas_scaled(self.scale, self.origin, x, y, w, h)
    }
}

/// "Skills: Might · Pathfinder" for the skills a hero knows (empty if none).
pub fn known_skills(skills: &[Skill], language: Language) -> String {
    if skills.is_empty() {
        return String::new();
    }
    let names: Vec<&str> = skills
        .iter()
        .map(|skill| language.tr(skill.name()))
        .collect();
    format!("{}: {}", language.tr(SKILLS), names.join(" · "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_text_is_translated() {
        let mut texts = vec![TITLE, HINT, SKILLS];
        for skill in Skill::ALL {
            texts.push(skill.name());
            texts.push(skill.description());
        }
        for text in texts {
            assert_ne!(Language::Ukrainian.tr(text), text, "{text}");
        }
    }

    #[test]
    fn the_known_skills_read_as_one_line() {
        assert_eq!(known_skills(&[], Language::English), "");
        assert_eq!(
            known_skills(&[Skill::Might, Skill::ShieldWall], Language::English),
            "Skills: Might · Shield Wall"
        );
    }
}
