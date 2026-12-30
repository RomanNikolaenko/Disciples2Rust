//! The window about a newer version of the game: it opens by itself over the main menu once
//! the [`Updater`] knows of one, and shows the download and the installing too. What it
//! offers and when follows Gallean's `UpdatePromptViewModel` (see `licenses/GALLEAN.md`).
//!
//! "Update" downloads and installs the version, after which the game restarts; a build that
//! cannot install it, or could not, offers "Download" instead, which opens the release's
//! page in the browser, as "Changelog" does. "Later" closes the window until the game is
//! started again. A download can be canceled; while the files are replaced the window stays.

use super::widgets::{DIALOG_CANCEL, DIALOG_CONFIRM, Dialog, UiKit, palette, push_flat};
use super::widgets::{HOVER_IN, HOVER_OUT, push_label_to};
use crate::engine::animation::{Easing, Tween};
use crate::engine::render::ui_renderer::{LabelId, TextFont, TextStyle, UiFrame, UiRenderer};
use crate::engine::ui::geometry::Rect;
use crate::engine::ui::hit::{Hit, HitShape, HitTarget, topmost_hit};
use crate::game::locale::Language;
use crate::game::update::{UpdateState, Updater, Version, open_release_page};

const TITLE: &str = "Update available";
const CHANGELOG: &str = "Changelog";
/// The link's id among the window's, after its buttons'.
const LINK: usize = 2;
/// What the window has under its message, reference pixels from there down (top, height): a
/// second line of it or the bar, then the link; and all of it.
const DETAIL: [f32; 2] = [0.0, 30.0];
const BAR: [f32; 2] = [14.0, 6.0];
const LINK_LINE: [f32; 2] = [42.0, 30.0];
const ROOM: f32 = 70.0;
const TEXT_SIZE: f32 = 22.0;
const LINK_SIZE: f32 = 19.0;
const BAR_WIDTH: f32 = 520.0;
/// The share of the bar that runs to and fro while the files are replaced, and the seconds
/// there and back.
const RUNS: f32 = 0.28;
const RUN_TIME: f32 = 2.4;

pub struct UpdatePrompt {
    dialog: Dialog,
    detail: LabelId,
    link: LabelId,
    link_hover: Tween,
    /// Where the link's text is.
    link_rect: Rect,
    open: bool,
    /// Seconds it has been open.
    time: f32,
    scale: f32,
}

/// What the window says and offers in a state of the updater.
#[derive(Debug, PartialEq)]
struct Offer {
    message: String,
    detail: String,
    buttons: [&'static str; 2],
    enabled: [bool; 2],
    /// How full the bar is; `None`: there is none.
    bar: Option<Bar>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Bar {
    Filled(f32),
    /// Nobody knows how long it takes.
    Running,
}

/// `None`: there is nothing to say, and no window.
fn offer(state: &UpdateState, language: Language) -> Option<Offer> {
    let version = version_of(state)?;
    let busy = |message, enabled, bar| Offer {
        message,
        detail: String::new(),
        buttons: ["Update", "Cancel"],
        enabled: [false, enabled],
        bar: Some(bar),
    };
    Some(match state {
        UpdateState::Idle => return None,
        UpdateState::Available { installable, .. } => Offer {
            message: language.new_version(version),
            detail: language.playing_version(Version::current()),
            buttons: [if *installable { "Update" } else { "Download" }, "Later"],
            enabled: [true; 2],
            bar: None,
        },
        UpdateState::Downloading { progress, .. } => {
            let progress = progress.clamp(0.0, 1.0);
            let message = language.downloading_version(version, (progress * 100.0) as u32);
            busy(message, true, Bar::Filled(progress))
        }
        UpdateState::Installing { .. } | UpdateState::Installed { .. } => {
            busy(language.installing_version(version), false, Bar::Running)
        }
        UpdateState::Failed { .. } => Offer {
            message: language.update_failed(version),
            detail: language.tr("Download it from the game's page.").to_owned(),
            buttons: ["Download", "Later"],
            enabled: [true; 2],
            bar: None,
        },
    })
}

fn version_of(state: &UpdateState) -> Option<Version> {
    match state {
        UpdateState::Idle => None,
        UpdateState::Available { release, .. } => Some(release.version),
        UpdateState::Downloading { version, .. }
        | UpdateState::Installing { version }
        | UpdateState::Installed { version }
        | UpdateState::Failed { version } => Some(*version),
    }
}

impl UpdatePrompt {
    pub fn new(renderer: &mut UiRenderer) -> Self {
        let mut dialog = Dialog::new(renderer, TITLE, ["Update", "Later"]);
        dialog.room = ROOM;
        Self {
            dialog,
            detail: renderer.create_label("", TextStyle::CENTERED),
            link: renderer.create_label(CHANGELOG, TextStyle::CENTERED),
            link_hover: Tween::new(0.0),
            link_rect: Rect::new(0.0, 0.0, 0.0, 0.0),
            open: false,
            time: 0.0,
            scale: 1.0,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn layout(&mut self, scale: f32, viewport: [f32; 2], kit: &UiKit) {
        self.scale = scale;
        self.dialog.layout(scale, viewport, kit);
    }

    pub fn relabel(&self, renderer: &mut UiRenderer, language: Language) {
        self.dialog.relabel(renderer, language);
        renderer.set_label_text(self.link, language.tr(CHANGELOG));
    }

    /// Opens or closes as `state` has it; it opens only if it `may` (nothing else is in the
    /// way). True if it did either.
    pub fn follow(&mut self, state: &UpdateState, may: bool) -> bool {
        let offer = offer(state, Language::English);
        for (index, enabled) in offer.iter().flat_map(|offer| offer.enabled).enumerate() {
            self.dialog.set_enabled(index, enabled);
        }
        let open = offer.is_some() && (self.open || may);
        if open == self.open {
            return false;
        }
        self.open = open;
        if open {
            self.time = 0.0;
            self.link_hover.set(0.0);
            self.dialog.show();
        }
        true
    }

    /// The window's part `id` was clicked.
    pub fn click(&self, id: usize, updater: &Updater) {
        let state = updater.state();
        let Some(version) = version_of(&state) else {
            return;
        };
        match (id, &state) {
            (DIALOG_CONFIRM, UpdateState::Available { installable, .. }) if *installable => {
                tracing::info!(%version, "update confirmed");
                updater.install();
            }
            (DIALOG_CONFIRM, UpdateState::Available { .. } | UpdateState::Failed { .. }) => {
                open_release_page(version);
                updater.dismiss();
            }
            (DIALOG_CANCEL, _) => updater.dismiss(),
            (LINK, _) => open_release_page(version),
            _ => {}
        }
    }

    /// What the keyboard can focus, in visual order.
    pub fn focus_stops(&self, base_id: usize) -> Vec<usize> {
        [LINK, DIALOG_CONFIRM, DIALOG_CANCEL]
            .into_iter()
            .filter(|&id| id == LINK || self.dialog.is_enabled(id))
            .map(|id| base_id + id)
            .collect()
    }

    /// What has the focus unless the player moves it: the first button there is to press.
    pub fn first_focus(&self, base_id: usize) -> Option<usize> {
        [DIALOG_CONFIRM, DIALOG_CANCEL]
            .into_iter()
            .find(|&id| self.dialog.is_enabled(id))
            .map(|id| base_id + id)
    }

    pub fn hit_test(&self, x: f32, y: f32, kit: &UiKit, base_id: usize) -> Hit {
        let link = HitTarget {
            id: base_id + LINK,
            shape: HitShape::Rectangle(self.link_rect),
            interactive: true,
        };
        match topmost_hit([link], x, y) {
            Hit::Nothing => self.dialog.hit_test(x, y, kit, base_id),
            hit => hit,
        }
    }

    pub fn animate(
        &mut self,
        hovered: Option<usize>,
        pressed: Option<usize>,
        base_id: usize,
        dt: f32,
    ) {
        self.time += dt;
        self.dialog.animate(hovered, pressed, base_id, dt);
        let (target, seconds) = if hovered == Some(base_id + LINK) {
            (1.0, HOVER_IN)
        } else {
            (0.0, HOVER_OUT)
        };
        self.link_hover
            .animate_to(target, seconds, Easing::EaseOutCubic);
        self.link_hover.update(dt);
    }

    pub fn draw(
        &mut self,
        frame: &mut UiFrame,
        renderer: &mut UiRenderer,
        kit: &UiKit,
        state: &UpdateState,
        language: Language,
    ) {
        let Some(offer) = offer(state, language) else {
            return;
        };
        for (index, text) in offer.buttons.into_iter().enumerate() {
            self.dialog.set_button(renderer, index, text, language);
        }
        self.dialog.set_message(renderer, &offer.message);
        renderer.set_label_text(self.detail, &offer.detail);
        self.dialog.draw(frame, kit);

        let scale = self.scale;
        let room = self.dialog.room_rect();
        let line = |[top, height]: [f32; 2]| {
            let [top, height] = [top, height].map(|side| (side * scale).round());
            Rect::new(room.x, room.y + top, room.w, height)
        };
        let labels = &mut frame.popup_labels;
        let size = (TEXT_SIZE * scale).round();
        push_label_to(
            labels,
            self.detail,
            line(DETAIL),
            size,
            palette::TEXT,
            false,
        );

        // The link is as wide as its text, with a line under it that comes with the pointer.
        let size = (LINK_SIZE * scale).round();
        let text = language.tr(CHANGELOG);
        let width = renderer
            .text_width(TextFont::Sans, text, false, size)
            .ceil();
        let whole = line(LINK_LINE);
        self.link_rect = Rect::new(
            (whole.x + (whole.w - width) / 2.0).round(),
            whole.y,
            width,
            whole.h,
        );
        push_label_to(labels, self.link, whole, size, palette::HEADING, false);
        let thick = scale.round().max(1.0);
        let mut color = palette::HEADING;
        color[3] = (90.0 + 165.0 * self.link_hover.value()).round() as u8;
        let under = Rect::new(
            self.link_rect.x,
            (whole.y + (whole.h + size) / 2.0 + thick).round(),
            width,
            thick,
        );
        push_flat(&mut frame.popup_sprites, kit, under, color);

        if let Some(bar) = offer.bar {
            let whole = line(BAR);
            let width = (BAR_WIDTH * scale).round();
            let track = Rect::new(
                (whole.x + (whole.w - width) / 2.0).round(),
                whole.y,
                width,
                whole.h,
            );
            push_flat(&mut frame.popup_sprites, kit, track, palette::SEGMENT_OFF);
            let filled = bar_rect(track, bar, self.time);
            push_flat(&mut frame.popup_sprites, kit, filled, palette::SLIDER_FILL);
        }
    }
}

/// The bright part of the bar on `track`, `time` seconds after the window opened.
fn bar_rect(track: Rect, bar: Bar, time: f32) -> Rect {
    match bar {
        Bar::Filled(share) => Rect {
            w: (track.w * share).round(),
            ..track
        },
        Bar::Running => {
            let at = 0.5 - 0.5 * (time / RUN_TIME * std::f32::consts::TAU).cos();
            let width = (track.w * RUNS).round();
            Rect {
                x: track.x + ((track.w - width) * at).round(),
                w: width,
                ..track
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::locale::is_translated;
    use crate::game::update::Release;

    fn states() -> [UpdateState; 6] {
        let version = Version::parse("9.8.7").unwrap();
        let available = |installable| UpdateState::Available {
            release: Release::of(version),
            installable,
        };
        [
            available(true),
            available(false),
            UpdateState::Downloading {
                version,
                progress: 0.439,
            },
            UpdateState::Installing { version },
            UpdateState::Installed { version },
            UpdateState::Failed { version },
        ]
    }

    #[test]
    fn it_offers_what_can_be_done() {
        let told = states().map(|state| {
            let offer = offer(&state, Language::Ukrainian).unwrap();
            (offer.message, offer.buttons, offer.enabled, offer.bar)
        });
        let new = "Доступна нова версія 9.8.7.".to_owned();
        let installing = "Встановлення версії 9.8.7…".to_owned();
        assert_eq!(
            told,
            [
                (new.clone(), ["Update", "Later"], [true, true], None),
                (new, ["Download", "Later"], [true, true], None),
                (
                    "Завантаження версії 9.8.7: 43%".to_owned(),
                    ["Update", "Cancel"],
                    [false, true],
                    Some(Bar::Filled(0.439))
                ),
                (
                    installing.clone(),
                    ["Update", "Cancel"],
                    [false, false],
                    Some(Bar::Running)
                ),
                (
                    installing,
                    ["Update", "Cancel"],
                    [false, false],
                    Some(Bar::Running)
                ),
                (
                    "Версію 9.8.7 не вдалося встановити автоматично.".to_owned(),
                    ["Download", "Later"],
                    [true, true],
                    None
                ),
            ]
        );
        assert_eq!(offer(&UpdateState::Idle, Language::English), None);
    }

    #[test]
    fn its_buttons_and_texts_are_translated() {
        for state in states() {
            for text in offer(&state, Language::English).unwrap().buttons {
                assert!(is_translated(text), "{text}");
            }
        }
        for text in [TITLE, CHANGELOG, "Download it from the game's page."] {
            assert!(is_translated(text), "{text}");
        }
    }

    #[test]
    fn it_can_be_closed_whenever_its_second_button_can_be_pressed() {
        for state in states() {
            let offer = offer(&state, Language::English).unwrap();
            assert_eq!(offer.enabled[DIALOG_CANCEL], Updater::can_dismiss(&state));
        }
    }

    #[test]
    fn the_bar_stays_on_its_track() {
        let track = Rect::new(100.0, 20.0, 500.0, 6.0);
        assert_eq!(bar_rect(track, Bar::Filled(0.0), 3.0).w, 0.0);
        assert_eq!(bar_rect(track, Bar::Filled(1.0), 3.0), track);
        for step in 0..100 {
            let run = bar_rect(track, Bar::Running, step as f32 * 0.07);
            assert!(run.x >= track.x && run.x + run.w <= track.x + track.w);
        }
        assert_eq!(bar_rect(track, Bar::Running, 0.0).x, track.x);
        let there = bar_rect(track, Bar::Running, RUN_TIME / 2.0);
        assert_eq!(there.x + there.w, track.x + track.w);
    }
}
