//! The squad screen: a figure's squad over the dimmed map, laid out as the battle screen
//! shows the player's side: the back line on the left, the front line on the right,
//! lanes top to bottom. A click on a fighter picks it up and a click on another place
//! puts it there, whoever stood there taking its old place (a large creature moves its
//! whole lane, see [`Squad::swap`]); a click on the same fighter, or off the grids, puts
//! it back down. Each card shows the fighter's level and how full its experience bar is
//! (see [`super::experience`]). The skills the leader has learned are listed under its
//! leadership (see [`super::skills`]).
//!
//! In the capital or a city of the player's (its hero standing on its tile) the screen
//! shows the garrison on the left and the squad on the right, and fighters move between
//! them the same way (see [`squad::transfer`]): the leader stays with its squad, the
//! squad takes no more than its leadership and the garrison no more than its places; a
//! refused move says why in the hint. In a city, what its level gives shows over the
//! garrison, and "Upgrade" under it raises the level for the gold it costs (see
//! [`super::economy::City`]). In the capital "Buildings" stands there instead and opens
//! its buildings (see [`super::buildings_view`]).
//!
//! The capital's screen also opens with nobody standing there ("Capital" on the map):
//! the garrison on the left, and an empty hero's card on the right instead of a squad.
//! In the capital a click on an empty place (of the garrison, or of the squad of the
//! hero standing there) or on the empty hero's card opens the hiring window (see
//! [`super::hire_view`]).
//!
//! UI coordinates are 1920x1080 reference pixels on the centered canvas (see
//! [`widgets::canvas_origin`]).

use super::battle_view::draw_frame;
use super::experience::{self, Rank};
use super::figure::{Figure, FigureKind};
use super::hire::{NO_LEADERSHIP, NO_PLACE};
use super::skill_view::known_skills;
use super::squad::{self, Cell, Garrison, Grid, LANES, Line, Member, Squad, SquadError};
use crate::engine::render::ui_renderer::{
    LabelId, SpriteMaterial, TextAlign, TextStyle, TextureSetId, UiFrame, UiRenderer,
};
use crate::engine::ui::geometry::Rect;
use crate::engine::ui::hit::{Hit, HitShape, HitTarget, topmost_hit};
use crate::game::locale::Language;
use crate::game::menus::widgets::{
    self, FULL_UV, STONE_BUTTON_GAP, STONE_BUTTON_SIZE, StoneButton, UiKit, canvas_origin,
    canvas_scaled, palette, push_flat, push_image,
};

/// Places in a grid. Pointer ids from `base`: the squad's places (in [`Cell::all`]
/// order), the garrison's, then "Close", "Upgrade", "Buildings", the empty hero's card
/// and "Equipment".
const PLACES: usize = 2 * LANES;
const CLOSE: usize = 2 * PLACES;
const UPGRADE: usize = CLOSE + 1;
const BUILDINGS: usize = UPGRADE + 1;
const HERO: usize = BUILDINGS + 1;
const GEAR: usize = HERO + 1;
/// How many pointer ids the screen takes from its base.
pub const IDS: usize = GEAR + 1;

const TITLE: &str = "SQUAD";
const CAPITAL_TITLE: &str = "CAPITAL";
const CITY_TITLE: &str = "CITY";
const UPGRADE_TEXT: &str = "Upgrade";
const BUILDINGS_TEXT: &str = "Buildings";
const TOP_LEVEL: &str = "The city is at its highest level";
const LINE_NAMES: [&str; 2] = ["Back line", "Front line"];
const HINT: &str = "Click a fighter, then the place to move it to";
const HINT_PICKED: &str = "Click the place to move it to";
/// In the capital, where an empty place hires.
const CAPITAL_HINT: &str = "Click a fighter to move it, or an empty place to hire one";
const LEADER_STAYS: &str = "The hero stays with the squad";
/// Over the right side of a capital nobody stands in, and on its empty hero's card.
const NO_HERO: &str = "No hero in the capital";
const HIRE_HERO: &str = "Hire a hero";
const CLOSE_TEXT: &str = "Close";
/// The hint of a squad or garrison a spy scouted: only to look at.
const WATCHING_HINT: &str = "What your spy saw";
const GEAR_TEXT: &str = "Equipment";

// Reference layout, centered on x = 960.
const CENTER_X: f32 = 960.0;
/// With the garrison shown: the middles of its grid and of the squad's.
const GARRISON_X: f32 = 690.0;
const SQUAD_X: f32 = 1230.0;
/// Top, height and text size of the title, the leader's line and the lines' names.
const TITLE_ROW: [f32; 3] = [92.0, 64.0, 46.0];
const LEADER_ROW: [f32; 3] = [160.0, 36.0, 26.0];
/// The leader's skills, under its line.
const SKILLS_ROW: [f32; 3] = [198.0, 26.0, 17.0];
const LINE_ROW: [f32; 3] = [234.0, 30.0, 20.0];
/// A card (a portrait's shape, 7:8), the gaps between the lines and between lanes, and
/// the grid's top.
const CARD: [f32; 2] = [168.0, 192.0];
const CARD_GAP: [f32; 2] = [16.0, 14.0];
const GRID_TOP: f32 = 274.0;
/// The band at a card's bottom: its height, the name's and the health's text sizes.
const BAND: f32 = 50.0;
const NAME_SIZE: f32 = 16.0;
const HEALTH_SIZE: f32 = 15.0;
/// The band at a card's top: its height, the level's text size, and the experience bar
/// along its bottom edge with its colors.
const RANK_BAND: f32 = 24.0;
const RANK_SIZE: f32 = 13.0;
const RANK_BAR: f32 = 3.0;
const RANK_FILL: [u8; 4] = [222, 168, 76, 255];
const RANK_EMPTY: [u8; 4] = [44, 33, 20, 255];
const HINT_ROW: [f32; 3] = [896.0, 30.0, 20.0];
const CLOSE_TOP: f32 = 950.0;
/// The price of the next level, under "Upgrade".
const PRICE_ROW: [f32; 3] = [1020.0, 28.0, 18.0];

const CARD_FILL: [u8; 4] = [16, 13, 11, 235];
const CARD_EMPTY: [u8; 4] = [10, 8, 7, 170];
const CARD_EMPTY_BORDER: [u8; 4] = [60, 45, 27, 255];
const CARD_HOVER_BORDER: [u8; 4] = [190, 140, 86, 255];
const NO_PORTRAIT: [u8; 4] = [44, 36, 30, 255];
/// The hint when a move is refused.
const REFUSED: [u8; 4] = [226, 120, 96, 255];

/// What the world screen has to act on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SquadEvent {
    Close,
    /// Raise the city a level.
    Upgrade,
    /// Open the capital's buildings.
    Buildings,
    /// Hire a fighter into this empty place of the capital's garrison or of the squad of
    /// the hero standing there.
    Hire(Grid, Cell),
    /// Hire a hero into the capital nobody stands in.
    HireHero,
    /// Open the hero's equipment.
    Gear,
}

/// Where the garrison beside the squad stands, and what the screen tells of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    /// The capital, whose fighters regain this share of their health (percent) each
    /// turn.
    Capital { heal: u32 },
    /// A city of the player's: its level, the gold it brings each turn, the share its
    /// fighters heal each turn and the armor its defenders gain; the next level's price
    /// (`None` at the highest) and whether the treasury holds it.
    City {
        level: u32,
        gold: u32,
        heal: u32,
        guard: u32,
        price: Option<u32>,
        affordable: bool,
    },
}

/// Who stands in a place, as the screen tells fighters apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Who {
    Leader,
    Unit(Grid, usize),
}

pub struct SquadView {
    open: bool,
    /// The figure whose squad is shown (an index into the world screen's figures); with
    /// none, the capital's garrison shows alone.
    figure: Option<usize>,
    /// The garrison shown beside the squad: the capital's or a city's.
    keep: Option<Keep>,
    /// The place of the fighter picked up, if one is.
    picked: Option<(Grid, Cell)>,
    /// Why the last move was refused (an English text), until the next click.
    refused: Option<&'static str>,
    /// Someone else's squad or garrison a spy scouted: shown, never changed (only
    /// "Close" answers).
    watching: bool,
    base: usize,
    language: Language,
    title: LabelId,
    capital_title: LabelId,
    city_title: LabelId,
    leader: LabelId,
    skills: LabelId,
    /// Over the garrison: its places taken and open, then what the keep gives.
    garrison_name: LabelId,
    perks: LabelId,
    price: LabelId,
    /// On the empty hero's card.
    hire_hero: LabelId,
    /// The lines' names over each grid: the squad's, then the garrison's.
    lines: [[LabelId; 2]; 2],
    hint: LabelId,
    /// A name, a health and a level label per place of each grid (the squad's places in
    /// [`Cell::all`] order, then the garrison's); a large creature uses its front
    /// place's.
    names: [LabelId; 2 * PLACES],
    healths: [LabelId; 2 * PLACES],
    ranks: [LabelId; 2 * PLACES],
    /// Texts the labels show now, in the order: leader, hint, skills, the garrison's
    /// line, its perks, the price, names, healths, levels.
    shown: Vec<String>,
    close: StoneButton,
    upgrade: StoneButton,
    buildings: StoneButton,
    gear: StoneButton,
    scale: f32,
    origin: [f32; 2],
    viewport: [f32; 2],
}

impl SquadView {
    /// Pointer ids run from `base` (see [`Self::hit_test`]).
    pub fn new(renderer: &mut UiRenderer, language: Language, base: usize) -> Self {
        let centered = TextStyle::CENTERED;
        let bold = TextStyle {
            bold: true,
            align: TextAlign::Center,
        };
        let close = StoneButton::new(renderer, CLOSE_TEXT, true);
        close.relabel(renderer, language);
        let upgrade = StoneButton::new(renderer, UPGRADE_TEXT, false);
        upgrade.relabel(renderer, language);
        let buildings = StoneButton::new(renderer, BUILDINGS_TEXT, true);
        buildings.relabel(renderer, language);
        let gear = StoneButton::new(renderer, GEAR_TEXT, true);
        gear.relabel(renderer, language);
        let mut line_names =
            || LINE_NAMES.map(|name| renderer.create_label(language.tr(name), centered));
        let lines = [line_names(), line_names()];
        Self {
            open: false,
            figure: None,
            keep: None,
            picked: None,
            refused: None,
            watching: false,
            base,
            language,
            title: renderer.create_label(language.tr(TITLE), bold),
            capital_title: renderer.create_label(language.tr(CAPITAL_TITLE), bold),
            city_title: renderer.create_label(language.tr(CITY_TITLE), bold),
            leader: renderer.create_label("", centered),
            skills: renderer.create_label("", centered),
            garrison_name: renderer.create_label("", centered),
            perks: renderer.create_label("", centered),
            price: renderer.create_label("", centered),
            hire_hero: renderer.create_label(language.tr(HIRE_HERO), bold),
            lines,
            hint: renderer.create_label("", centered),
            names: [(); 2 * PLACES].map(|_| renderer.create_label("", bold)),
            healths: [(); 2 * PLACES].map(|_| renderer.create_label("", centered)),
            ranks: [(); 2 * PLACES].map(|_| renderer.create_label("", centered)),
            shown: vec![String::new(); 6 + 6 * PLACES],
            close,
            upgrade,
            buildings,
            gear,
            scale: 1.0,
            origin: [0.0; 2],
            viewport: [0.0; 2],
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// The figure whose squad is open, if one is.
    pub fn figure(&self) -> Option<usize> {
        self.figure.filter(|_| self.open)
    }

    /// Opens `figure`'s squad, beside the garrison of `keep` if it stands in one, or
    /// with no figure the capital's garrison alone (`keep` is then the capital's). Lay
    /// the screen out again after it (a city's screen has "Upgrade", the capital's
    /// "Buildings").
    pub fn open(&mut self, figure: Option<usize>, keep: Option<Keep>) {
        self.open = true;
        self.watching = false;
        self.figure = figure;
        self.set_keep(keep);
        self.picked = None;
        self.refused = None;
        self.close.reset_animation();
        self.upgrade.reset_animation();
        self.buildings.reset_animation();
        self.gear.reset_animation();
    }

    /// Opens, only to look at, the squad of someone else's `figure` or (with none) the
    /// garrison of `keep`, as a spy scouted it: no moves, no hiring, no upgrade, no
    /// equipment. Lay the screen out again after it.
    pub fn open_watched(&mut self, figure: Option<usize>, keep: Option<Keep>) {
        self.open(figure, keep);
        self.watching = true;
        self.upgrade.enabled = false;
    }

    /// Whether the squad or garrison shown is only to look at (see
    /// [`Self::open_watched`]).
    pub fn is_watching(&self) -> bool {
        self.open && self.watching
    }

    /// What the keep shown gives now (its level and the treasury change).
    pub fn set_keep(&mut self, keep: Option<Keep>) {
        self.keep = keep;
        self.upgrade.enabled = matches!(
            keep,
            Some(Keep::City {
                affordable: true,
                price: Some(_),
                ..
            })
        );
    }

    fn in_city(&self) -> bool {
        matches!(self.keep, Some(Keep::City { .. }))
    }

    fn in_capital(&self) -> bool {
        matches!(self.keep, Some(Keep::Capital { .. }))
    }

    pub fn close(&mut self) {
        self.open = false;
        self.watching = false;
        self.figure = None;
        self.picked = None;
        self.refused = None;
    }

    pub fn layout(&mut self, scale: f32, viewport: [f32; 2], kit: &UiKit) {
        self.scale = scale;
        self.viewport = viewport;
        self.origin = canvas_origin(scale, viewport);
        let [w, h] = STONE_BUTTON_SIZE;
        // In a city "Upgrade" stands under the garrison, in the capital "Buildings", and
        // "Close" under the squad, beside "Equipment" when a hero is shown.
        let squad_x = if self.keep.is_some() {
            SQUAD_X
        } else {
            CENTER_X
        };
        // What a spy saw has only "Close", under it in the middle.
        let close_x = if self.watching {
            CENTER_X
        } else if self.figure.is_some() {
            squad_x + (w + STONE_BUTTON_GAP) / 2.0
        } else {
            squad_x
        };
        let rect = self.at(close_x - w / 2.0, CLOSE_TOP, w, h);
        self.close.place(rect, &kit.button);
        let rect = self.at(close_x - w - STONE_BUTTON_GAP - w / 2.0, CLOSE_TOP, w, h);
        self.gear.place(rect, &kit.button);
        let rect = self.at(GARRISON_X - w / 2.0, CLOSE_TOP, w, h);
        self.upgrade.place(rect, &kit.button);
        self.buildings.place(rect, &kit.button);
    }

    /// The squad's places (when shown), the garrison's (when shown), then "Close" and,
    /// in a city, "Upgrade" or, in the capital, "Buildings" (and the empty hero's card
    /// when nobody stands there), from the id base given to [`Self::new`].
    pub fn hit_test(&self, x: f32, y: f32, kit: &UiKit) -> Hit {
        let close = self.close.hit_target(self.base + CLOSE, &kit.button);
        if self.watching {
            return topmost_hit([close], x, y);
        }
        let cells = self.grids().into_iter().flat_map(|grid| {
            Cell::all().map(|cell| HitTarget {
                id: self.base + place_id(grid, cell),
                shape: HitShape::Rectangle(self.card_rect(grid, cell)),
                interactive: true,
            })
        });
        let upgrade = self
            .in_city()
            .then(|| self.upgrade.hit_target(self.base + UPGRADE, &kit.button));
        let buildings = self.in_capital().then(|| {
            self.buildings
                .hit_target(self.base + BUILDINGS, &kit.button)
        });
        let hero = self.hero_wanted().then(|| HitTarget {
            id: self.base + HERO,
            shape: HitShape::Rectangle(self.hero_rect()),
            interactive: true,
        });
        let gear = self
            .figure
            .is_some()
            .then(|| self.gear.hit_target(self.base + GEAR, &kit.button));
        topmost_hit(
            cells
                .chain([close])
                .chain(upgrade)
                .chain(buildings)
                .chain(hero)
                .chain(gear),
            x,
            y,
        )
    }

    /// The capital with nobody standing in it: its screen offers a hero.
    fn hero_wanted(&self) -> bool {
        self.in_capital() && self.figure.is_none() && !self.watching
    }

    /// A click on `id` (from [`Self::hit_test`]), `None` for a click off the grids;
    /// `squad` is the figure's when one is shown, `garrison` the keep's when it shows.
    pub fn click(
        &mut self,
        id: Option<usize>,
        squad: Option<&mut Squad>,
        garrison: Option<&mut Garrison>,
    ) -> Option<SquadEvent> {
        self.refused = None;
        let Some(local) = id.and_then(|id| id.checked_sub(self.base)) else {
            self.picked = None;
            return None;
        };
        if local == CLOSE {
            return Some(SquadEvent::Close);
        }
        if self.watching {
            return None;
        }
        if local == UPGRADE {
            self.picked = None;
            return (self.in_city() && self.upgrade.enabled).then_some(SquadEvent::Upgrade);
        }
        if local == BUILDINGS {
            self.picked = None;
            return self.in_capital().then_some(SquadEvent::Buildings);
        }
        if local == HERO {
            self.picked = None;
            return self.hero_wanted().then_some(SquadEvent::HireHero);
        }
        if local == GEAR {
            self.picked = None;
            return self.figure.is_some().then_some(SquadEvent::Gear);
        }
        let (grid, cell) = place_of(local)?;
        let garrison = garrison.filter(|_| self.keep.is_some());
        let shown = match grid {
            Grid::Squad => squad.is_some(),
            Grid::Garrison => garrison.is_some(),
        };
        if !shown {
            return None;
        }
        let at =
            |squad: Option<&Squad>, garrison: Option<&Garrison>, grid: Grid, cell: Cell| match grid
            {
                Grid::Squad => squad?.at(cell).map(|member| match member {
                    Member::Leader => Who::Leader,
                    Member::Unit(index) => Who::Unit(Grid::Squad, index),
                }),
                Grid::Garrison => garrison?
                    .at(cell)
                    .map(|index| Who::Unit(Grid::Garrison, index)),
            };
        let there = at(squad.as_deref(), garrison.as_deref(), grid, cell);
        match self.picked.take() {
            // An empty place of the capital hires.
            None if there.is_none() && self.in_capital() => {
                return Some(SquadEvent::Hire(grid, cell));
            }
            None => {
                if there.is_some() {
                    self.picked = Some((grid, cell));
                }
            }
            // The same fighter again (a large one has two places): put it down.
            Some((from_grid, from))
                if from_grid == grid
                    && at(squad.as_deref(), garrison.as_deref(), grid, from) == there => {}
            Some(from) => {
                let moved = match (squad, garrison) {
                    (Some(squad), Some(garrison)) => {
                        squad::transfer(squad, garrison, from, (grid, cell))
                    }
                    (Some(squad), None) => Ok(squad.swap(from.1, cell)),
                    // The capital's garrison alone: its fighters trade places.
                    (None, Some(garrison)) => Ok(garrison.swap(from.1, cell)),
                    (None, None) => Ok(false),
                };
                match moved {
                    Ok(true) => tracing::info!(
                        from = ?from.0,
                        from_cell = %from.1.name(),
                        to = ?grid,
                        to_cell = %cell.name(),
                        "fighter moved"
                    ),
                    Ok(false) => {}
                    Err(SquadError::LeaderStays) => self.refused = Some(LEADER_STAYS),
                    Err(SquadError::Leadership { .. }) => self.refused = Some(NO_LEADERSHIP),
                    Err(SquadError::Places { .. }) => self.refused = Some(NO_PLACE),
                    Err(error) => tracing::warn!("a move failed: {error}"),
                }
            }
        }
        None
    }

    pub fn animate(&mut self, hovered: Option<usize>, pressed: Option<usize>, dt: f32) {
        let close = Some(self.base + CLOSE);
        self.close.animate(hovered == close, pressed == close, dt);
        let upgrade = Some(self.base + UPGRADE);
        self.upgrade
            .animate(hovered == upgrade, pressed == upgrade, dt);
        let buildings = Some(self.base + BUILDINGS);
        self.buildings
            .animate(hovered == buildings, pressed == buildings, dt);
        let gear = Some(self.base + GEAR);
        self.gear.animate(hovered == gear, pressed == gear, dt);
    }

    /// Draws the squad of `figure` over the map, beside `garrison` when it shows (with
    /// no figure, the capital's garrison alone); `hovered` is the pointer's id.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        renderer: &mut UiRenderer,
        frame: &mut UiFrame,
        kit: &UiKit,
        figure: Option<&Figure>,
        garrison: Option<&Garrison>,
        portraits: &[(&'static FigureKind, TextureSetId)],
        hovered: Option<usize>,
    ) {
        let garrison = garrison.filter(|_| self.keep.is_some());
        let scale = self.scale;
        let language = self.language;
        push_flat(
            &mut frame.group_sprites,
            kit,
            Rect::new(0.0, 0.0, self.viewport[0], self.viewport[1]),
            palette::OVERLAY,
        );

        // Texts: set again only when they change.
        let leader = figure.map_or_else(
            || language.tr(NO_HERO).to_owned(),
            |figure| {
                format!(
                    "{} · {}",
                    language.tr(figure.kind().name),
                    language.leadership(figure.squad.used(), figure.squad.leadership())
                )
            },
        );
        let hint = language.tr(match (self.refused, self.picked) {
            _ if self.watching => WATCHING_HINT,
            (Some(refused), _) => refused,
            (None, Some(_)) => HINT_PICKED,
            (None, None) if self.in_capital() => CAPITAL_HINT,
            (None, None) => HINT,
        });
        let skills = figure.map_or(String::new(), |figure| {
            known_skills(&figure.skills, language)
        });
        let places = garrison.map_or(String::new(), |garrison| {
            language.garrison(garrison.used(), garrison.places())
        });
        let (perks, price) = match self.keep {
            Some(Keep::Capital { heal }) => (language.city_perks(None, 0, heal, 0), String::new()),
            Some(Keep::City {
                level,
                gold,
                heal,
                guard,
                price,
                ..
            }) => (
                language.city_perks(Some(level), gold, heal, guard),
                price.map_or_else(
                    || language.tr(TOP_LEVEL).to_owned(),
                    |price| language.upgrade_price(level + 1, price),
                ),
            ),
            None => (String::new(), String::new()),
        };
        let mut texts = vec![leader, hint.to_owned(), skills, places, perks, price];
        let mut names = vec![String::new(); 2 * PLACES];
        let mut healths = vec![String::new(); 2 * PLACES];
        let mut ranks = vec![String::new(); 2 * PLACES];
        for grid in self.grids() {
            for cell in Cell::all() {
                let Some(card) = card_at(figure, garrison, grid, cell) else {
                    continue;
                };
                if card.shown_from(cell) {
                    let index = place_id(grid, cell);
                    names[index] = language.tr(card.kind.name).to_owned();
                    healths[index] = format!("{} / {}", card.health, card.max_health);
                    ranks[index] = language.rank(
                        card.rank.level,
                        card.rank.experience,
                        experience::needed(card.kind, card.rank.level),
                    );
                }
            }
        }
        texts.extend(names);
        texts.extend(healths);
        texts.extend(ranks);
        let labels = [
            self.leader,
            self.hint,
            self.skills,
            self.garrison_name,
            self.perks,
            self.price,
        ]
        .into_iter()
        .chain(self.names)
        .chain(self.healths)
        .chain(self.ranks);
        for ((label, text), shown) in labels.zip(&texts).zip(&mut self.shown) {
            if text != shown {
                renderer.set_label_text(label, text);
                shown.clone_from(text);
            }
        }

        let text_size = |size: f32| (size * scale).round();
        let row = |[top, h, _]: [f32; 3]| self.at(CENTER_X - 600.0, top, 1200.0, h);
        // A row over one grid (as wide as the gap to the other allows).
        let over = |grid: Grid, [top, h, _]: [f32; 3]| {
            if self.keep.is_some() {
                let middle = self.grid_x(grid);
                self.at(middle - 270.0, top, 540.0, h)
            } else {
                row([top, h, 0.0])
            }
        };
        let title = match self.keep {
            Some(Keep::Capital { .. }) => self.capital_title,
            Some(Keep::City { .. }) => self.city_title,
            None => self.title,
        };
        widgets::push_label(
            frame,
            title,
            row(TITLE_ROW),
            text_size(TITLE_ROW[2]),
            palette::TEXT,
            true,
        );
        // A garrison a spy saw stands alone: no word of a hero.
        if figure.is_some() || !self.watching {
            widgets::push_label(
                frame,
                self.leader,
                over(Grid::Squad, LEADER_ROW),
                text_size(LEADER_ROW[2]),
                palette::HEADING,
                true,
            );
        }
        if figure.is_some_and(|figure| !figure.skills.is_empty()) {
            let skills_row = if self.keep.is_some() {
                // Wider than the grid: the list may be long.
                let [top, h, _] = SKILLS_ROW;
                self.at(SQUAD_X - 340.0, top, 680.0, h)
            } else {
                row(SKILLS_ROW)
            };
            widgets::push_label(
                frame,
                self.skills,
                skills_row,
                text_size(SKILLS_ROW[2]),
                palette::TEXT,
                true,
            );
        }
        if self.keep.is_some() {
            widgets::push_label(
                frame,
                self.garrison_name,
                over(Grid::Garrison, LEADER_ROW),
                text_size(LEADER_ROW[2]),
                palette::HEADING,
                true,
            );
            widgets::push_label(
                frame,
                self.perks,
                over(Grid::Garrison, SKILLS_ROW),
                text_size(SKILLS_ROW[2]),
                palette::TEXT,
                true,
            );
        }
        for grid in self.grids() {
            for (line, label) in [Line::Back, Line::Front]
                .into_iter()
                .zip(self.lines[grid_slot(grid)])
            {
                let card = self.card_rect(grid, Cell { line, lane: 0 });
                let [top, h, size] = LINE_ROW;
                let y = self.at(0.0, top, 0.0, h);
                let rect = Rect::new(card.x - 40.0 * scale, y.y, card.w + 80.0 * scale, y.h);
                widgets::push_label(frame, label, rect, text_size(size), palette::TEXT, true);
            }
        }

        let hovered_place = hovered
            .and_then(|id| id.checked_sub(self.base))
            .and_then(place_of);
        let who = |(grid, cell): (Grid, Cell)| who_at(figure, garrison, grid, cell);
        let hovered_who = hovered_place.and_then(who);
        let picked_who = self.picked.and_then(who);
        for grid in self.grids() {
            for cell in Cell::all() {
                let Some(card) = card_at(figure, garrison, grid, cell) else {
                    // An empty place lights up where a click does something: to put
                    // a fighter down, or in the capital to hire one.
                    let lit = !self.watching && (self.picked.is_some() || self.in_capital());
                    let border = if lit && hovered_place == Some((grid, cell)) {
                        CARD_HOVER_BORDER
                    } else {
                        CARD_EMPTY_BORDER
                    };
                    let rect = self.card_rect(grid, cell);
                    draw_frame(frame, kit, rect, scale, border, CARD_EMPTY);
                    continue;
                };
                if !card.shown_from(cell) {
                    continue;
                }
                let rect = self.member_rect(grid, card.large, cell);
                let border = if picked_who == Some(card.who) {
                    palette::HEADING
                } else if hovered_who == Some(card.who) {
                    CARD_HOVER_BORDER
                } else {
                    palette::ROW_LINE
                };
                draw_frame(frame, kit, rect, scale, border, CARD_FILL);
                self.draw_card(frame, kit, rect, place_id(grid, cell), &card, portraits);
            }
        }
        if self.hero_wanted() {
            let rect = self.hero_rect();
            let border = if hovered == Some(self.base + HERO) {
                CARD_HOVER_BORDER
            } else {
                CARD_EMPTY_BORDER
            };
            draw_frame(frame, kit, rect, scale, border, CARD_EMPTY);
            widgets::push_label(
                frame,
                self.hire_hero,
                rect,
                text_size(NAME_SIZE),
                palette::HEADING,
                true,
            );
        }

        widgets::push_label(
            frame,
            self.hint,
            row(HINT_ROW),
            text_size(HINT_ROW[2]),
            if self.refused.is_some() {
                REFUSED
            } else {
                palette::TEXT_DISABLED
            },
            true,
        );
        self.close.draw(frame, &kit.button, scale);
        if self.watching {
            return;
        }
        if self.in_city() {
            self.upgrade.draw(frame, &kit.button, scale);
            widgets::push_label(
                frame,
                self.price,
                over(Grid::Garrison, PRICE_ROW),
                text_size(PRICE_ROW[2]),
                palette::TEXT,
                true,
            );
        }
        if self.in_capital() {
            self.buildings.draw(frame, &kit.button, scale);
        }
        if self.figure.is_some() {
            self.gear.draw(frame, &kit.button, scale);
        }
    }

    /// A fighter's portrait (its shape kept, centered in a large creature's wide card),
    /// the band with its level and experience bar at the top, and the band with its name
    /// and health at the bottom; `index` is its place's label index.
    fn draw_card(
        &self,
        frame: &mut UiFrame,
        kit: &UiKit,
        rect: Rect,
        index: usize,
        card: &Card,
        portraits: &[(&'static FigureKind, TextureSetId)],
    ) {
        let kind = card.kind;
        let scale = self.scale;
        let inset = (3.0 * scale).round();
        let inner = Rect::new(
            rect.x + inset,
            rect.y + inset,
            rect.w - 2.0 * inset,
            rect.h - 2.0 * inset,
        );
        let width = (inner.h * CARD[0] / CARD[1]).min(inner.w).round();
        let picture = Rect::new(
            (inner.x + (inner.w - width) / 2.0).round(),
            inner.y,
            width,
            inner.h,
        );
        let portrait = portraits
            .iter()
            .find(|(known, _)| std::ptr::eq(*known, kind))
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
        let band = (BAND * scale).round();
        let band_rect = Rect::new(inner.x, inner.y + inner.h - band, inner.w, band);
        push_flat(&mut frame.group_sprites, kit, band_rect, [0, 0, 0, 180]);
        let half = (band / 2.0).round();
        widgets::push_label(
            frame,
            self.names[index],
            Rect::new(
                band_rect.x,
                band_rect.y + (2.0 * scale).round(),
                band_rect.w,
                half,
            ),
            (NAME_SIZE * scale).round(),
            if card.who == Who::Leader {
                palette::HEADING
            } else {
                palette::TEXT
            },
            true,
        );
        widgets::push_label(
            frame,
            self.healths[index],
            Rect::new(band_rect.x, band_rect.y + half, band_rect.w, band - half),
            (HEALTH_SIZE * scale).round(),
            palette::TEXT,
            true,
        );

        let rank_band = (RANK_BAND * scale).round();
        let rank_rect = Rect::new(inner.x, inner.y, inner.w, rank_band);
        push_flat(&mut frame.group_sprites, kit, rank_rect, [0, 0, 0, 170]);
        let bar = (RANK_BAR * scale).round().max(1.0);
        let bar_rect = Rect::new(inner.x, inner.y + rank_band - bar, inner.w, bar);
        push_flat(&mut frame.group_sprites, kit, bar_rect, RANK_EMPTY);
        let needed = experience::needed(kind, card.rank.level);
        let share = (card.rank.experience as f32 / needed as f32).clamp(0.0, 1.0);
        push_flat(
            &mut frame.group_sprites,
            kit,
            Rect::new(bar_rect.x, bar_rect.y, (bar_rect.w * share).round(), bar),
            RANK_FILL,
        );
        widgets::push_label(
            frame,
            self.ranks[index],
            Rect::new(rank_rect.x, rank_rect.y, rank_rect.w, rank_band - bar),
            (RANK_SIZE * scale).round(),
            palette::TEXT,
            true,
        );
    }

    /// The grids shown: the squad's (when a figure's is), and the garrison's with it.
    fn grids(&self) -> Vec<Grid> {
        let squad = self.figure.map(|_| Grid::Squad);
        let garrison = self.keep.map(|_| Grid::Garrison);
        squad.into_iter().chain(garrison).collect()
    }

    /// The empty hero's card of a capital nobody stands in: where the squad's middle
    /// lane would be, centered.
    fn hero_rect(&self) -> Rect {
        let [w, h] = CARD;
        self.at(SQUAD_X - w / 2.0, GRID_TOP + h + CARD_GAP[1], w, h)
    }

    /// The middle of `grid` (reference x).
    fn grid_x(&self, grid: Grid) -> f32 {
        match (self.keep.is_some(), grid) {
            (false, _) => CENTER_X,
            // A garrison a spy saw stands alone, in the middle.
            (true, Grid::Garrison) if self.watching && self.figure.is_none() => CENTER_X,
            (true, Grid::Squad) => SQUAD_X,
            (true, Grid::Garrison) => GARRISON_X,
        }
    }

    /// The card of one place of `grid` (the back line on the left).
    fn card_rect(&self, grid: Grid, cell: Cell) -> Rect {
        let [w, h] = CARD;
        let [line_gap, lane_gap] = CARD_GAP;
        let left = self.grid_x(grid) - w - line_gap / 2.0;
        let x = match cell.line {
            Line::Back => left,
            Line::Front => left + w + line_gap,
        };
        let y = GRID_TOP + cell.lane as f32 * (h + lane_gap);
        self.at(x, y, w, h)
    }

    /// A fighter's card: its place's, or its whole lane's for a large creature.
    fn member_rect(&self, grid: Grid, large: bool, cell: Cell) -> Rect {
        if !large {
            return self.card_rect(grid, cell);
        }
        let back = self.card_rect(
            grid,
            Cell {
                line: Line::Back,
                lane: cell.lane,
            },
        );
        let front = self.card_rect(
            grid,
            Cell {
                line: Line::Front,
                lane: cell.lane,
            },
        );
        Rect::new(back.x, back.y, front.x + front.w - back.x, back.h)
    }

    fn at(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        canvas_scaled(self.scale, self.origin, x, y, w, h)
    }
}

/// A place's pointer id (from the base) and label index.
fn place_id(grid: Grid, cell: Cell) -> usize {
    grid_slot(grid) * PLACES + cell.index()
}

/// The place a pointer id (from the base) stands for, if it is one.
fn place_of(local: usize) -> Option<(Grid, Cell)> {
    let grid = match local / PLACES {
        0 => Grid::Squad,
        1 => Grid::Garrison,
        _ => return None,
    };
    Some((grid, *Cell::all().get(local % PLACES)?))
}

fn grid_slot(grid: Grid) -> usize {
    match grid {
        Grid::Squad => 0,
        Grid::Garrison => 1,
    }
}

/// Whoever stands in a place, as its card shows it.
struct Card {
    who: Who,
    large: bool,
    kind: &'static FigureKind,
    health: u32,
    max_health: u32,
    rank: Rank,
}

impl Card {
    /// Whether `cell` is where its card is drawn from: its own place, or the front one
    /// of a large creature's lane.
    fn shown_from(&self, cell: Cell) -> bool {
        !self.large || cell.line == Line::Front
    }
}

/// Who stands in `cell` of `grid`: `figure`'s squad, or the capital's `garrison`.
fn who_at(
    figure: Option<&Figure>,
    garrison: Option<&Garrison>,
    grid: Grid,
    cell: Cell,
) -> Option<Who> {
    match grid {
        Grid::Squad => figure?.squad.at(cell).map(|member| match member {
            Member::Leader => Who::Leader,
            Member::Unit(index) => Who::Unit(Grid::Squad, index),
        }),
        Grid::Garrison => garrison?
            .at(cell)
            .map(|index| Who::Unit(Grid::Garrison, index)),
    }
}

/// The card of whoever stands in `cell` of `grid`.
fn card_at(
    figure: Option<&Figure>,
    garrison: Option<&Garrison>,
    grid: Grid,
    cell: Cell,
) -> Option<Card> {
    let who = who_at(figure, garrison, grid, cell)?;
    let unit = match who {
        Who::Leader => {
            let figure = figure?;
            return Some(Card {
                who,
                large: figure.squad.is_large(Member::Leader),
                kind: figure.kind(),
                health: figure.health,
                max_health: figure.max_health(),
                rank: figure.rank,
            });
        }
        Who::Unit(Grid::Squad, index) => figure?.squad.units().get(index)?,
        Who::Unit(Grid::Garrison, index) => garrison?.units().get(index)?,
    };
    Some(Card {
        who,
        large: unit.kind.large,
        kind: unit.kind,
        health: unit.health,
        max_health: unit.max_health(),
        rank: unit.rank,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_are_translated() {
        for text in [
            TITLE,
            CAPITAL_TITLE,
            CITY_TITLE,
            UPGRADE_TEXT,
            BUILDINGS_TEXT,
            TOP_LEVEL,
            HINT,
            HINT_PICKED,
            CAPITAL_HINT,
            LEADER_STAYS,
            NO_HERO,
            HIRE_HERO,
            CLOSE_TEXT,
            GEAR_TEXT,
            WATCHING_HINT,
        ]
        .into_iter()
        .chain(LINE_NAMES)
        {
            assert!(crate::game::locale::is_translated(text), "{text}");
        }
    }

    #[test]
    fn the_grid_fits_between_the_titles_and_the_hint() {
        const BOTTOM: f32 = GRID_TOP + LANES as f32 * (CARD[1] + CARD_GAP[1]) - CARD_GAP[1];
        const {
            assert!(GRID_TOP > LINE_ROW[0] + LINE_ROW[1]);
            assert!(BOTTOM < HINT_ROW[0]);
            assert!(HINT_ROW[0] + HINT_ROW[1] < CLOSE_TOP);
            assert!(CLOSE_TOP + STONE_BUTTON_SIZE[1] <= PRICE_ROW[0]);
            assert!(PRICE_ROW[0] + PRICE_ROW[1] <= 1080.0);
        }
    }

    #[test]
    fn the_garrison_and_the_squad_stand_apart_on_the_screen() {
        // Half a grid, and the room the lines' names take past it.
        const HALF: f32 = CARD[0] + CARD_GAP[0] / 2.0 + 40.0;
        const {
            assert!(GARRISON_X - HALF > 0.0);
            assert!(GARRISON_X + HALF < SQUAD_X - HALF);
            assert!(SQUAD_X + HALF < 1920.0);
        }
    }

    #[test]
    fn pointer_ids_name_each_place_of_each_grid_once() {
        for grid in [Grid::Squad, Grid::Garrison] {
            for cell in Cell::all() {
                assert_eq!(place_of(place_id(grid, cell)), Some((grid, cell)));
            }
        }
        for id in CLOSE..IDS {
            assert_eq!(place_of(id), None);
        }
    }
}
