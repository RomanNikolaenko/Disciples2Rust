//! Load screen: the saved games, newest first, each a wide plain button naming the save,
//! its day and how long ago it was made (see [`crate::game::save`]); a Back to Menu
//! button where the Credits screen has its own.
//!
//! Only the newest [`MAX_ROWS`] saves are listed; older ones stay on disk.

use std::path::{Path, PathBuf};

use super::widgets::{self, FULL_UV, FlatButton, UiKit, canvas_origin, canvas_scaled, palette};
use crate::engine::render::ui_renderer::{LabelId, SpriteMaterial, TextStyle, UiFrame, UiRenderer};
use crate::engine::ui::geometry::Rect;
use crate::engine::ui::hit::{Hit, topmost_hit};
use crate::game::locale::Language;
use crate::game::save::{self, SaveEntry};

/// Saves listed at most.
pub const MAX_ROWS: usize = 8;

// Reference layout (1920x1080), centered on x = 960, like the Credits screen.
const CENTER_X: f32 = 960.0;
const TITLE_Y: f32 = 66.0;
const TITLE_SIZE: [f32; 2] = [800.0, 64.0];
const TITLE_TEXT_SIZE: f32 = 46.0;
const DIVIDER: [f32; 3] = [140.0, 300.0, 22.0]; // y, width, height
const ROWS_TOP: f32 = 196.0;
const ROW_SIZE: [f32; 2] = [760.0, 56.0];
const ROW_GAP: f32 = 14.0;
const ROW_TEXT_SIZE: f32 = 22.0;
const EMPTY_TEXT_SIZE: f32 = 26.0;
/// Back button: left edge and vertical center (as on the Credits screen).
const BACK_BUTTON: [f32; 2] = [230.0, 986.0];

const TITLE: &str = "LOAD GAME";
const EMPTY: &str = "No saved games";
const BACK_TEXT: &str = "Back to Menu";
const BACK_ID: usize = 0;
/// Row `i` has id `ROW_BASE + i`.
const ROW_BASE: usize = 1;

/// What a click on the screen asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadChoice {
    Back,
    Load(PathBuf),
}

pub struct LoadScreen {
    title: LabelId,
    empty: LabelId,
    /// One per listed save, the first [`Self::entries`]`.len()` in use.
    rows: Vec<FlatButton>,
    entries: Vec<SaveEntry>,
    back: FlatButton,
    language: Language,
    /// The rows' texts are out of date (new list or language).
    stale: bool,
    scale: f32,
    title_rect: Rect,
    divider: Rect,
    empty_rect: Rect,
}

impl LoadScreen {
    pub fn new(renderer: &mut UiRenderer) -> Self {
        let rows = (0..MAX_ROWS)
            .map(|_| {
                let mut row = FlatButton::new(renderer);
                row.size = ROW_SIZE;
                row.text_size = ROW_TEXT_SIZE;
                row
            })
            .collect();
        let mut back = FlatButton::new(renderer);
        back.enabled = true;
        let empty = Rect::new(0.0, 0.0, 0.0, 0.0);
        Self {
            title: renderer.create_label(TITLE, TextStyle::CENTERED),
            empty: renderer.create_label(EMPTY, TextStyle::CENTERED),
            rows,
            entries: Vec::new(),
            back,
            language: Language::English,
            stale: true,
            scale: 1.0,
            title_rect: empty,
            divider: empty,
            empty_rect: empty,
        }
    }

    /// Lists the saves in `dir` afresh (none without one).
    pub fn open(&mut self, dir: Option<&Path>) {
        self.entries = dir.map(save::list).unwrap_or_default();
        self.entries.truncate(MAX_ROWS);
        for (index, row) in self.rows.iter_mut().enumerate() {
            row.enabled = index < self.entries.len();
            row.reset_animation();
        }
        self.back.reset_animation();
        self.stale = true;
    }

    /// Shows the fixed texts in `language`; the rows follow on the next build.
    pub fn relabel(&mut self, renderer: &mut UiRenderer, language: Language) {
        renderer.set_label_text(self.title, language.tr(TITLE));
        renderer.set_label_text(self.empty, language.tr(EMPTY));
        self.back.set_text(renderer, language.tr(BACK_TEXT));
        self.language = language;
        self.stale = true;
    }

    pub fn layout(&mut self, scale: f32, viewport: [f32; 2]) {
        self.scale = scale;
        let origin = canvas_origin(scale, viewport);
        let at = |x, y, w, h| canvas_scaled(scale, origin, x, y, w, h);
        let [w, h] = TITLE_SIZE;
        self.title_rect = at(CENTER_X - w / 2.0, TITLE_Y, w, h);
        let [y, w, h] = DIVIDER;
        self.divider = at(CENTER_X - w / 2.0, y, w, h);
        let [w, h] = ROW_SIZE;
        for (index, row) in self.rows.iter_mut().enumerate() {
            let y = ROWS_TOP + index as f32 * (h + ROW_GAP);
            row.place(at(CENTER_X - w / 2.0, y, w, h));
        }
        self.empty_rect = at(CENTER_X - w / 2.0, ROWS_TOP, w, h);
        let [x, center_y] = BACK_BUTTON;
        let [w, h] = self.back.size;
        self.back.place(at(x, center_y - h / 2.0, w, h));
    }

    pub fn hit_test(&self, x: f32, y: f32) -> Hit {
        let rows = self
            .rows
            .iter()
            .take(self.entries.len())
            .enumerate()
            .map(|(index, row)| row.hit_target(ROW_BASE + index));
        topmost_hit(rows.chain([self.back.hit_target(BACK_ID)]), x, y)
    }

    pub fn click(&self, id: usize) -> Option<LoadChoice> {
        if id == BACK_ID {
            return Some(LoadChoice::Back);
        }
        let entry = self.entries.get(id.checked_sub(ROW_BASE)?)?;
        Some(LoadChoice::Load(entry.path.clone()))
    }

    /// Keyboard focus stops: the saves from the top, then Back.
    pub fn focus_stops(&self) -> Vec<usize> {
        (0..self.entries.len())
            .map(|index| ROW_BASE + index)
            .chain([BACK_ID])
            .collect()
    }

    pub fn animate(&mut self, hovered: Option<usize>, pressed: Option<usize>, dt: f32) {
        for (index, row) in self.rows.iter_mut().enumerate() {
            let id = Some(ROW_BASE + index);
            row.animate(hovered == id, pressed == id, dt);
        }
        self.back
            .animate(hovered == Some(BACK_ID), pressed == Some(BACK_ID), dt);
    }

    pub fn build(&mut self, frame: &mut UiFrame, renderer: &mut UiRenderer, kit: &UiKit) {
        if self.stale {
            self.stale = false;
            let now = save::now();
            for (row, entry) in self.rows.iter().zip(&self.entries) {
                row.set_text(renderer, &row_text(self.language, entry, now));
            }
        }
        let scale = self.scale;
        widgets::push_label(
            frame,
            self.title,
            self.title_rect,
            (TITLE_TEXT_SIZE * scale).round(),
            palette::TEXT,
            false,
        );
        widgets::push_image(
            &mut frame.group_sprites,
            kit.ornament_divider,
            self.divider,
            FULL_UV,
            SpriteMaterial::PLAIN,
        );
        if self.entries.is_empty() {
            widgets::push_label(
                frame,
                self.empty,
                self.empty_rect,
                (EMPTY_TEXT_SIZE * scale).round(),
                palette::TEXT,
                false,
            );
        }
        for row in self.rows.iter().take(self.entries.len()) {
            row.draw(frame, kit, scale);
        }
        self.back.draw(frame, kit, scale);
    }
}

/// "Save 3 · Day 5 · 12 min ago".
fn row_text(language: Language, entry: &SaveEntry, now: u64) -> String {
    format!(
        "{} · {} · {}",
        language.save_name(entry.number),
        language.day(entry.day),
        language.ago(now.saturating_sub(entry.saved_at))
    )
}

#[cfg(test)]
mod tests {
    use super::super::widgets::FLAT_BUTTON_SIZE;
    use super::*;

    #[test]
    fn texts_are_translated() {
        for text in [TITLE, EMPTY, BACK_TEXT] {
            assert!(crate::game::locale::is_translated(text), "{text}");
        }
    }

    #[test]
    fn every_row_fits_above_the_back_button() {
        let bottom = ROWS_TOP + MAX_ROWS as f32 * (ROW_SIZE[1] + ROW_GAP) - ROW_GAP;
        let back_top = BACK_BUTTON[1] - FLAT_BUTTON_SIZE[1] / 2.0;
        assert!(bottom < back_top, "rows end at {bottom}");
    }

    #[test]
    fn a_row_names_the_save_its_day_and_age() {
        let entry = SaveEntry {
            path: PathBuf::from("save-3.toml"),
            number: Some(3),
            day: 5,
            saved_at: 1_000,
        };
        assert_eq!(
            row_text(Language::Ukrainian, &entry, 1_000 + 12 * 60),
            "Збереження 3 · День 5 · 12 хв тому"
        );
        let auto = SaveEntry {
            number: None,
            ..entry
        };
        // A clock set back since does not underflow.
        assert_eq!(
            row_text(Language::English, &auto, 10),
            "Autosave · Day 5 · just now"
        );
    }
}
