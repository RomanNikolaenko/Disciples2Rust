//! The hero's window, which the squad screen shows of a hero that stands in no garrison,
//! or that is double-clicked beside one (see [`super::squad_view`], whose cards, moves and
//! button it has). On the left the hero looks out of a square frame over its squad, beside
//! its name, which a click lets the player change; beside
//! them a parchment tells of it: its level, moves, leadership and sight, and always under
//! them the abilities it has learned (the owner's word of 2026-12-29). On the right the
//! hero itself stands in its chamber (see [`super::arena`]) between the places for what it
//! wears, over its bag (see [`super::bag`]); dragging it aside turns it round, to be seen
//! from every side (the owner's word of 2026-12-30).
//!
//! The window is one picture, `assets/ui/gothic/hero.webp` (drawn by `tools/ui`), clear
//! where the chamber shows; positions are reference pixels of it.

use std::f32::consts::TAU;

use glam::{Vec2, Vec3};

use super::arena;
use super::figure::{Figure, facing_towards};
use super::fog::SIGHT_RADIUS;
use crate::engine::render::scene_renderer::SceneFrame;
use crate::engine::render::ui_renderer::{
    LabelId, SpriteMaterial, TextAlign, TextStyle, TextureSetId, UiFrame, UiRenderer,
};
use crate::engine::scene::stage_camera::StageCamera;
use crate::engine::ui::geometry::Rect;
use crate::engine::ui::text_field::TextField;
use crate::game::locale::Language;
use crate::game::menus::gothic::{self, Livery, Portrait, fitted};
use crate::game::menus::widgets::{self, FULL_UV, UiKit, canvas_scaled, push_flat, push_image};
use crate::game::settings::quality::EffectsDetail;

/// Where its corner stands on the reference canvas: in the middle.
pub const CORNER: [f32; 2] = [260.0, 20.0];

/// The squad's grid: its corner, a card, the gaps between the lines and between the
/// lanes; the lines' names over it (top, height, text size).
pub const GRID: [f32; 2] = [38.0, 322.0];
pub const CARD: [f32; 2] = [114.0, 164.0];
pub const CARD_GAP: [f32; 2] = [20.0, 8.0];
pub const LINE_ROW: [f32; 3] = [294.0, 24.0, 17.0];

/// The lower right corner beside the bag, between the frame's beams, and the button in its
/// middle: its size, its left and top, and its text's share of a stone button's own.
const NOOK: Rect = Rect::new(1100.0, 858.0, 274.0, 156.0);
pub const BUTTON: [f32; 2] = [232.0, 50.0];
pub const BUTTON_LEFT: f32 = NOOK.x + (NOOK.w - BUTTON[0]) / 2.0;
pub const BUTTON_TOP: f32 = NOOK.y + (NOOK.h - BUTTON[1]) / 2.0;
pub const BUTTON_TEXT: f32 = 0.74;

/// The portrait's frame: its middle and side. Its iron stands over the squad's cards.
const FRAME: [f32; 3] = [132.0, 158.0, 232.0];
/// The plate for the name beside it; the name on that, between two like margins, with its
/// text size; and the quill at the plate's end.
const NAME_PLATE: Rect = Rect::new(236.0, 74.0, 352.0, 58.0);
const NAME_MARGIN: f32 = 44.0;
const NAME_SIZE: f32 = 33.0;
const QUILL: Rect = Rect::new(546.0, 86.0, 34.0, 34.0);
/// The name while it is pointed at, what lies under it while it is selected, and how much
/// of the quill shows until the plate is pointed at.
const NAME_LIT: [u8; 4] = [255, 238, 200, 255];
const NAME_SELECTED: [u8; 4] = [222, 168, 76, 70];
const QUILL_ALPHA: u8 = 150;

/// The parchment: the left and the width of its lines; the lines over the header (the
/// first one's top, the step and the text size); the header (top, height, text size).
const SHEET: [f32; 2] = [336.0, 250.0];
const NUMBERS: [f32; 3] = [176.0, 36.0, 21.0];
const HEADER: [f32; 3] = [330.0, 50.0, 21.0];
/// The skills: the first one's top and the step to the next, the picture's side, and its
/// name's and its line's heights and text sizes.
const SKILLS_TOP: [f32; 2] = [392.0, 43.0];
const SKILL_ICON: f32 = 38.0;
const SKILL_NAME: [f32; 2] = [23.0, 19.0];
const SKILL_TEXT: [f32; 2] = [17.0, 15.0];
/// What may be done with the squad, at the parchment's foot; over the studs in its corners
/// while the skills leave room there.
const HINT_ROW: [f32; 3] = [736.0, 24.0, 19.0];
const HINT_RAISED: f32 = 30.0;
/// The most skills the parchment lists.
const MOST_SKILLS: usize = 8;

/// How much of the map behind the window goes dark (the owner's word of 2026-12-29).
pub const BACKDROP: f32 = 0.6;
/// How many embers fly in the chamber.
const EMBERS: u32 = 9;
/// How wide the hero's shadow is, a share of its height.
const SHADOW_SHARE: f32 = 0.34;
/// How far the hero is dragged aside to go once round (reference px): the stage's width.
const ONCE_ROUND: f32 = gothic::HERO_STAGE.w;

/// The lines over the header.
const LINES: [&str; 4] = ["Level", "Moves", "Leadership", "Sight"];
/// Where the skills begin among the texts shown (see [`HeroWindow`]'s `shown`).
const SKILLS_FROM: usize = 3 + 2 * LINES.len();
const NO_SKILLS: &str = "None yet";
/// Over the hero's skills.
const ABILITIES: &str = "LEADER ABILITIES";

/// The skills by their keys, in the order of their pictures.
const PICTURED: [&str; 8] = [
    "toughness",
    "might",
    "swiftness",
    "shield_wall",
    "pathfinder",
    "respite",
    "mentor",
    "plunder",
];

/// The hero's name on its plate.
#[derive(Debug, Clone, Copy)]
pub struct Plate<'a> {
    /// The line it is being changed in, if it is, and whether the caret shows just now.
    pub typed: Option<(&'a TextField, bool)>,
    /// Whether the player may change it, and whether the pointer is on it.
    pub open: bool,
    pub pointed: bool,
}

/// How the hero stands on its stage: turned about as far as it was dragged.
#[derive(Debug, Clone, Copy, Default)]
pub struct Stance {
    /// Radians to the viewer's right from how it stands at first.
    turned: f32,
    /// Where the pointer that turns it was last (physical px), while it does.
    held: Option<f32>,
}

impl Stance {
    /// The pointer went down on the hero at `x` px.
    pub fn hold(&mut self, x: f32) {
        self.held = Some(x);
    }

    /// The pointer moved to `x` px, `scale` px to a reference one: a held hero turns with
    /// it, its near side going where the pointer goes.
    pub fn moved(&mut self, x: f32, scale: f32) {
        if let Some(last) = &mut self.held {
            let turn = (x - *last) / scale.max(1e-3) * TAU / ONCE_ROUND;
            if turn.is_finite() {
                self.turned = (self.turned + turn).rem_euclid(TAU);
                *last = x;
            }
        }
    }

    /// The pointer came up: the hero stays as it stands.
    pub fn let_go(&mut self) {
        self.held = None;
    }

    pub fn is_held(&self) -> bool {
        self.held.is_some()
    }
}

pub struct HeroWindow {
    language: Language,
    name: LabelId,
    /// Each line's name and its number.
    lines: [[LabelId; 2]; LINES.len()],
    header: LabelId,
    /// Each skill's name and what it does.
    skills: [[LabelId; 2]; MOST_SKILLS],
    hint: LabelId,
    /// Texts the labels show now, in [`Self::labels`]'s order.
    shown: Vec<String>,
}

impl HeroWindow {
    pub fn new(renderer: &mut UiRenderer, language: Language) -> Self {
        let mut label = |bold, align| gothic::label(renderer, "", TextStyle { bold, align });
        let (left, center, right) = (TextAlign::Left, TextAlign::Center, TextAlign::Right);
        Self {
            language,
            name: label(true, center),
            lines: LINES.map(|_| [label(false, left), label(true, right)]),
            header: label(true, center),
            skills: [(); MOST_SKILLS].map(|_| [label(true, left), label(false, left)]),
            hint: label(false, center),
            shown: vec![String::new(); SKILLS_FROM + 2 * MOST_SKILLS],
        }
    }

    fn labels(&self) -> impl Iterator<Item = LabelId> {
        [self.name, self.header, self.hint]
            .into_iter()
            .chain(self.lines.into_iter().flatten())
            .chain(self.skills.into_iter().flatten())
    }

    /// What is under the window: the chamber, and in it `figure` as its `stance` tells, drawn
    /// into `scene` in front of all the map (see [`SceneFrame::begin_front`]), which `front`
    /// shows through `material`. `time` moves the embers.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_chamber(
        frame: &mut UiFrame,
        scene: &mut SceneFrame,
        kit: &UiKit,
        figure: &mut Figure,
        stance: Stance,
        front: TextureSetId,
        material: SpriteMaterial,
        time: f32,
        scale: f32,
        origin: [f32; 2],
        viewport: [f32; 2],
        effects: &EffectsDetail,
    ) {
        let art = &kit.gothic;
        let size = Vec2::from(viewport);
        let window = Rect::new(0.0, 0.0, size.x, size.y);
        let sprites = &mut frame.group_sprites;
        let Rect { x, y, w, h } = gothic::CHAMBER;
        let chamber = canvas_scaled(scale, origin, CORNER[0] + x, CORNER[1] + y, w, h);
        push_image(sprites, art.chamber, chamber, FULL_UV, material);
        let camera = StageCamera::showing(arena::CHAMBER, chamber, size);
        arena::push_shadow(sprites, art, &camera, Vec3::ZERO, SHADOW_SHARE, 1.0);
        scene.begin_front(arena::chamber_light());
        // As high as the chamber was drawn for, whatever its height on the map, and
        // turned a little aside from the viewer until it is turned by hand.
        let tall = 1.0 / figure.kind().height_tiles.max(1e-3);
        let facing = facing_towards(Vec2::ZERO, Vec2::new(-0.25, 1.0)).unwrap_or(0.0);
        let facing = facing + stance.turned;
        figure.draw_on_stage(&camera, Vec3::ZERO, facing, tall, scene);
        push_image(sprites, front, window, FULL_UV, material);
        arena::push_embers(sprites, art, chamber, scale, EMBERS, time, effects);
    }

    /// Draws the window for `figure` at `scale` with the reference canvas's corner at
    /// `origin`. `name` tells of the name's plate; `hint` stands at the parchment's foot, in red if it says why something was `refused`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        renderer: &mut UiRenderer,
        frame: &mut UiFrame,
        kit: &UiKit,
        figure: &Figure,
        portrait: Option<Portrait>,
        name: Plate,
        (hint, refused): (&str, bool),
        scale: f32,
        origin: [f32; 2],
    ) {
        let language = self.language;
        let known = &figure.skills;
        let mut texts = vec![
            // (As it is typed while it is; in capitals like the window's other titles else.)
            name.typed.map_or_else(
                || figure.called(language).to_uppercase(),
                |(field, _)| field.text().to_owned(),
            ),
            language.tr(ABILITIES).to_owned(),
            hint.to_owned(),
        ];
        for (caption, number) in LINES.into_iter().zip(numbers(figure)) {
            texts.extend([language.tr(caption).to_owned(), number]);
        }
        for index in 0..MOST_SKILLS {
            texts.extend(match known.get(index) {
                Some(skill) => {
                    [skill.name, skill.description].map(|text| language.tr(text).to_owned())
                }
                None if index == 0 => [String::new(), language.tr(NO_SKILLS).to_owned()],
                None => [String::new(), String::new()],
            });
        }
        let labels: Vec<LabelId> = self.labels().collect();
        for ((label, text), shown) in labels.into_iter().zip(&texts).zip(&mut self.shown) {
            if text != shown {
                renderer.set_label_text(label, text);
                shown.clone_from(text);
            }
        }

        let art = &kit.gothic;
        let at = |x: f32, y: f32, w: f32, h: f32| {
            canvas_scaled(scale, origin, CORNER[0] + x, CORNER[1] + y, w, h)
        };
        let size = |reference: f32| (reference * scale).round();
        let [width, height] = gothic::HERO;
        gothic::push_piece(frame, art.hero, at(0.0, 0.0, width, height));
        let [x, y, side] = FRAME;
        let rect = at(x - side / 2.0, y - side / 2.0, side, side);
        gothic::push_framed(frame, art, rect, portrait, Livery::Ours, figure.health == 0);
        self.draw_name(renderer, frame, kit, &texts[0], name, scale, origin);

        // The parchment.
        let [left, wide] = SHEET;
        let [top, high, text] = HEADER;
        let rect = at(left, top, wide, high);
        let header_size = fitted(size(text), &texts[1], rect.w);
        widgets::push_label(frame, self.header, rect, header_size, gothic::GOLD, true);
        let [first, step, text] = NUMBERS;
        for (row, [caption, number]) in self.lines.into_iter().enumerate() {
            let rect = at(left, first + row as f32 * step, wide, step);
            widgets::push_label(frame, caption, rect, size(text), gothic::INK_FAINT, false);
            widgets::push_label(frame, number, rect, size(text), gothic::INK, false);
        }
        let [first, step] = SKILLS_TOP;
        for (row, [name, line]) in self.skills.into_iter().enumerate() {
            let top = first + row as f32 * step;
            let skill = known.get(row);
            if let Some(icon) = skill.and_then(|skill| picture_of(skill.key)) {
                let rect = at(left, top, SKILL_ICON, SKILL_ICON);
                // Its shadow on the parchment.
                let by = (2.0 * scale).round();
                let under = Rect::new(rect.x + by, rect.y + by, rect.w, rect.h);
                push_flat(&mut frame.group_sprites, kit, under, [30, 20, 12, 90]);
                gothic::push_skill(frame, art, rect, icon);
            }
            let beside = SKILL_ICON + 9.0;
            let [high, text] = SKILL_NAME;
            let rect = at(left + beside, top - 1.0, wide - beside, high);
            widgets::push_label(frame, name, rect, size(text), gothic::INK, false);
            // (With no skill yet, that stands on the first one's place.)
            let ([high, text], beside, top) = if skill.is_some() {
                (SKILL_TEXT, beside, top + high - 2.0)
            } else {
                (SKILL_NAME, 0.0, top)
            };
            let rect = at(left + beside, top, wide - beside, high);
            let shown = &self.shown[SKILLS_FROM + 2 * row + 1];
            let text = fitted(size(text), shown, rect.w * 1.2);
            widgets::push_label(frame, line, rect, text, gothic::INK_FAINT, false);
        }
        let [mut top, high, text] = HINT_ROW;
        if figure.skills.len() < MOST_SKILLS {
            top -= HINT_RAISED;
        }
        let rect = at(left, top, wide, high);
        let color = if refused {
            gothic::INK_RED
        } else {
            gothic::INK_FAINT
        };
        let hint_size = fitted(size(text), hint, rect.w * 1.2);
        widgets::push_label(frame, self.hint, rect, hint_size, color, false);
    }

    /// The `shown` name on its plate, with the caret and what is selected while it is typed.
    #[allow(clippy::too_many_arguments)]
    fn draw_name(
        &self,
        renderer: &mut UiRenderer,
        frame: &mut UiFrame,
        kit: &UiKit,
        shown: &str,
        plate: Plate,
        scale: f32,
        origin: [f32; 2],
    ) {
        let at = |x: f32, y: f32, w: f32, h: f32| {
            canvas_scaled(scale, origin, CORNER[0] + x, CORNER[1] + y, w, h)
        };
        let Rect { x, y, w, h } = NAME_PLATE;
        let room = at(x + NAME_MARGIN, y, w - 2.0 * NAME_MARGIN, h);
        let mut size = (NAME_SIZE * scale).round();
        let mut wide = gothic::text_width(renderer, shown, size);
        if wide > room.w {
            size = (size * room.w / wide).floor();
            wide = gothic::text_width(renderer, shown, size);
        }
        if let Some((field, caret)) = plate.typed {
            let left = room.x + (room.w - wide) / 2.0;
            let high = 1.2 * size;
            let top = (room.y + (room.h - high) / 2.0).round();
            let sprites = &mut frame.group_sprites;
            if field.is_selected() {
                let reach = (4.0 * scale).round();
                let all = Rect::new(left - reach, top, wide + 2.0 * reach, high);
                push_flat(sprites, kit, all, NAME_SELECTED);
            } else if caret {
                // (Measured before a stroke, for a space at the end has no width.)
                let mut upto = |text: &str| gothic::text_width(renderer, text, size);
                let before = upto(&format!("{}|", field.before_caret())) - upto("|");
                let thick = (2.0 * scale).round().max(1.0);
                let line = Rect::new((left + before).round(), top, thick, high);
                push_flat(sprites, kit, line, NAME_LIT);
            }
        }
        let color = if plate.pointed || plate.typed.is_some() {
            NAME_LIT
        } else {
            gothic::GOLD
        };
        // (Its label is a little wider, or a name that just fits would be broken in two.)
        let spare = (8.0 * scale).round();
        let rect = Rect::new(room.x - spare, room.y, room.w + 2.0 * spare, room.h);
        widgets::push_label(frame, self.name, rect, size, color, true);
        if plate.open {
            let Rect { x, y, w, h } = QUILL;
            let lit = plate.pointed || plate.typed.is_some();
            let alpha = if lit { 255 } else { QUILL_ALPHA };
            let material = SpriteMaterial::tinted([255, 255, 255, alpha]);
            let sprites = &mut frame.group_sprites;
            push_image(sprites, kit.gothic.quill, at(x, y, w, h), FULL_UV, material);
        }
    }
}

/// Where the name's plate is, for a click on it: at `scale` with the reference canvas's
/// corner at `origin`.
pub fn plate_rect(scale: f32, origin: [f32; 2]) -> Rect {
    let Rect { x, y, w, h } = NAME_PLATE;
    canvas_scaled(scale, origin, CORNER[0] + x, CORNER[1] + y, w, h)
}

/// The hero's numbers, one for each of [`LINES`].
fn numbers(figure: &Figure) -> [String; LINES.len()] {
    let squad = &figure.squad;
    [
        figure.rank.level.to_string(),
        share(figure.moves, figure.move_points()),
        share(squad.used(), squad.leadership()),
        format!("{}", SIGHT_RADIUS.floor()),
    ]
}

fn share(part: u32, whole: u32) -> String {
    format!("{part} / {whole}")
}

/// A skill's place among the skills' pictures, if it has one.
fn picture_of(key: &str) -> Option<usize> {
    PICTURED.iter().position(|&pictured| pictured == key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::world::skills;
    use crate::game::world::squad::LANES;

    #[test]
    fn the_hero_turns_as_far_as_it_is_dragged() {
        let mut stance = Stance::default();
        // Nothing turns it while it is not held.
        stance.moved(500.0, 1.0);
        assert_eq!(stance.turned, 0.0);
        stance.hold(500.0);
        stance.moved(500.0 + ONCE_ROUND / 8.0, 1.0);
        stance.moved(500.0 + ONCE_ROUND / 4.0, 1.0);
        assert!((stance.turned - TAU / 4.0).abs() < 1e-4);
        // Let go it stays so, and goes on from there when it is held again.
        stance.let_go();
        stance.moved(0.0, 1.0);
        assert!((stance.turned - TAU / 4.0).abs() < 1e-4);
        stance.hold(0.0);
        stance.moved(-ONCE_ROUND / 2.0, 1.0);
        assert!((stance.turned - 3.0 * TAU / 4.0).abs() < 1e-4);
        // Once round is the stage's width whatever the window's size.
        let mut small = Stance::default();
        small.hold(0.0);
        small.moved(0.25 * ONCE_ROUND * 0.5, 0.5);
        assert!((small.turned - TAU / 4.0).abs() < 1e-4);
        small.moved(f32::NAN, 0.5);
        assert!(small.turned.is_finite());
    }

    #[test]
    fn the_window_s_texts_are_translated() {
        for text in LINES.into_iter().chain([NO_SKILLS, ABILITIES]) {
            assert!(crate::game::locale::is_translated(text), "{text}");
        }
    }

    #[test]
    fn every_skill_has_a_picture_of_its_own() {
        let mut pictures: Vec<usize> = skills::all()
            .iter()
            .map(|skill| picture_of(skill.key).expect(skill.key))
            .collect();
        pictures.sort_unstable();
        pictures.dedup();
        assert_eq!(pictures.len(), skills::all().len());
        assert_eq!(picture_of("juggling"), None);
    }

    #[test]
    fn its_parts_fit_the_picture() {
        const {
            let [width, height] = gothic::HERO;
            // The window is in the middle of the reference canvas.
            assert!(2.0 * CORNER[0] + width == 1920.0 && 2.0 * CORNER[1] + height == 1080.0);
            // The left part, down to the bag at 840: the portrait's frame, the lines'
            // names, the cards.
            assert!(FRAME[1] + FRAME[2] / 2.0 <= LINE_ROW[0]);
            // The quill, between the name and the plate's end.
            assert!(QUILL.x >= NAME_PLATE.x + NAME_PLATE.w - NAME_MARGIN);
            assert!(QUILL.x + QUILL.w <= NAME_PLATE.x + NAME_PLATE.w);
            assert!(QUILL.y >= NAME_PLATE.y);
            assert!(QUILL.y + QUILL.h <= NAME_PLATE.y + NAME_PLATE.h);
            assert!(LINE_ROW[0] + LINE_ROW[1] <= GRID[1]);
            let grid = LANES as f32 * (CARD[1] + CARD_GAP[1]) - CARD_GAP[1];
            assert!(GRID[1] + grid <= 840.0);
            assert!(GRID[0] + 2.0 * CARD[0] + CARD_GAP[0] <= 300.0);
            // The parchment (316..606, 146..786): every line under the one before.
            assert!(SHEET[0] >= 326.0 && SHEET[0] + SHEET[1] <= 596.0);
            assert!(NUMBERS[0] + LINES.len() as f32 * NUMBERS[1] <= HEADER[0]);
            assert!(HEADER[0] + HEADER[1] <= SKILLS_TOP[0]);
            assert!(SKILLS_TOP[0] + MOST_SKILLS as f32 * SKILLS_TOP[1] <= HINT_ROW[0]);
            assert!(HINT_ROW[0] + HINT_ROW[1] <= 776.0);
            assert!(SKILL_NAME[0] + SKILL_TEXT[0] <= SKILLS_TOP[1]);
            // The button, in its corner, clear of the thorns along the frame.
            assert!(BUTTON[0] + 40.0 <= NOOK.w && BUTTON[1] + 40.0 <= NOOK.h);
        }
        assert!(
            skills::all().len() <= MOST_SKILLS,
            "a hero may learn them all"
        );
    }
}
