//! The window that tells of one fighter while a battle goes on: its face, health and
//! experience, how it strikes and what it stands up to, what else it does, and what lasts on
//! it now. The battle and the squad's screens open it over themselves by the right button
//! (see [`super::battle_view`], [`super::squad_view`]), and any click closes it.
//!
//! What it tells follows Gallean's window of a unit (Apache-2.0, see licenses/GALLEAN.md);
//! what it looks like is this game's. Positions are reference pixels from the panel's corner.

use super::battle::{Aid, Fighter, Ill, Side, Source, Threat, Ward};
use super::experience::{self, Rank};
use super::figure::FigureKind;
use crate::engine::render::ui_renderer::{LabelId, TextAlign, TextStyle, UiFrame, UiRenderer};
use crate::engine::ui::geometry::Rect;
use crate::game::locale::Language;
use crate::game::menus::gothic::{self, Livery, Portrait, fitted};
use crate::game::menus::widgets::{self, Opening, UiKit, palette, push_flat};

/// How wide the panel is, and how high it is without the notes and for each of them.
const WIDTH: f32 = 780.0;
const HEIGHT: f32 = 490.0;
const NOTE_STEP: f32 = 33.0;
/// The face in its square frame (its corner and side).
const FRAME: [f32; 3] = [46.0, 40.0, 212.0];
/// Beside it: the left and the width of all there; the tops, heights and text sizes of the
/// name, of what it is, and of the bars of health and of experience.
const BESIDE: [f32; 2] = [290.0, 440.0];
const NAME: [f32; 3] = [52.0, 48.0, 36.0];
const TITLE: [f32; 3] = [102.0, 28.0, 19.0];
const HEALTH_BAR: [f32; 3] = [146.0, 32.0, 20.0];
const RANK_BAR: [f32; 3] = [190.0, 24.0, 16.0];
/// The line under them.
const RULE: f32 = 268.0;
/// The numbers, in two columns: their lefts and width, the first one's top, the step
/// between them, the text's size.
const COLUMNS: [f32; 2] = [54.0, 412.0];
const COLUMN: f32 = 318.0;
const NUMBERS: [f32; 3] = [284.0, 40.0, 22.0];
/// The notes: the first one's top, where what they tell begins, the text's size.
const NOTES: [f32; 3] = [416.0, 230.0, 19.0];
/// How to close it, above the panel's foot (its top, height, text size).
const CLOSING: [f32; 3] = [48.0, 24.0, 16.0];
/// What is behind it gets this dark.
const SHADE: [u8; 4] = [0, 0, 0, 130];
const RANK_COLOR: [u8; 4] = [150, 116, 54, 255];
const LINE_COLOR: [u8; 4] = [226, 190, 128, 70];

const EXPERIENCE: &str = "Experience";
const HERO: &str = "Hero";
const LARGE: &str = "Large creature";
const FALLEN: &str = "Fallen";
const GONE: &str = "Left the battle";
/// The numbers: each column's.
const NUMBER_NAMES: [&str; 6] = [
    "Damage",
    "Accuracy",
    "Initiative",
    "Protection",
    "Blow",
    "Made of",
];
/// What the notes tell of.
const AFFLICTS: &str = "Afflicts";
const DRAINS: &str = "Drains";
const HELPS: &str = "Helps";
const IMMUNE: &str = "Immune to";
const RESISTS: &str = "Withstands once";
const NOW: &str = "Now";
const MOST_NOTES: usize = 6;
const CLOSE: &str = "Click anywhere to close";

/// Whom the window tells of.
pub struct About<'a> {
    pub kind: &'static FigureKind,
    /// What it is called: a hero may have a name of its own.
    pub name: &'a str,
    pub rank: Rank,
    pub fighter: &'a Fighter,
    /// The health it is seen to have, and what lasts on it, as its card tells it.
    pub health: u32,
    pub lasts: String,
    pub portrait: Option<Portrait>,
}

pub struct FighterWindow {
    language: Language,
    name: LabelId,
    title: LabelId,
    health: LabelId,
    rank: LabelId,
    numbers: [[LabelId; 2]; NUMBER_NAMES.len()],
    notes: [[LabelId; 2]; MOST_NOTES],
    closing: LabelId,
    /// How far it has opened.
    opening: Opening,
    /// Texts the labels show now, in [`Self::labels`]'s order.
    shown: Vec<String>,
}

impl FighterWindow {
    pub fn new(renderer: &mut UiRenderer, language: Language) -> Self {
        let mut label = |bold, align| gothic::label(renderer, "", TextStyle { bold, align });
        let (left, center, right) = (TextAlign::Left, TextAlign::Center, TextAlign::Right);
        Self {
            language,
            name: label(true, left),
            title: label(false, left),
            health: label(true, center),
            rank: label(false, center),
            numbers: NUMBER_NAMES.map(|_| [label(false, left), label(true, right)]),
            notes: [(); MOST_NOTES].map(|_| [label(false, left), label(true, left)]),
            closing: label(false, center),
            opening: Opening::done(),
            shown: vec![String::new(); 5 + 2 * NUMBER_NAMES.len() + 2 * MOST_NOTES],
        }
    }

    fn labels(&self) -> impl Iterator<Item = LabelId> {
        [self.name, self.title, self.health, self.rank, self.closing]
            .into_iter()
            .chain(self.numbers.into_iter().flatten())
            .chain(self.notes.into_iter().flatten())
    }

    /// Opens the window as it comes to be `shown`.
    pub fn animate(&mut self, shown: bool, dt: f32) {
        self.opening.follow(shown, dt);
    }

    /// Draws it over the screen (the popup layer) in the middle of a window of `size`
    /// reference pixels, `scale` pixels to each.
    pub fn draw(
        &mut self,
        renderer: &mut UiRenderer,
        frame: &mut UiFrame,
        kit: &UiKit,
        about: &About,
        [width, height]: [f32; 2],
        scale: f32,
    ) {
        let language = self.language;
        let numbers = numbers(about.fighter, language);
        let notes = notes(about.fighter, &about.lasts, language);
        let needed = experience::needed(about.kind, about.rank.level);
        let mut texts = vec![
            about.name.to_owned(),
            title(about, language),
            language.hit_points(about.health, about.fighter.max_health),
            format!(
                "{} {} / {needed}",
                language.tr(EXPERIENCE),
                about.rank.experience
            ),
            language.tr(CLOSE).to_owned(),
        ];
        for (name, number) in NUMBER_NAMES.into_iter().zip(&numbers) {
            texts.extend([language.tr(name).to_owned(), number.clone()]);
        }
        for index in 0..MOST_NOTES {
            texts.extend(match notes.get(index) {
                Some((name, told)) => [language.tr(name).to_owned(), told.clone()],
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

        let window = widgets::scaled(scale, 0.0, 0.0, width, height);
        (self.opening).draw_popup(frame, kit, SHADE, [window.w, window.h]);
        // (The pieces of these windows are drawn into the group.)
        frame.swap_group_and_popup();

        let art = &kit.gothic;
        let high = HEIGHT + NOTE_STEP * notes.len() as f32;
        let corner = [(width - WIDTH) / 2.0, (height - high) / 2.0];
        let at = |x: f32, y: f32, w: f32, h: f32| {
            widgets::scaled(scale, corner[0] + x, corner[1] + y, w, h)
        };
        let size = |reference: f32| (reference * scale).round();
        let panel = at(0.0, 0.0, WIDTH, high);
        gothic::push_panel(frame, art, panel, scale, 1.0);
        let middle = panel.x + panel.w / 2.0;
        gothic::push_crest(frame, art, middle, panel.y + 10.0 * scale, scale);

        let livery = match about.fighter.side {
            Side::Player => Livery::Ours,
            Side::Enemy => Livery::Theirs,
        };
        let [x, y, side] = FRAME;
        let rect = at(x, y, side, side);
        gothic::push_framed(frame, art, rect, about.portrait, livery, about.health == 0);

        let [left, wide] = BESIDE;
        let row = |[top, high, _]: [f32; 3]| at(left, top, wide, high);
        let rect = row(NAME);
        let name_size = fitted(size(NAME[2]), &texts[0], rect.w);
        widgets::push_label(frame, self.name, rect, name_size, gothic::GOLD, true);
        let rect = row(TITLE);
        widgets::push_label(
            frame,
            self.title,
            rect,
            size(TITLE[2]),
            gothic::SILVER,
            true,
        );
        let share = |part: u32, whole: u32| part as f32 / whole.max(1) as f32;
        for (place, label, share, color) in [
            (
                HEALTH_BAR,
                self.health,
                share(about.health, about.fighter.max_health),
                livery.health(),
            ),
            (
                RANK_BAR,
                self.rank,
                share(about.rank.experience, needed),
                RANK_COLOR,
            ),
        ] {
            let rect = row(place);
            push_bar(frame, kit, rect, share, color, scale);
            widgets::push_label(frame, label, rect, size(place[2]), palette::TEXT, true);
        }

        let line = at(COLUMNS[0], RULE, COLUMNS[1] + COLUMN - COLUMNS[0], 1.0);
        let line = Rect {
            h: line.h.max(1.0),
            ..line
        };
        push_flat(&mut frame.group_sprites, kit, line, LINE_COLOR);
        let [first, step, text] = NUMBERS;
        for (index, [name, number]) in self.numbers.into_iter().enumerate() {
            let (column, row) = (index % 2, index / 2);
            let rect = at(COLUMNS[column], first + row as f32 * step, COLUMN, step);
            widgets::push_label(frame, name, rect, size(text), gothic::SILVER, true);
            widgets::push_label(frame, number, rect, size(text), palette::TEXT, true);
        }
        let [first, told_from, text] = NOTES;
        for (index, (_, told)) in notes.iter().enumerate() {
            let [name, note] = self.notes[index];
            let top = first + index as f32 * NOTE_STEP;
            let rect = at(COLUMNS[0], top, told_from - COLUMNS[0], NOTE_STEP);
            widgets::push_label(frame, name, rect, size(text), gothic::SILVER, true);
            let rect = at(told_from, top, COLUMNS[1] + COLUMN - told_from, NOTE_STEP);
            let text = fitted(size(text), told, rect.w * 1.1);
            widgets::push_label(frame, note, rect, text, gothic::GOLD, true);
        }
        let [up, tall, text] = CLOSING;
        let rect = at(0.0, high - up, WIDTH, tall);
        let mut color = gothic::SILVER;
        color[3] = 170;
        widgets::push_label(frame, self.closing, rect, size(text), color, true);

        frame.swap_group_and_popup();
    }
}

/// A bar at `rect` (px), `share` (0..1) of it full of `color`.
fn push_bar(frame: &mut UiFrame, kit: &UiKit, rect: Rect, share: f32, color: [u8; 4], scale: f32) {
    let sprites = &mut frame.group_sprites;
    let rim = (2.0 * scale).round().max(1.0);
    push_flat(sprites, kit, gothic::grown(rect, rim), [92, 82, 66, 255]);
    push_flat(sprites, kit, rect, gothic::SOCKET);
    let full = Rect {
        w: (rect.w * share.clamp(0.0, 1.0)).round(),
        ..rect
    };
    if full.w > 0.0 {
        push_flat(sprites, kit, full, color);
        let shine = Rect {
            h: (rect.h / 6.0).round().max(1.0),
            ..full
        };
        push_flat(sprites, kit, shine, [255, 255, 255, 45]);
    }
}

/// What it is: "Hero · level 2".
fn title(about: &About, language: Language) -> String {
    let fighter = about.fighter;
    let mut parts = Vec::new();
    if fighter.leads {
        parts.push(language.tr(HERO).to_owned());
    }
    if fighter.large {
        parts.push(language.tr(LARGE).to_owned());
    }
    parts.push(language.level(about.rank.level));
    if about.health == 0 {
        parts.push(language.tr(FALLEN).to_owned());
    } else if fighter.fled {
        parts.push(language.tr(GONE).to_owned());
    }
    // As a sentence begins.
    let text = parts.join(" · ");
    let mut letters = text.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => text,
    }
}

/// The numbers under [`NUMBER_NAMES`], as they are now, with all that lasts on it.
fn numbers(fighter: &Fighter, language: Language) -> [String; NUMBER_NAMES.len()] {
    let [low, high] = fighter.damage.map(|damage| fighter.struck(damage));
    let damage = match (high, fighter.twice) {
        (0, _) => "—".to_owned(),
        (_, false) => format!("{low}–{high}"),
        (_, true) => format!("{low}–{high} ×2"),
    };
    [
        damage,
        format!("{}%", fighter.hit_chance()),
        fighter.quickness().to_string(),
        format!("{}%", fighter.guard()),
        language.reach_short(fighter.reach).to_owned(),
        language.tr(source_name(fighter.source)).to_owned(),
    ]
}

/// What else there is to tell of it: what of (English) and what.
fn notes(fighter: &Fighter, lasts: &str, language: Language) -> Vec<(&'static str, String)> {
    let mut notes = Vec::new();
    if let Some(affliction) = &fighter.affliction {
        let chance = Fighter {
            accuracy: affliction.chance,
            ..fighter.clone()
        }
        .hit_chance();
        let name = language.tr(ill_name(affliction.kind));
        notes.push((AFFLICTS, language.affliction(name, affliction, chance)));
    }
    if let Some(drain) = fighter.drain {
        notes.push((DRAINS, language.drain(drain)));
    }
    if let Some(aid) = fighter.aid {
        let against = match aid {
            Aid::Protect(threat) => language.tr(threat_name(threat)),
            _ => "",
        };
        notes.push((HELPS, language.aid(aid, against)));
    }
    // (A ward another one gave shows with its own, for as long as it lasts.)
    for (name, once) in [(IMMUNE, false), (RESISTS, true)] {
        let mut threats: Vec<&str> = (fighter.wards.iter())
            .filter(|ward: &&Ward| ward.once == once)
            .map(|ward| language.tr(threat_name(ward.against)))
            .collect();
        threats.dedup();
        if !threats.is_empty() {
            notes.push((name, threats.join(", ")));
        }
    }
    if !lasts.is_empty() {
        notes.push((NOW, lasts.to_owned()));
    }
    notes
}

fn source_name(source: Source) -> &'static str {
    match source {
        Source::Weapon => "Weapon",
        Source::Mind => "Mind",
        Source::Life => "Life",
        Source::Death => "Death",
        Source::Fire => "Fire",
        Source::Water => "Water",
        Source::Earth => "Earth",
        Source::Air => "Air",
    }
}

fn ill_name(ill: Ill) -> &'static str {
    match ill {
        Ill::Poison => "Poison",
        Ill::Frostbite => "Frostbite",
        Ill::Blister => "Burns",
        Ill::Paralysis => "Paralysis",
        Ill::Petrify => "Turning to stone",
        Ill::Fear => "Fear",
        Ill::Weaken => "Weakness",
        Ill::Slow => "Slowness",
        Ill::Shatter => "Broken armor",
    }
}

fn threat_name(threat: Threat) -> &'static str {
    match threat {
        Threat::Of(source) => source_name(source),
        Threat::An(ill) => ill_name(ill),
    }
}

#[cfg(test)]
mod tests {
    use super::super::battle::{Affliction, Drain, Lasting, Reach};
    use super::super::figure::{DRAGON, KNIGHT};
    use super::super::squad::Cell;
    use super::*;
    use crate::game::locale::is_translated;

    fn knight() -> Fighter {
        Fighter::of(&KNIGHT, 2, Side::Player, Cell::FRONT_MIDDLE, 40)
    }

    #[test]
    fn the_window_s_texts_are_translated() {
        let sources = [
            Source::Weapon,
            Source::Mind,
            Source::Life,
            Source::Death,
            Source::Fire,
            Source::Water,
            Source::Earth,
            Source::Air,
        ];
        let texts = [EXPERIENCE, HERO, LARGE, FALLEN, GONE, CLOSE]
            .into_iter()
            .chain(NUMBER_NAMES)
            .chain([AFFLICTS, DRAINS, HELPS, IMMUNE, RESISTS, NOW])
            .chain(sources.map(source_name))
            .chain(Ill::ALL.map(ill_name));
        for text in texts {
            assert!(is_translated(text), "{text}");
        }
    }

    #[test]
    fn it_tells_what_the_fighter_is_now() {
        let mut fighter = knight();
        fighter.damage = [20, 30];
        fighter.initiative = 50;
        fighter.armor = 10;
        let plain = numbers(&fighter, Language::English);
        assert_eq!(plain[0], "20–30");
        assert_eq!((plain[2].as_str(), plain[3].as_str()), ("50", "10%"));
        fighter.twice = true;
        fighter.rallied = Some(Lasting {
            amount: 50,
            turns: 1,
        });
        fighter.slowed = Some(Lasting {
            amount: 20,
            turns: 1,
        });
        fighter.defending = true;
        let now = numbers(&fighter, Language::English);
        assert_eq!(now[0], "30–45 ×2");
        assert_eq!((now[2].as_str(), now[3].as_str()), ("40", "55%"));
        fighter.damage = [0, 0];
        assert_eq!(numbers(&fighter, Language::English)[0], "—");
    }

    #[test]
    fn its_title_says_who_it_is_and_how_it_fares() {
        let mut fighter = knight();
        let title = |fighter: &Fighter, health: u32| {
            let about = About {
                kind: &KNIGHT,
                rank: Rank {
                    level: 2,
                    ..Rank::FIRST
                },
                fighter,
                health,
                lasts: String::new(),
                name: "Archlich",
                portrait: None,
            };
            [Language::English, Language::Ukrainian].map(|language| title(&about, language))
        };
        assert_eq!(title(&fighter, 40), ["Level 2", "Рівень 2"]);
        fighter.leads = true;
        assert_eq!(title(&fighter, 40)[1], "Герой · рівень 2");
        assert!(title(&fighter, 0)[0].ends_with("Fallen"));
        let dragon = Fighter::of(&DRAGON, 1, Side::Enemy, Cell::FRONT_MIDDLE, 40);
        assert!(title(&dragon, 40)[0].starts_with("Large creature"));
    }

    #[test]
    fn it_notes_all_a_fighter_may_do_and_there_is_room_for_it() {
        let mut fighter = knight();
        assert_eq!(notes(&fighter, "", Language::English).len(), 0);
        fighter.affliction = Some(Affliction {
            kind: Ill::Poison,
            power: 6,
            turns: [2, 4],
            chance: 80,
        });
        fighter.drain = Some(Drain {
            percent: 50,
            shared: true,
        });
        fighter.aid = Some(Aid::Protect(Threat::Of(Source::Fire)));
        let ward = |against, once| Ward {
            against,
            once,
            from: None,
        };
        fighter.wards = vec![
            ward(Threat::Of(Source::Death), false),
            ward(Threat::An(Ill::Fear), false),
            ward(Threat::Of(Source::Mind), true),
        ];
        let told = notes(&fighter, "Poison 2", Language::English);
        assert_eq!(told.len(), MOST_NOTES);
        let of = |name: &str| {
            let note = told.iter().find(|(note, _)| *note == name);
            note.map(|(_, told)| told.as_str()).unwrap()
        };
        assert_eq!(of(IMMUNE), "Death, Fear");
        assert_eq!(of(RESISTS), "Mind");
        assert_eq!(of(NOW), "Poison 2");
        assert!(of(AFFLICTS).contains("6") && of(AFFLICTS).contains("93%"));
        assert!(of(HELPS).contains("Fire"));
    }

    #[test]
    fn its_parts_lie_one_under_another() {
        const {
            assert!(FRAME[0] + FRAME[2] <= BESIDE[0] && BESIDE[0] + BESIDE[1] <= WIDTH - 40.0);
            assert!(NAME[0] + NAME[1] <= TITLE[0] && TITLE[0] + TITLE[1] <= HEALTH_BAR[0]);
            assert!(HEALTH_BAR[0] + HEALTH_BAR[1] < RANK_BAR[0]);
            assert!(RANK_BAR[0] + RANK_BAR[1] < RULE && FRAME[1] + FRAME[2] < RULE);
            assert!(COLUMNS[0] + COLUMN < COLUMNS[1] && COLUMNS[1] + COLUMN <= WIDTH - 40.0);
            let rows = NUMBER_NAMES.len() as f32 / 2.0;
            assert!(RULE < NUMBERS[0] && NUMBERS[0] + rows * NUMBERS[1] <= NOTES[0]);
            assert!(NOTES[0] <= HEIGHT - CLOSING[0]);
            // With every note it still fits the lowest window.
            assert!(HEIGHT + MOST_NOTES as f32 * NOTE_STEP < 1000.0);
        }
        // Every way to reach a foe has its short name.
        for reach in [Reach::Melee, Reach::Ranged, Reach::Magic] {
            assert!(!Language::Ukrainian.reach_short(reach).is_empty());
        }
    }
}
