//! The window that tells of one fighter: its face, name and a few words about it, and beside
//! them its level, health and what it stands up to, how it strikes, and, when there is any,
//! what else it does and what lasts on it now. The battle and the squad's screens open it
//! over themselves by the right button (see [`super::battle_view`], [`super::squad_view`]),
//! and any click closes it.
//!
//! What it tells follows Gallean's window of a unit (Apache-2.0, see licenses/GALLEAN.md);
//! how it is laid out is the owner's word of 2026-12-30: a scroll on a rod, the face in a
//! frame of branches, dark ink. The scroll is one picture, `assets/ui/gothic/scroll.webp`
//! (drawn by `tools/ui`), clear where the face shows; positions are reference pixels of it.

use super::battle::{Aid, Fighter, Ill, Reach, Side, Source, Threat, Ward};
use super::experience::{self, Rank};
use super::figure::FigureKind;
use super::squad::Cell;
use crate::engine::render::ui_renderer::{
    LabelId, TextAlign, TextFont, TextStyle, UiFrame, UiRenderer,
};
use crate::engine::ui::geometry::Rect;
use crate::game::locale::Language;
use crate::game::menus::gothic::{self, Livery, Portrait, fitted};
use crate::game::menus::widgets::{self, Opening, UiKit};

/// The opening for the face, and how far the scroll is cut out past it, under the frame.
const FACE: Rect = Rect::new(180.0, 200.0, 300.0, 372.0);
const UNDER_FRAME: f32 = 10.0;
/// Under the face: the left and the width of all there; the tops, heights and text sizes of
/// the name, of what else it is, and of the first line about it.
const LEFT: [f32; 2] = [156.0, 348.0];
const NAME: [f32; 3] = [650.0, 46.0, 36.0];
const TITLE: [f32; 3] = [694.0, 26.0, 20.0];
const ABOUT: [f32; 3] = [726.0, 28.0, 22.0];
const UNDER_NAME: f32 = 6.0;
/// Beside it: where the captions begin, where what they tell does and how wide that is.
const CAPTION: f32 = 572.0;
const TOLD: [f32; 2] = [760.0, 222.0];
/// The rows: the first one's top in each block, the step between them, the text's size.
const BLOCKS: [f32; 2] = [112.0, 392.0];
const ROW: [f32; 2] = [37.0, 25.0];
/// The notes under them: the first line's top, the step between the lines and that more
/// between the notes, the text's size; where what they tell begins and how wide it is.
const NOTES: [f32; 4] = [692.0, 26.0, 5.0, 20.0];
const NOTE: [f32; 2] = [700.0, 270.0];
/// Lines are broken at their width, and drawn in this much more: sizes are rounded to
/// whole pixels, and a label breaks what does not fit it on its own.
const SPARE: f32 = 1.07;
/// The ink, darker than on the hero's paler parchment, for its thin letters to be read; and
/// that of what else a fighter is.
const INK: [u8; 4] = [20, 13, 8, 255];
const INK_FAINT: [u8; 4] = [58, 38, 22, 255];
/// What is behind it gets this dark.
const SHADE: [u8; 4] = [0, 0, 0, 130];

/// The most lines about a fighter, and the most letters that surely fit them.
const ABOUT_LINES: usize = 5;
pub const MOST_LETTERS: usize = 160;
/// The most notes, and the most lines of each.
const MOST_NOTES: usize = 4;
const NOTE_LINES: usize = 2;

const HERO: &str = "Hero";
const LARGE: &str = "Large creature";
const FALLEN: &str = "Fallen";
const GONE: &str = "Left the battle";
/// The captions of the rows: what it is, then how it strikes.
const FIRST_ROWS: usize = 6;
const ROWS: [&str; 13] = [
    "Level",
    "Experience",
    "Health",
    "Protection",
    "Immunities",
    "Wards",
    "Blow",
    "Accuracy",
    "Damage",
    "Source",
    "Initiative",
    "Reach",
    "Targets",
];
/// What a row tells of nothing.
const NONE: &str = "None";
/// What the notes tell of.
const AFFLICTS: &str = "Afflicts";
const DRAINS: &str = "Drains";
const HELPS: &str = "Helps";
const NOW: &str = "Now";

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

/// A text of several lines, a label for each.
struct Passage<const LINES: usize> {
    labels: [LabelId; LINES],
    text: String,
    /// How many lines the text takes.
    lines: usize,
}

impl<const LINES: usize> Passage<LINES> {
    fn new(mut label: impl FnMut() -> LabelId) -> Self {
        Self {
            labels: [(); LINES].map(|_| label()),
            text: String::new(),
            lines: 0,
        }
    }

    /// Shows `text` broken into lines of `width` reference pixels at the text size `size`.
    fn set(&mut self, renderer: &mut UiRenderer, text: &str, size: f32, width: f32) {
        // Measured large, for a line to break the same whatever the window's size.
        const FINE: f32 = 4.0;
        if text == self.text {
            return;
        }
        text.clone_into(&mut self.text);
        let lines = broken(text, width * FINE, LINES, |line| {
            renderer.text_width(TextFont::Serif, line, false, size * FINE)
        });
        self.lines = lines.len();
        for (label, line) in self.labels.into_iter().zip(&lines) {
            renderer.set_label_text(label, line);
        }
    }

    fn lines(&self) -> impl Iterator<Item = LabelId> {
        self.labels.into_iter().take(self.lines)
    }
}

/// `text` in lines no wider than `width`, as `measure` tells it, broken between words; what
/// is over `most` lines stays in the last one.
fn broken(
    text: &str,
    width: f32,
    most: usize,
    mut measure: impl FnMut(&str) -> f32,
) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        let full = lines.len() == most;
        match lines.last_mut() {
            Some(line) => {
                let longer = format!("{line} {word}");
                if full || measure(&longer) <= width {
                    *line = longer;
                } else {
                    lines.push(word.to_owned());
                }
            }
            None => lines.push(word.to_owned()),
        }
    }
    lines
}

pub struct FighterWindow {
    language: Language,
    name: LabelId,
    title: LabelId,
    about: Passage<ABOUT_LINES>,
    /// Each row's caption and what it tells.
    rows: [[LabelId; 2]; ROWS.len()],
    /// Each note's caption and what it tells.
    notes: [(LabelId, Passage<NOTE_LINES>); MOST_NOTES],
    /// How far it has opened.
    opening: Opening,
    /// Texts the labels of one line show now, in [`Self::labels`]'s order.
    shown: Vec<String>,
}

impl FighterWindow {
    pub fn new(renderer: &mut UiRenderer, language: Language) -> Self {
        let mut label = |bold, align| gothic::label(renderer, "", TextStyle { bold, align });
        let (left, center) = (TextAlign::Left, TextAlign::Center);
        Self {
            language,
            name: label(true, center),
            title: label(false, center),
            about: Passage::new(|| label(false, left)),
            rows: ROWS.map(|_| [label(true, left), label(false, left)]),
            notes: [(); MOST_NOTES]
                .map(|_| (label(true, left), Passage::new(|| label(false, left)))),
            opening: Opening::done(),
            shown: vec![String::new(); 2 + 2 * ROWS.len() + MOST_NOTES],
        }
    }

    fn labels(&self) -> impl Iterator<Item = LabelId> {
        [self.name, self.title]
            .into_iter()
            .chain(self.rows.into_iter().flatten())
            .chain(self.notes.iter().map(|(caption, _)| *caption))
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
        let caption = |text: &'static str| format!("{}:", language.tr(text));
        let notes = notes(about.fighter, &about.lasts, language);
        let mut texts = vec![about.name.to_owned(), title(about, language)];
        for (name, told) in ROWS.into_iter().zip(rows(about, language)) {
            texts.extend([caption(name), told]);
        }
        for index in 0..MOST_NOTES {
            let name = notes.get(index).map(|(name, _)| caption(name));
            texts.push(name.unwrap_or_default());
        }
        let labels: Vec<LabelId> = self.labels().collect();
        for ((label, text), shown) in labels.into_iter().zip(&texts).zip(&mut self.shown) {
            if text != shown {
                renderer.set_label_text(label, text);
                shown.clone_from(text);
            }
        }
        let words = about.kind.about.map_or("", |words| language.tr(words));
        self.about.set(renderer, words, ABOUT[2], LEFT[1]);
        for (index, (_, passage)) in self.notes.iter_mut().enumerate() {
            let told = notes.get(index).map_or("", |(_, told)| told);
            passage.set(renderer, told, NOTES[3], NOTE[1]);
        }

        let window = widgets::scaled(scale, 0.0, 0.0, width, height);
        (self.opening).draw_popup(frame, kit, SHADE, [window.w, window.h]);
        // (The pieces of these windows are drawn into the group.)
        frame.swap_group_and_popup();

        let art = &kit.gothic;
        let [across, down] = gothic::SCROLL;
        let corner = [(width - across) / 2.0, (height - down) / 2.0];
        let at = |x: f32, y: f32, w: f32, h: f32| {
            widgets::scaled(scale, corner[0] + x, corner[1] + y, w, h)
        };
        let size = |reference: f32| (reference * scale).round();
        let livery = match about.fighter.side {
            Side::Player => Livery::Ours,
            Side::Enemy => Livery::Theirs,
        };
        let Rect { x, y, w, h } = gothic::grown(FACE, UNDER_FRAME);
        let face = at(x, y, w, h);
        gothic::push_portrait(frame, art, face, about.portrait, livery, about.health == 0);
        gothic::push_piece(frame, art.scroll, at(0.0, 0.0, across, down));

        let mut write = |label: LabelId, rect: Rect, size: f32, color: [u8; 4]| {
            widgets::push_label(frame, label, rect, size, color, false);
        };
        let [left, wide] = LEFT;
        let [top, high, text] = NAME;
        let rect = at(left, top, wide, high);
        let name_size = fitted(size(text), &texts[0], rect.w);
        write(self.name, rect, name_size, INK);
        let [top, high, text] = TITLE;
        let rect = at(left, top, wide, high);
        write(self.title, rect, size(text), INK_FAINT);
        // (Without a title what is told of it stands closer to the name.)
        let [first, step, text] = ABOUT;
        let first = if texts[1].is_empty() {
            NAME[0] + NAME[1] + UNDER_NAME
        } else {
            first
        };
        for (row, line) in self.about.lines().enumerate() {
            let rect = at(left, first + row as f32 * step, wide * SPARE, step);
            write(line, rect, size(text), INK);
        }

        let [step, text] = ROW;
        for (index, [name, told]) in self.rows.into_iter().enumerate() {
            let top = row_top(index);
            let rect = at(CAPTION, top, TOLD[0] - CAPTION, step);
            write(name, rect, size(text), INK);
            let [left, wide] = TOLD;
            let rect = at(left, top, wide, step);
            let told_size = fitted(size(text), &texts[3 + 2 * index], rect.w);
            write(told, rect, told_size, INK);
        }
        let [mut top, step, between, text] = NOTES;
        for (index, (name, told)) in self.notes.iter().take(notes.len()).enumerate() {
            let rect = at(CAPTION, top, NOTE[0] - CAPTION, step);
            write(*name, rect, size(text), INK);
            let lasts = notes[index].0 == NOW;
            let color = if lasts { gothic::INK_RED } else { INK };
            for line in told.lines() {
                let rect = at(NOTE[0], top, NOTE[1] * SPARE, step);
                write(line, rect, size(text), color);
                top += step;
            }
            top += between;
        }

        frame.swap_group_and_popup();
    }
}

/// Where row `index` of [`ROWS`] begins.
fn row_top(index: usize) -> f32 {
    let (block, row) = match index.checked_sub(FIRST_ROWS) {
        Some(row) => (1, row),
        None => (0, index),
    };
    BLOCKS[block] + row as f32 * ROW[0]
}

/// What else it is: "Hero", "Large creature · fallen"; nothing for most.
fn title(about: &About, language: Language) -> String {
    let fighter = about.fighter;
    let parts: Vec<&str> = [
        (fighter.leads, HERO),
        (fighter.large, LARGE),
        (about.health == 0, FALLEN),
        (about.health > 0 && fighter.fled, GONE),
    ]
    .into_iter()
    .filter(|(is, _)| *is)
    .map(|(_, name)| language.tr(name))
    .collect();
    parts.join(" · ")
}

/// What the rows under [`ROWS`] tell, as it is now, with all that lasts on it. What an
/// affliction it brings adds stands after a slash: "Fangs / Poison", "80% / 90%".
fn rows(about: &About, language: Language) -> [String; ROWS.len()] {
    let About { kind, fighter, .. } = about;
    let needed = experience::needed(kind, about.rank.level);
    let none = || language.tr(NONE).to_owned();
    // (A ward another one gave shows with its own, for as long as it lasts.)
    let wards = |once: bool| {
        let mut threats: Vec<&str> = (fighter.wards.iter())
            .filter(|ward: &&Ward| ward.once == once)
            .map(|ward| language.tr(threat_name(ward.against)))
            .collect();
        threats.dedup();
        if threats.is_empty() {
            none()
        } else {
            threats.join(", ")
        }
    };
    let [low, high] = fighter.damage.map(|damage| fighter.struck(damage));
    let mut damage = match (high, fighter.twice) {
        (0, _) => "—".to_owned(),
        (_, false) => format!("{low}–{high}"),
        (_, true) => format!("{low}–{high} ×2"),
    };
    let with = kind.strike.unwrap_or(source_name(fighter.source));
    let mut strike = language.tr(with).to_owned();
    let mut chances = format!("{}%", fighter.hit_chance());
    if let Some(affliction) = &fighter.affliction {
        strike += &format!(" / {}", language.tr(ill_name(affliction.kind)));
        chances += &format!(" / {}%", affliction_chance(fighter, affliction.chance));
        if matches!(affliction.kind, Ill::Poison | Ill::Frostbite | Ill::Blister) {
            damage += &format!(" / {}", affliction.power);
        }
    }
    let targets = match fighter.reach {
        Reach::Melee | Reach::Ranged => 1,
        Reach::Magic => Cell::all().len(),
    };
    [
        about.rank.level.to_string(),
        format!("{} / {needed} ({})", about.rank.experience, fighter.worth),
        format!("{} / {}", about.health, fighter.max_health),
        format!("{}%", fighter.guard()),
        wards(false),
        wards(true),
        strike,
        chances,
        damage,
        language.tr(source_name(fighter.source)).to_owned(),
        fighter.quickness().to_string(),
        language.reach_short(fighter.reach).to_owned(),
        targets.to_string(),
    ]
}

/// How often (percent) `fighter` brings an affliction that is `sure` that much.
fn affliction_chance(fighter: &Fighter, sure: u32) -> u32 {
    let as_sure = Fighter {
        accuracy: sure,
        ..fighter.clone()
    };
    as_sure.hit_chance()
}

/// What else there is to tell of it: what of (English) and what.
fn notes(fighter: &Fighter, lasts: &str, language: Language) -> Vec<(&'static str, String)> {
    let mut notes = Vec::new();
    if let Some(affliction) = &fighter.affliction {
        let chance = affliction_chance(fighter, affliction.chance);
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
    use super::super::battle::{Affliction, Drain, Lasting};
    use super::super::data;
    use super::super::figure::{DRAGON, KNIGHT};
    use super::*;
    use crate::game::locale::is_translated;

    fn knight() -> Fighter {
        Fighter::of(&KNIGHT, 2, Side::Player, Cell::FRONT_MIDDLE, 40)
    }

    fn about(fighter: &Fighter, health: u32) -> About<'_> {
        About {
            kind: &KNIGHT,
            name: "Archlich",
            rank: Rank {
                level: 2,
                ..Rank::FIRST
            },
            fighter,
            health,
            lasts: String::new(),
            portrait: None,
        }
    }

    /// What the row under `caption` tells of `fighter`, in English.
    fn told(fighter: &Fighter, caption: &str) -> String {
        let row = ROWS.iter().position(|&name| name == caption).unwrap();
        rows(&about(fighter, 40), Language::English)[row].clone()
    }

    fn poison() -> Affliction {
        Affliction {
            kind: Ill::Poison,
            power: 6,
            turns: [2, 4],
            chance: 80,
        }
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
        let texts = [HERO, LARGE, FALLEN, GONE, NONE]
            .into_iter()
            .chain(ROWS)
            .chain([AFFLICTS, DRAINS, HELPS, NOW])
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
        assert_eq!(told(&fighter, "Damage"), "20–30");
        assert_eq!(told(&fighter, "Initiative"), "50");
        assert_eq!(told(&fighter, "Protection"), "10%");
        assert_eq!(told(&fighter, "Level"), "2");
        let health = format!("40 / {}", fighter.max_health);
        assert_eq!(told(&fighter, "Health"), health);
        let worth = format!("({})", fighter.worth);
        assert!(told(&fighter, "Experience").ends_with(&worth));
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
        assert_eq!(told(&fighter, "Damage"), "30–45 ×2");
        assert_eq!(told(&fighter, "Initiative"), "40");
        assert_eq!(told(&fighter, "Protection"), "55%");
        fighter.damage = [0, 0];
        assert_eq!(told(&fighter, "Damage"), "—");
    }

    #[test]
    fn an_affliction_stands_after_a_slash_and_wards_in_rows_of_their_own() {
        let mut fighter = knight();
        assert_eq!(told(&fighter, "Blow"), "Weapon");
        assert_eq!(told(&fighter, "Immunities"), NONE);
        assert_eq!(told(&fighter, "Wards"), NONE);
        fighter.damage = [20, 30];
        fighter.affliction = Some(poison());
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
        assert_eq!(told(&fighter, "Blow"), "Weapon / Poison");
        assert_eq!(told(&fighter, "Damage"), "20–30 / 6");
        assert!(told(&fighter, "Accuracy").ends_with(" / 93%"));
        assert_eq!(told(&fighter, "Immunities"), "Death, Fear");
        assert_eq!(told(&fighter, "Wards"), "Mind");
        // One that takes no health has no number of its own there.
        fighter.affliction = Some(Affliction {
            kind: Ill::Fear,
            ..poison()
        });
        assert_eq!(told(&fighter, "Damage"), "20–30");
    }

    #[test]
    fn it_tells_how_many_a_blow_falls_on() {
        let mut fighter = knight();
        for (reach, targets) in [
            (Reach::Melee, "1"),
            (Reach::Ranged, "1"),
            (Reach::Magic, "6"),
        ] {
            fighter.reach = reach;
            assert_eq!(told(&fighter, "Targets"), targets);
            assert!(!Language::Ukrainian.reach_short(reach).is_empty());
        }
    }

    #[test]
    fn its_title_says_what_else_it_is_and_how_it_fares() {
        let mut fighter = knight();
        let title = |fighter: &Fighter, health: u32| {
            [Language::English, Language::Ukrainian]
                .map(|language| title(&about(fighter, health), language))
        };
        assert_eq!(title(&fighter, 40), ["", ""]);
        fighter.leads = true;
        assert_eq!(title(&fighter, 40), ["Hero", "Герой"]);
        assert_eq!(title(&fighter, 0)[1], "Герой · Загинув");
        fighter.fled = true;
        assert_eq!(title(&fighter, 40)[0], "Hero · Left the battle");
        let dragon = Fighter::of(&DRAGON, 1, Side::Enemy, Cell::FRONT_MIDDLE, 40);
        assert_eq!(title(&dragon, 40)[0], "Large creature");
    }

    #[test]
    fn it_notes_all_a_fighter_may_do_and_there_is_room_for_it() {
        let mut fighter = knight();
        assert_eq!(notes(&fighter, "", Language::English).len(), 0);
        fighter.affliction = Some(poison());
        fighter.drain = Some(Drain {
            percent: 50,
            shared: true,
        });
        fighter.aid = Some(Aid::Protect(Threat::Of(Source::Fire)));
        let told = notes(&fighter, "Poison 2", Language::English);
        assert_eq!(told.len(), MOST_NOTES);
        let of = |name: &str| {
            let note = told.iter().find(|(note, _)| *note == name);
            note.map(|(_, told)| told.as_str()).unwrap()
        };
        assert_eq!(of(NOW), "Poison 2");
        assert!(of(AFFLICTS).contains("6") && of(AFFLICTS).contains("93%"));
        assert!(of(HELPS).contains("Fire"));
    }

    #[test]
    fn a_text_is_broken_between_words() {
        // Every letter one wide.
        let lines =
            |text, width, most| broken(text, width, most, |line| line.chars().count() as f32);
        assert_eq!(lines("", 10.0, 3), Vec::<String>::new());
        assert_eq!(lines("one two three", 7.0, 3), ["one two", "three"]);
        assert_eq!(lines("one two three", 6.9, 3), ["one", "two", "three"]);
        // A word too long stands alone; what is over stays in the last line.
        assert_eq!(lines("a loooooong b", 4.0, 3), ["a", "loooooong", "b"]);
        assert_eq!(lines("one two three", 3.0, 2), ["one", "two three"]);
    }

    #[test]
    fn what_is_told_of_every_unit_is_in_both_languages() {
        for kind in &data::get().units {
            for text in [kind.strike, kind.about].into_iter().flatten() {
                assert!(is_translated(text), "{}: {text}", kind.key);
            }
        }
    }

    #[test]
    fn its_parts_lie_on_the_scroll_one_under_another() {
        // Its rod, its vines and the torn foot are left clear.
        const CLEAR: Rect = Rect::new(130.0, 80.0, 860.0, 790.0);
        const RIGHT: f32 = CLEAR.x + CLEAR.w;
        const FOOT: f32 = CLEAR.y + CLEAR.h;
        const {
            assert!(LEFT[0] >= CLEAR.x && LEFT[0] + LEFT[1] * SPARE < CAPTION);
            assert!(FACE.y + FACE.h < NAME[0] && NAME[0] + NAME[1] <= TITLE[0] + 4.0);
            assert!(TITLE[0] + TITLE[1] <= ABOUT[0]);
            assert!(ABOUT[0] + ABOUT_LINES as f32 * ABOUT[1] <= FOOT);
            assert!(FACE.x + FACE.w < CAPTION);
            assert!(CAPTION < TOLD[0] && TOLD[0] + TOLD[1] <= RIGHT);
            assert!(CAPTION < NOTE[0]);
            assert!(NOTE[0] + NOTE[1] * SPARE <= RIGHT);
            // (Few fighters do more than two things that take two lines each.)
            assert!(NOTES[0] + 6.0 * NOTES[1] + 2.0 * NOTES[2] <= FOOT);
            // The lowest window is 1080 reference pixels high.
            assert!(gothic::SCROLL[1] <= 1080.0);
        }
        assert!(row_top(0) >= CLEAR.y);
        assert!(row_top(FIRST_ROWS - 1) + ROW[0] < row_top(FIRST_ROWS));
        assert!(row_top(ROWS.len() - 1) + ROW[0] < NOTES[0]);
    }
}
