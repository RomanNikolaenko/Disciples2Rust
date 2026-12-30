//! Menu controller: the Main, Load, Settings and Credits screens over a shared
//! background.
//!
//! Layout is authored for a 1920x1080 reference and scaled uniformly with the surface
//! (`min(width / 1920, height / 1080)`), so menus keep their proportions at any
//! resolution and DPI. All runtime geometry is in physical pixels.
//!
//! Art comes from `assets/ui/` (see [`UiKit`]); missing or broken files are logged and
//! replaced by flat colors. Button art contract:
//! - `button_base.webp`: 1410x342 RGBA, straight alpha. Its alpha is also the hit shape,
//!   so the transparent gaps between the end ornaments never take hover or clicks.
//!   9-slice borders: 240 texels left/right (ornaments + frame), 40 top/bottom.
//! - `button_glow_mask.webp`: same size, grayscale, linear; its solid part marks the
//!   crystals, which light up on hover. The light stays inside them (no halo).
//!
//! The background is the painting `menu_background.webp`, animated by [`MenuBackground`].
//! The panel shade, slider knob, ornaments and brush underline are placeholders from
//! `examples/generate_placeholder_assets.rs`.
//!
//! Screens switch through [`ScreenFlow`]: the whole group fades out, the screen changes,
//! then it fades back in. Load, Settings and Credits darken the background with an
//! overlay that fades with the group. "Load game" is enabled while there are saves.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Instant;

use super::background::MenuBackground;
use super::credits_screen::CreditsScreen;
use super::load_screen::{LoadChoice, LoadScreen};
use super::screen_flow::{FlowEvent, ScreenFlow, Transition};
use super::settings_screen::{SettingsEvent, SettingsScreen, WHEEL_LINE};
use super::widgets::{
    self, DIALOG_CANCEL, DIALOG_CONFIRM, Dialog, FULL_UV, FlatButton, REFERENCE_SIZE,
    STONE_BUTTON_GAP, STONE_BUTTON_SIZE, StoneButton, UiKit, game_image_material, palette, scaled,
    ui_scale,
};
use crate::engine::render::Gpu;
use crate::engine::render::ui_renderer::{
    LabelId, SpriteMaterial, TextStyle, TextureSetId, UiFrame, UiRenderer,
};
use crate::engine::ui::geometry::Rect;
use crate::engine::ui::hit::{Hit, topmost_hit};
use crate::engine::ui::pointer::{PointerPosition, PointerRouter};
use crate::game::locale::Language;
use crate::game::save;
use crate::game::settings::{DisplayInfo, Settings};
use crate::game::update::{UpdateState, Updater};
use crate::game::world::data;

const MENU_LEFT: f32 = 110.0;
/// Top of the main column, so that the column is centered vertically.
const MENU_TOP: f32 = (REFERENCE_SIZE[1] - column_height()) / 2.0;
/// The main buttons have the stone button's default size and gap.
const BUTTON_SIZE: [f32; 2] = STONE_BUTTON_SIZE;
const BUTTON_PITCH: f32 = BUTTON_SIZE[1] + STONE_BUTTON_GAP;
/// Extra space before buttons that start a new section (e.g. Exit).
const SECTION_GAP: f32 = 28.0;
const PANEL_WIDTH: f32 = 780.0;
/// Shown while a game opens (a few seconds the window cannot answer), on the middle of
/// the screen: its height and text size (reference pixels).
const LOADING: &str = "Loading…";
/// What the new game's choice asks.
const NEW_GAME_MESSAGE: &str = "Who plays the Ash Forge?";
const LOADING_HEIGHT: f32 = 64.0;
const LOADING_TEXT_SIZE: f32 = 46.0;
/// Shown right of the panel when a data file has a mistake, above where it is and what
/// is wrong: the plate's gap to the sides, its top (under the FPS counter) and height,
/// and each line's top within it, height and text size (reference pixels).
const DATA_PROBLEM: &str =
    "A data file has a mistake, so the game plays with the numbers it was built with";
const DATA_PROBLEM_MARGIN: f32 = 24.0;
const DATA_PROBLEM_PLATE: [f32; 2] = [72.0, 124.0];
const DATA_PROBLEM_LINES: [[f32; 3]; 3] =
    [[14.0, 32.0, 22.0], [50.0, 30.0, 20.0], [84.0, 26.0, 16.0]];
/// The Update button's gap to the screen's bottom edge and to its right edge (the
/// same), reference pixels.
const UPDATE_MARGIN: f32 = 16.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Screen {
    Main,
    Load,
    Settings,
    Credits,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Command {
    NewGame,
    LoadGame,
    OpenSettings,
    OpenCredits,
    Exit,
}

struct ButtonSpec {
    label: &'static str,
    command: Command,
    enabled: bool,
    starts_section: bool,
}

/// Load game stays disabled until there are saves to load.
const MAIN_BUTTONS: [ButtonSpec; 5] = [
    ButtonSpec {
        label: "New game",
        command: Command::NewGame,
        enabled: true,
        starts_section: false,
    },
    ButtonSpec {
        label: "Load game",
        command: Command::LoadGame,
        enabled: false,
        starts_section: false,
    },
    ButtonSpec {
        label: "Settings",
        command: Command::OpenSettings,
        enabled: true,
        starts_section: false,
    },
    ButtonSpec {
        label: "Credits",
        command: Command::OpenCredits,
        enabled: true,
        starts_section: false,
    },
    ButtonSpec {
        label: "Exit",
        command: Command::Exit,
        enabled: true,
        starts_section: true,
    },
];

/// What the application has to act on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuEvent {
    Exit,
    /// "New game": the menu has faded out; open the world map, for two players at one
    /// computer (`hotseat`) or against the computer.
    NewGame {
        hotseat: bool,
    },
    /// A save was chosen on the Load screen: the menu has faded out; go on with it.
    LoadGame(PathBuf),
    /// An update was installed: start the new version and quit.
    Restart,
    /// The player applied settings: propagate them, and persist them when `save` (a
    /// window change is saved only once the player keeps it).
    SettingsApplied {
        settings: Settings,
        save: bool,
    },
}

/// Hit id of the exit confirmation dialog's base; the buttons add
/// [`DIALOG_CONFIRM`](super::widgets::DIALOG_CONFIRM) / `DIALOG_CANCEL`. Main buttons use
/// ids 0..4, so this stays clear of them.
const EXIT_DIALOG_ID: usize = 100;
/// Hit id of the Update button (right after the main buttons).
const UPDATE_ID: usize = MAIN_BUTTONS.len();
/// Hit id base of the update confirmation's buttons.
const UPDATE_DIALOG_ID: usize = 110;
/// Hit id base of the new game's choice: against the computer, or two players.
const NEW_GAME_DIALOG_ID: usize = 120;

pub struct MainMenu {
    /// Shared with the world map's interface (one upload of the widget art).
    kit: Rc<UiKit>,
    background: MenuBackground,
    panel: TextureSetId,
    /// Same order as [`MAIN_BUTTONS`].
    main_buttons: Vec<StoneButton>,
    settings: SettingsScreen,
    credits: CreditsScreen,
    load: LoadScreen,
    /// Where saves are, if anywhere.
    saves_dir: Option<PathBuf>,
    /// The save chosen to go on with; the fade-out ends in [`MenuEvent::LoadGame`].
    loading: Option<PathBuf>,
    /// "Exit the game?" confirmation; opens instead of quitting right away.
    exit_dialog: Dialog,
    exit_dialog_open: bool,
    updater: Updater,
    /// The updater's state as of this frame.
    update_state: UpdateState,
    /// Bottom-right: lights up when a newer release can be installed.
    update_button: FlatButton,
    /// "Install the update?" confirmation.
    update_dialog: Dialog,
    update_dialog_open: bool,
    /// "New game" asks who plays the rival: the computer or a second player.
    new_game_dialog: Dialog,
    new_game_dialog_open: bool,
    /// The new game chosen is for two players at one computer.
    hotseat: bool,
    /// The restart after an installed update was requested (only once).
    restart_requested: bool,
    flow: ScreenFlow<Screen>,
    router: PointerRouter,
    pointer: PointerPosition,
    /// Keyboard-focused widget (same id space as the hit test); `None` when nothing
    /// is focused. Mouse presses and screen changes move or clear it.
    focus: Option<usize>,
    /// An event produced by input, reported by the next [`MainMenu::update`].
    pending: Option<MenuEvent>,
    viewport: [f32; 2],
    scale: f32,
    /// Language the labels currently show; `None` until the first frame sets them.
    shown_language: Option<Language>,
    /// "New game" was chosen: the fade-out ends in [`MenuEvent::NewGame`], not an exit.
    starting_game: bool,
    /// The fade-out ended in a game opening: "Loading…" shows over the background.
    game_loading: bool,
    loading_label: LabelId,
    /// What is wrong with the data files, if anything (see `game::world::data`).
    data_problem: Option<(&'static str, [LabelId; 3])>,
}

impl MainMenu {
    pub fn new(
        gpu: Gpu<'_>,
        renderer: &mut UiRenderer,
        assets_dir: &Path,
        viewport: [u32; 2],
        settings: Settings,
        display: DisplayInfo,
        updater: Updater,
    ) -> Self {
        let (device, queue) = (gpu.device, gpu.queue);
        let ui_dir = assets_dir.join("ui");
        let kit = Rc::new(UiKit::load(gpu, renderer, &ui_dir));

        let background = MenuBackground::load(gpu, renderer, &ui_dir);
        let panel_image = widgets::load_color(
            &ui_dir.join("menu_panel_shade.webp"),
            [1, 1],
            [0, 0, 0, 190],
        );
        let panel =
            renderer.create_texture_set(device, queue, "menu panel shade", &panel_image, None);

        let main_buttons = MAIN_BUTTONS
            .iter()
            .map(|spec| StoneButton::new(renderer, spec.label, spec.enabled))
            .collect();
        let settings = SettingsScreen::new(renderer, settings, display);
        let credits = CreditsScreen::new(renderer);
        let load = LoadScreen::new(renderer);
        let exit_dialog = Dialog::new(renderer, "Exit the game?", ["Exit", "Cancel"]);
        let update_button = FlatButton::new(renderer);
        let update_dialog = Dialog::new(renderer, "Install the update?", ["Update", "Cancel"]);
        let new_game_dialog = Dialog::new(
            renderer,
            "New game",
            ["Against the computer", "Two players"],
        );
        let update_state = updater.state();
        let loading_label = renderer.create_label(LOADING, TextStyle::CENTERED);
        let data_problem = data::problem().map(|problem| {
            // "items.toml, line 12: unknown field..."; the texts come with the language.
            let labels = [(); 3].map(|_| renderer.create_label("", TextStyle::CENTERED));
            (problem, labels)
        });

        let mut menu = Self {
            kit,
            background,
            panel,
            main_buttons,
            settings,
            credits,
            load,
            saves_dir: save::saves_dir(),
            loading: None,
            exit_dialog,
            exit_dialog_open: false,
            updater,
            update_state,
            update_button,
            update_dialog,
            update_dialog_open: false,
            new_game_dialog,
            new_game_dialog_open: false,
            hotseat: false,
            restart_requested: false,
            flow: ScreenFlow::new(Screen::Main),
            router: PointerRouter::default(),
            pointer: PointerPosition::default(),
            focus: None,
            pending: None,
            viewport: [0.0; 2],
            scale: 1.0,
            shown_language: None,
            starting_game: false,
            game_loading: false,
            loading_label,
            data_problem,
        };
        menu.resize(viewport);
        menu.refresh_saves();
        menu
    }

    /// Enables "Load game" when there is a save to load.
    fn refresh_saves(&mut self) {
        let any = self
            .saves_dir
            .as_deref()
            .is_some_and(|dir| !save::list(dir).is_empty());
        for (spec, button) in MAIN_BUTTONS.iter().zip(&mut self.main_buttons) {
            if spec.command == Command::LoadGame {
                button.enabled = any;
            }
        }
    }

    /// Recomputes all layouts for a new surface size (physical pixels).
    pub fn resize(&mut self, viewport: [u32; 2]) {
        if viewport[0] == 0 || viewport[1] == 0 {
            return;
        }
        self.viewport = [viewport[0] as f32, viewport[1] as f32];
        self.scale = ui_scale(self.viewport);
        let rects = layout_column(
            MAIN_BUTTONS.iter().map(|spec| spec.starts_section),
            self.scale,
        );
        for (button, rect) in self.main_buttons.iter_mut().zip(rects) {
            button.place(rect, &self.kit.button);
        }
        self.settings.layout(self.scale, self.viewport, &self.kit);
        self.credits.layout(self.scale, self.viewport);
        self.load.layout(self.scale, self.viewport);
        self.exit_dialog
            .layout(self.scale, self.viewport, &self.kit);
        self.update_button.place(update_button_rect(
            self.update_button.size,
            self.scale,
            self.viewport,
        ));
        self.update_dialog
            .layout(self.scale, self.viewport, &self.kit);
        self.new_game_dialog
            .layout(self.scale, self.viewport, &self.kit);
        self.refresh_hover();
    }

    pub fn pointer_moved(&mut self, x: f32, y: f32) {
        self.pointer.moved([x, y]);
        if self.flow.current() == Screen::Settings
            && let Some(id) = self.router.captured()
        {
            self.settings.drag(id, x, y);
        }
        self.refresh_hover();
    }

    pub fn pointer_left(&mut self) {
        self.pointer.left();
        self.refresh_hover();
    }

    /// The pointer came back without a move (see [`PointerPosition`]).
    pub fn pointer_entered(&mut self) {
        self.pointer.entered();
        self.refresh_hover();
    }

    /// The window lost focus: drop any press in progress, so a drag does not continue
    /// after Alt+Tab or a release outside the window.
    pub fn focus_lost(&mut self) {
        self.router.reset();
        self.refresh_hover();
    }

    pub fn pointer_pressed(&mut self) {
        // A press proves the pointer is over the window, even after a spurious leave.
        if self.pointer.pressed() {
            self.refresh_hover();
        }
        tracing::debug!(hovered = ?self.router.hovered(), pointer = ?self.pointer.get(), "pointer pressed");
        if !self.flow.is_interactive() {
            return;
        }
        // A mouse press moves the keyboard focus onto the pressed widget; a press on
        // the background clears it.
        self.focus = self.router.hovered();
        self.router.press();
        if self.flow.current() == Screen::Settings
            && let (Some(id), Some([x, y])) = (self.router.captured(), self.pointer.get())
        {
            self.settings.press(id, x, y);
        }
    }

    /// Mouse wheel in notches (positive = away from the player, i.e. scroll up).
    pub fn scroll_lines(&mut self, lines: f32) {
        self.scroll_by(-lines * WHEEL_LINE);
    }

    /// Touchpad scrolling in physical pixels (positive = content moves down).
    pub fn scroll_pixels(&mut self, pixels: f32) {
        if self.scale > 0.0 {
            self.scroll_by(-pixels / self.scale);
        }
    }

    /// Scrolls the Settings list by `delta` reference px.
    fn scroll_by(&mut self, delta: f32) {
        if self.flow.is_interactive() && self.flow.current() == Screen::Settings {
            self.settings.scroll(delta);
            self.refresh_hover();
        }
    }

    pub fn pointer_released(&mut self) {
        let Some(id) = self.router.release() else {
            return;
        };
        if !self.flow.is_interactive() {
            return;
        }
        self.click(id);
        // A transition makes the menu non-interactive: let hover glows fade out.
        self.refresh_hover();
    }

    /// Runs the action of widget `id` (a mouse click or a keyboard activation).
    fn click(&mut self, id: usize) {
        match self.flow.current() {
            Screen::Main => {
                if self.exit_dialog_open {
                    // The dialog is modal: only its buttons answer clicks.
                    match id.checked_sub(EXIT_DIALOG_ID) {
                        Some(DIALOG_CONFIRM) => {
                            self.exit_dialog_open = false;
                            self.focus = None;
                            tracing::info!("exit confirmed");
                            self.flow.request(Transition::Exit);
                        }
                        Some(DIALOG_CANCEL) => {
                            self.exit_dialog_open = false;
                            self.focus = None;
                            tracing::debug!("exit canceled");
                        }
                        _ => {}
                    }
                } else if self.update_dialog_open {
                    match id.checked_sub(UPDATE_DIALOG_ID) {
                        Some(DIALOG_CONFIRM) => {
                            self.update_dialog_open = false;
                            self.focus = None;
                            tracing::info!("update confirmed");
                            self.updater.install();
                        }
                        Some(DIALOG_CANCEL) => {
                            self.update_dialog_open = false;
                            self.focus = None;
                        }
                        _ => {}
                    }
                } else if self.new_game_dialog_open {
                    // Either button starts the game: against the computer, or for two.
                    let hotseat = match id.checked_sub(NEW_GAME_DIALOG_ID) {
                        Some(DIALOG_CONFIRM) => false,
                        Some(DIALOG_CANCEL) => true,
                        _ => return,
                    };
                    self.new_game_dialog_open = false;
                    self.focus = None;
                    self.hotseat = hotseat;
                    self.starting_game = true;
                    tracing::info!(hotseat, "new game chosen");
                    self.flow.request(Transition::Exit);
                } else if id == UPDATE_ID {
                    // Installing asks first; its buttons take the focus.
                    if update_button_text(&self.update_state, Language::English).1 {
                        self.update_dialog_open = true;
                        self.update_dialog.show();
                        self.focus = Some(UPDATE_DIALOG_ID + DIALOG_CONFIRM);
                    }
                } else {
                    match MAIN_BUTTONS.get(id).map(|spec| spec.command) {
                        Some(Command::OpenSettings) => {
                            self.flow.request(Transition::To(Screen::Settings))
                        }
                        Some(Command::OpenCredits) => {
                            self.flow.request(Transition::To(Screen::Credits))
                        }
                        // The exit asks for confirmation first; its buttons take the focus.
                        Some(Command::Exit) => {
                            self.exit_dialog_open = true;
                            self.exit_dialog.show();
                            self.focus = Some(EXIT_DIALOG_ID + DIALOG_CONFIRM);
                            tracing::debug!("exit confirmation requested");
                        }
                        // A new game asks who plays the rival first.
                        Some(Command::NewGame) => {
                            self.new_game_dialog_open = true;
                            self.new_game_dialog.show();
                            self.focus = Some(NEW_GAME_DIALOG_ID + DIALOG_CONFIRM);
                        }
                        Some(Command::LoadGame) => self.flow.request(Transition::To(Screen::Load)),
                        None => {}
                    }
                }
            }
            Screen::Settings => {
                let was_modal = self.settings.modal_open();
                let event = self.settings.click(id);
                self.handle_settings_event(event);
                if self.settings.modal_open() {
                    // A dialog just opened: focus its confirm button.
                    self.focus = self.settings.focus_stops().first().copied();
                } else if was_modal {
                    // The dialog the click went to just closed; its ids are gone.
                    self.focus = None;
                }
            }
            Screen::Credits => {
                if self.credits.click(id) {
                    self.flow.request(Transition::To(Screen::Main));
                }
            }
            Screen::Load => match self.load.click(id) {
                Some(LoadChoice::Back) => self.flow.request(Transition::To(Screen::Main)),
                Some(LoadChoice::Load(path)) => {
                    tracing::info!(path = %path.display(), "loading a saved game");
                    self.loading = Some(path);
                    self.starting_game = true;
                    self.flow.request(Transition::Exit);
                }
                None => {}
            },
        }
    }

    /// Tab / Shift+Tab: moves the keyboard focus to the next (previous) stop,
    /// wrapping around; starting from nothing focuses the first (last) stop.
    pub fn tab_focus(&mut self, backwards: bool) {
        if !self.flow.is_interactive() {
            return;
        }
        let stops = self.focus_stops();
        self.focus = next_focus(&stops, self.focus, backwards);
    }

    /// Enter / Space: activates the focused element like a mouse click on it.
    pub fn activate_focused(&mut self) {
        if !self.flow.is_interactive() {
            return;
        }
        if let Some(id) = self.focus {
            tracing::debug!(id, "keyboard activation");
            self.click(id);
        }
    }

    /// Arrow keys on a focused Settings slider or choice value.
    pub fn adjust_focused(&mut self, delta: isize) {
        if !self.flow.is_interactive() || self.flow.current() != Screen::Settings {
            return;
        }
        if let Some(id) = self.focus {
            self.settings.adjust(id, delta);
        }
    }

    /// Every focusable widget of the current screen, in visual order.
    fn focus_stops(&self) -> Vec<usize> {
        match self.flow.current() {
            Screen::Main => {
                if self.exit_dialog_open {
                    return vec![
                        EXIT_DIALOG_ID + DIALOG_CONFIRM,
                        EXIT_DIALOG_ID + DIALOG_CANCEL,
                    ];
                }
                if self.update_dialog_open {
                    return vec![
                        UPDATE_DIALOG_ID + DIALOG_CONFIRM,
                        UPDATE_DIALOG_ID + DIALOG_CANCEL,
                    ];
                }
                if self.new_game_dialog_open {
                    return vec![
                        NEW_GAME_DIALOG_ID + DIALOG_CONFIRM,
                        NEW_GAME_DIALOG_ID + DIALOG_CANCEL,
                    ];
                }
                let mut stops: Vec<usize> = (0..MAIN_BUTTONS.len())
                    .filter(|&index| self.main_buttons[index].is_interactive())
                    .collect();
                if self.update_button.is_interactive() {
                    stops.push(UPDATE_ID);
                }
                stops
            }
            Screen::Settings => self.settings.focus_stops(),
            Screen::Credits => self.credits.focus_stops(),
            Screen::Load => self.load.focus_stops(),
        }
    }

    /// When an unconfirmed display change reverts by itself, if one is waiting.
    pub fn confirmation_deadline(&self) -> Option<Instant> {
        self.settings.confirmation_deadline()
    }

    /// Reverts an unconfirmed display change whose deadline has passed, also while no
    /// frames are drawn (minimized window).
    pub fn expire_confirmation(&mut self, now: Instant) -> Option<MenuEvent> {
        let event = self.settings.expire_confirmation(now);
        self.handle_settings_event(event);
        self.pending.take()
    }

    /// Settings were changed outside the menu (e.g. the F11 display-mode toggle).
    pub fn set_applied_settings(&mut self, settings: Settings) {
        self.settings.set_applied(settings);
    }

    /// The connected monitors were enumerated again.
    /// The widget art, shared with the world map's interface.
    pub fn kit(&self) -> Rc<UiKit> {
        Rc::clone(&self.kit)
    }

    /// Back from a game: show the main screen again, fading in like at startup.
    pub fn resume(&mut self) {
        self.starting_game = false;
        self.hotseat = false;
        self.new_game_dialog_open = false;
        self.game_loading = false;
        self.loading = None;
        self.refresh_saves();
        self.flow = ScreenFlow::new(Screen::Main);
        self.main_buttons
            .iter_mut()
            .for_each(StoneButton::reset_animation);
        self.update_button.reset_animation();
        self.router.reset();
        self.focus = None;
        self.refresh_hover();
    }

    pub fn set_display_info(&mut self, display: DisplayInfo) {
        self.settings.set_display_info(display);
    }

    /// Escape: leave Settings / Credits for the main screen.
    pub fn back(&mut self) {
        if !self.flow.is_interactive() {
            return;
        }
        match self.flow.current() {
            // The exit dialog closes on Escape; the main screen has nothing to leave.
            Screen::Main => {
                if self.exit_dialog_open || self.update_dialog_open || self.new_game_dialog_open {
                    self.exit_dialog_open = false;
                    self.update_dialog_open = false;
                    self.new_game_dialog_open = false;
                    self.focus = None;
                    self.router.reset();
                    self.refresh_hover();
                }
                return;
            }
            // Settings may close a dialog or ask about unapplied changes instead.
            Screen::Settings => {
                let was_modal = self.settings.modal_open();
                let event = self.settings.back();
                self.handle_settings_event(event);
                if was_modal && !self.settings.modal_open() {
                    // The dialog's button ids are no longer valid stops.
                    self.focus = None;
                }
            }
            Screen::Credits | Screen::Load => self.flow.request(Transition::To(Screen::Main)),
        }
        self.router.reset();
        self.refresh_hover();
    }

    fn handle_settings_event(&mut self, event: Option<SettingsEvent>) {
        match event {
            Some(SettingsEvent::BackToMenu) => self.flow.request(Transition::To(Screen::Main)),
            Some(SettingsEvent::Apply {
                settings,
                save,
                leave,
            }) => {
                self.pending = Some(MenuEvent::SettingsApplied { settings, save });
                if leave {
                    self.flow.request(Transition::To(Screen::Main));
                }
            }
            None => {}
        }
    }

    /// Advances animations by `dt` seconds and reports what the application must do.
    pub fn update(&mut self, dt: f32) -> Option<MenuEvent> {
        self.background.update(dt);
        match self.flow.update(dt) {
            FlowEvent::None => {}
            FlowEvent::ScreenChanged => {
                let screen = self.flow.current();
                tracing::debug!(?screen, "menu screen changed");
                match screen {
                    Screen::Main => {
                        self.main_buttons
                            .iter_mut()
                            .for_each(StoneButton::reset_animation);
                        self.update_button.reset_animation();
                    }
                    Screen::Settings => self.settings.open(),
                    Screen::Credits => self.credits.open(),
                    Screen::Load => self.load.open(self.saves_dir.as_deref()),
                }
                self.router.reset();
                self.focus = None;
                self.refresh_hover();
            }
            FlowEvent::ExitReady => {
                self.game_loading = self.starting_game;
                return Some(match (self.starting_game, self.loading.take()) {
                    (true, Some(path)) => MenuEvent::LoadGame(path),
                    (true, None) => MenuEvent::NewGame {
                        hotseat: self.hotseat,
                    },
                    (false, _) => MenuEvent::Exit,
                });
            }
        }
        if self.flow.current() == Screen::Settings {
            let event = self.settings.update(dt);
            if event.is_some() {
                self.handle_settings_event(event);
            }
            // The list moves under a resting pointer while it scrolls.
            if event.is_some() || self.settings.is_scrolling() {
                self.refresh_hover();
            }
        }

        self.update_state = self.updater.state();
        self.update_button.enabled = update_button_text(&self.update_state, Language::English).1;
        if matches!(self.update_state, UpdateState::Installed { .. }) && !self.restart_requested {
            self.restart_requested = true;
            return Some(MenuEvent::Restart);
        }

        // The focused widget glows like a hovered one.
        let hovered = self.router.hovered().or(self.focus);
        let pressed = self.router.pressed_visual();
        match self.flow.current() {
            Screen::Main => {
                let modal =
                    self.exit_dialog_open || self.update_dialog_open || self.new_game_dialog_open;
                for (index, button) in self.main_buttons.iter_mut().enumerate() {
                    button.animate(
                        !modal && hovered == Some(index),
                        !modal && pressed == Some(index),
                        dt,
                    );
                }
                self.update_button.animate(
                    !modal && hovered == Some(UPDATE_ID),
                    !modal && pressed == Some(UPDATE_ID),
                    dt,
                );
                if self.exit_dialog_open {
                    self.exit_dialog
                        .animate(hovered, pressed, EXIT_DIALOG_ID, dt);
                }
                if self.update_dialog_open {
                    self.update_dialog
                        .animate(hovered, pressed, UPDATE_DIALOG_ID, dt);
                }
                if self.new_game_dialog_open {
                    self.new_game_dialog
                        .animate(hovered, pressed, NEW_GAME_DIALOG_ID, dt);
                }
            }
            Screen::Settings => {
                self.settings
                    .animate(hovered, pressed, self.router.captured(), dt);
            }
            Screen::Credits => self.credits.animate(hovered, pressed, dt),
            Screen::Load => self.load.animate(hovered, pressed, dt),
        }
        self.pending.take()
    }

    /// Appends this frame's sprites and labels. Updates label text that changed (e.g.
    /// slider values), hence the renderer.
    pub fn build_frame(&mut self, renderer: &mut UiRenderer, frame: &mut UiFrame) {
        let language = self.settings.language();
        if self.shown_language != Some(language) {
            self.relabel(renderer, language);
        }
        let [width, height] = self.viewport;
        let full = Rect::new(0.0, 0.0, width, height);
        let calibration = game_image_material(
            &self
                .settings
                .display_preview(self.flow.current() == Screen::Settings),
        );
        self.background
            .draw(&mut frame.background, self.viewport, calibration);
        widgets::push_image(
            &mut frame.background,
            self.panel,
            Rect::new(0.0, 0.0, (PANEL_WIDTH * self.scale).round(), height),
            FULL_UV,
            SpriteMaterial::PLAIN,
        );

        frame.group_opacity = self.flow.opacity();
        match self.flow.current() {
            Screen::Main => {
                for button in &self.main_buttons {
                    button.draw(frame, &self.kit.button, self.scale);
                }
                let (text, _) = update_button_text(&self.update_state, language);
                self.update_button.set_text(renderer, &text);
                self.update_button.draw(frame, &self.kit, self.scale);
                if let Some((_, labels)) = self.data_problem {
                    let margin = (DATA_PROBLEM_MARGIN * self.scale).round();
                    let left = (PANEL_WIDTH * self.scale).round() + margin;
                    let across = (width - margin - left).max(0.0);
                    let [top, h] = DATA_PROBLEM_PLATE.map(|side| (side * self.scale).round());
                    let plate = Rect::new(left, top, across, h);
                    widgets::push_flat(
                        &mut frame.group_sprites,
                        &self.kit,
                        plate,
                        palette::OVERLAY,
                    );
                    for (label, line) in labels.into_iter().zip(DATA_PROBLEM_LINES) {
                        let [y, h, size] = line.map(|side| (side * self.scale).round());
                        let line = Rect::new(left, top + y, across, h);
                        let color = palette::TEXT_PENDING;
                        widgets::push_label(frame, label, line, size, color, false);
                    }
                }
                if self.exit_dialog_open {
                    self.exit_dialog.draw(frame, &self.kit);
                }
                if self.update_dialog_open {
                    if let Some(version) = update_version(&self.update_state) {
                        let message = language.update_message(&version);
                        self.update_dialog.set_message(renderer, &message);
                    }
                    self.update_dialog.draw(frame, &self.kit);
                }
                if self.new_game_dialog_open {
                    self.new_game_dialog
                        .set_message(renderer, language.tr(NEW_GAME_MESSAGE));
                    self.new_game_dialog.draw(frame, &self.kit);
                }
            }
            Screen::Settings => {
                widgets::push_flat(&mut frame.group_sprites, &self.kit, full, palette::OVERLAY);
                self.settings.build(frame, renderer, &self.kit);
            }
            Screen::Credits => {
                widgets::push_flat(&mut frame.group_sprites, &self.kit, full, palette::OVERLAY);
                self.credits.build(frame, &self.kit);
            }
            Screen::Load => {
                widgets::push_flat(&mut frame.group_sprites, &self.kit, full, palette::OVERLAY);
                self.load.build(frame, renderer, &self.kit);
            }
        }
        // Over the faded-out menu, so not in its group.
        if self.game_loading {
            widgets::push_flat(
                &mut frame.overlay_sprites,
                &self.kit,
                full,
                palette::OVERLAY,
            );
            let line = (LOADING_HEIGHT * self.scale).round();
            widgets::push_label_to(
                &mut frame.overlay_labels,
                self.loading_label,
                Rect::new(0.0, ((height - line) / 2.0).round(), width, line),
                (LOADING_TEXT_SIZE * self.scale).round(),
                palette::TEXT,
                false,
            );
        }
    }

    /// Shows every screen's fixed texts in `language` (on start and after the player
    /// applies another Display Language).
    fn relabel(&mut self, renderer: &mut UiRenderer, language: Language) {
        for button in &self.main_buttons {
            button.relabel(renderer, language);
        }
        self.settings.relabel(renderer, language);
        self.credits.relabel(renderer, language);
        self.load.relabel(renderer, language);
        self.exit_dialog.relabel(renderer, language);
        self.update_dialog.relabel(renderer, language);
        self.new_game_dialog.relabel(renderer, language);
        renderer.set_label_text(self.loading_label, language.tr(LOADING));
        if let Some((problem, [title, place, what])) = self.data_problem {
            let (at, wrong) = problem.split_once(": ").unwrap_or((problem, ""));
            renderer.set_label_text(title, language.tr(DATA_PROBLEM));
            renderer.set_label_text(place, at);
            renderer.set_label_text(what, wrong);
        }
        self.shown_language = Some(language);
        tracing::info!(?language, "interface language set");
    }

    fn hit_test(&self, x: f32, y: f32) -> Hit {
        match self.flow.current() {
            Screen::Main => {
                // The exit confirmation is modal: it blocks the buttons behind it.
                if self.exit_dialog_open {
                    return self.exit_dialog.hit_test(x, y, &self.kit, EXIT_DIALOG_ID);
                }
                if self.update_dialog_open {
                    return self
                        .update_dialog
                        .hit_test(x, y, &self.kit, UPDATE_DIALOG_ID);
                }
                if self.new_game_dialog_open {
                    return self
                        .new_game_dialog
                        .hit_test(x, y, &self.kit, NEW_GAME_DIALOG_ID);
                }
                let update = self.update_button.hit_target(UPDATE_ID);
                topmost_hit(
                    self.main_buttons
                        .iter()
                        .enumerate()
                        .map(|(index, button)| button.hit_target(index, &self.kit.button))
                        .chain([update]),
                    x,
                    y,
                )
            }
            Screen::Settings => self.settings.hit_test(x, y, &self.kit),
            Screen::Credits => self.credits.hit_test(x, y),
            Screen::Load => self.load.hit_test(x, y),
        }
    }

    /// Re-runs hit testing for the last pointer position.
    fn refresh_hover(&mut self) {
        let hovered = match self.pointer.get() {
            Some([x, y]) if self.flow.is_interactive() => self.hit_test(x, y).interactive(),
            _ => None,
        };
        self.router.set_hovered(hovered);
    }
}

/// The stop after (or before, `backwards`) `current` in `stops`, wrapping around;
/// from nothing (or a stop that is gone) it starts at the first (last) stop.
fn next_focus(stops: &[usize], current: Option<usize>, backwards: bool) -> Option<usize> {
    let count = stops.len();
    if count == 0 {
        return None;
    }
    let index = match current.and_then(|id| stops.iter().position(|&stop| stop == id)) {
        Some(index) if backwards => (index + count - 1) % count,
        Some(index) => (index + 1) % count,
        None if backwards => count - 1,
        None => 0,
    };
    Some(stops[index])
}

/// The Update button's text in `language`, and whether it can be pressed (to install,
/// or to retry a failed install).
fn update_button_text(state: &UpdateState, language: Language) -> (String, bool) {
    let fixed = |english| (language.tr(english).to_owned(), false);
    match state {
        UpdateState::Checking => fixed("Checking…"),
        UpdateState::UpToDate => fixed("Up to date"),
        UpdateState::CheckFailed => fixed("Updates"),
        UpdateState::Available {
            release,
            installable: true,
        } => (language.update_to(&release.version.to_string()), true),
        UpdateState::Available { release, .. } => (
            language.update_available(&release.version.to_string()),
            false,
        ),
        UpdateState::Downloading { progress, .. } => {
            let percent = (progress.clamp(0.0, 1.0) * 100.0).round() as u32;
            (language.downloading(percent), false)
        }
        UpdateState::Installed { .. } => fixed("Restarting…"),
        UpdateState::Failed { .. } => (language.tr("Retry update").to_owned(), true),
    }
}

/// The version being offered, for the confirmation's message.
fn update_version(state: &UpdateState) -> Option<String> {
    match state {
        UpdateState::Available { release, .. } | UpdateState::Failed { release } => {
            Some(release.version.to_string())
        }
        _ => None,
    }
}

/// The update button (of `size` reference pixels): in the screen's bottom-right corner
/// with the same gap below and to the right. Anchored to the viewport rather than the
/// 1920x1080 reference, which stops short of the corner on screens wider or taller than
/// 16:9. Whole pixels (the viewport is in whole physical pixels).
fn update_button_rect(size: [f32; 2], scale: f32, viewport: [f32; 2]) -> Rect {
    let margin = (UPDATE_MARGIN * scale).round();
    let [w, h] = size.map(|side| (side * scale).round());
    Rect::new(viewport[0] - margin - w, viewport[1] - margin - h, w, h)
}

/// Height of the main column: the buttons, their pitch and the section gaps.
const fn column_height() -> f32 {
    let mut height = BUTTON_SIZE[1];
    let mut index = 1;
    while index < MAIN_BUTTONS.len() {
        height += BUTTON_PITCH;
        if MAIN_BUTTONS[index].starts_section {
            height += SECTION_GAP;
        }
        index += 1;
    }
    height
}

/// Places the main column of buttons, snapped to whole pixels.
fn layout_column(section_starts: impl Iterator<Item = bool>, scale: f32) -> Vec<Rect> {
    let mut y = MENU_TOP;
    section_starts
        .enumerate()
        .map(|(index, starts_section)| {
            if starts_section && index > 0 {
                y += SECTION_GAP;
            }
            let rect = scaled(scale, MENU_LEFT, y, BUTTON_SIZE[0], BUTTON_SIZE[1]);
            y += BUTTON_PITCH;
            rect
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::widgets::FLAT_BUTTON_SIZE;
    use super::*;
    use crate::game::settings::DisplaySettings;

    #[test]
    fn scale_follows_the_limiting_axis() {
        assert_eq!(ui_scale([1920.0, 1080.0]), 1.0);
        assert_eq!(ui_scale([3840.0, 2160.0]), 2.0);
        assert!((ui_scale([1600.0, 900.0]) - 0.8333).abs() < 1e-3);
        // Ultrawide: height limits.
        assert_eq!(ui_scale([2560.0, 1080.0]), 1.0);
    }

    #[test]
    fn column_applies_pitch_and_section_gap() {
        let rects = layout_column(MAIN_BUTTONS.iter().map(|spec| spec.starts_section), 1.0);
        let ys: Vec<f32> = rects.iter().map(|r| r.y).collect();
        assert_eq!(ys, [330.0, 412.0, 494.0, 576.0, 686.0]);
        assert!(
            rects
                .iter()
                .all(|r| r.x == 110.0 && r.w == 336.0 && r.h == 64.0)
        );
        assert!(rects[4].y + rects[4].h <= 1080.0, "Exit stays on screen");
        // Centered vertically: equal space above and below.
        let below = REFERENCE_SIZE[1] - (rects[4].y + rects[4].h);
        assert_eq!(rects[0].y, below);
    }

    #[test]
    fn column_scales() {
        let rects = layout_column([false].into_iter(), 0.5);
        assert_eq!(rects[0], Rect::new(55.0, 165.0, 168.0, 32.0));
    }

    #[test]
    fn calibration_changes_only_the_color() {
        let mut display = DisplaySettings::default();
        assert_eq!(game_image_material(&display).tint, [1.0; 4]);
        assert_eq!(game_image_material(&display).gamma, 1.0);
        display.brightness = 0;
        display.gamma = 220;
        let material = game_image_material(&display);
        assert_eq!(material.tint, [0.5, 0.5, 0.5, 1.0], "coverage unchanged");
        assert!((material.gamma - 2.2).abs() < 1e-6);
    }

    #[test]
    fn main_buttons_are_translated() {
        for spec in &MAIN_BUTTONS {
            assert!(
                crate::game::locale::is_translated(spec.label),
                "{}",
                spec.label
            );
        }
    }

    #[test]
    fn button_specs_match_the_menu_design() {
        let enabled: Vec<&str> = MAIN_BUTTONS
            .iter()
            .filter(|b| b.enabled)
            .map(|b| b.label)
            .collect();
        assert_eq!(enabled, ["New game", "Settings", "Credits", "Exit"]);
    }

    #[test]
    fn focus_moves_through_stops_and_wraps() {
        let stops = [3, 5, 9];
        assert_eq!(next_focus(&stops, None, false), Some(3));
        assert_eq!(next_focus(&stops, None, true), Some(9));
        assert_eq!(next_focus(&stops, Some(5), false), Some(9));
        assert_eq!(next_focus(&stops, Some(9), false), Some(3), "wraps forward");
        assert_eq!(next_focus(&stops, Some(3), true), Some(9), "wraps backward");
        assert_eq!(
            next_focus(&stops, Some(42), false),
            Some(3),
            "a vanished stop restarts"
        );
        assert_eq!(next_focus(&[], Some(1), false), None);
    }

    #[test]
    fn exit_dialog_ids_stay_clear_of_the_main_buttons() {
        assert!(EXIT_DIALOG_ID >= MAIN_BUTTONS.len());
        const { assert!(UPDATE_ID < EXIT_DIALOG_ID) };
        const { assert!(UPDATE_DIALOG_ID >= EXIT_DIALOG_ID + 2) };
        const { assert!(NEW_GAME_DIALOG_ID >= UPDATE_DIALOG_ID + 2) };
    }

    #[test]
    fn update_button_sits_in_the_bottom_right_corner() {
        assert_eq!(
            update_button_rect(FLAT_BUTTON_SIZE, 1.0, REFERENCE_SIZE),
            Rect::new(1684.0, 1026.0, 220.0, 38.0)
        );
        for viewport in [
            [1920.0, 1080.0],
            [1527.0, 793.0],
            [2560.0, 1080.0],
            [1280.0, 1024.0],
            [3840.0, 2160.0],
        ] {
            let scale = ui_scale(viewport);
            let rect = update_button_rect(FLAT_BUTTON_SIZE, scale, viewport);
            let right_gap = viewport[0] - (rect.x + rect.w);
            let bottom_gap = viewport[1] - (rect.y + rect.h);
            assert_eq!(
                right_gap, bottom_gap,
                "{viewport:?}: same gap right and below"
            );
            assert_eq!(right_gap, (UPDATE_MARGIN * scale).round());
            assert_eq!([rect.x, rect.y], [rect.x.round(), rect.y.round()]);
            let column_right = ((MENU_LEFT + BUTTON_SIZE[0]) * scale).round();
            assert!(
                rect.x > column_right,
                "{viewport:?}: clear of the main column"
            );
        }
    }

    #[test]
    fn update_button_is_active_only_with_something_to_install() {
        use crate::game::update::Version;
        let uk = Language::Ukrainian;
        assert_eq!(
            update_button_text(&UpdateState::Checking, uk),
            ("Перевірка…".to_owned(), false)
        );
        assert!(!update_button_text(&UpdateState::UpToDate, uk).1);
        assert!(!update_button_text(&UpdateState::CheckFailed, uk).1);
        let version = Version::parse("v0.2.0").unwrap();
        let downloading = UpdateState::Downloading {
            version,
            progress: 0.426,
        };
        assert_eq!(
            update_button_text(&downloading, uk),
            ("Завантаження 43%".to_owned(), false)
        );
        assert_eq!(
            update_button_text(&UpdateState::Installed { version }, Language::English).0,
            "Restarting…"
        );
    }

    #[test]
    fn update_texts_are_translated() {
        for text in [
            "Checking…",
            "Up to date",
            "Updates",
            "Restarting…",
            "Retry update",
            "Install the update?",
            "Update",
        ] {
            assert!(crate::game::locale::is_translated(text), "{text}");
        }
        assert_eq!(Language::Ukrainian.update_to("v0.2.0"), "Оновити до v0.2.0");
    }

    #[test]
    fn exit_dialog_is_translated() {
        assert!(crate::game::locale::is_translated("Exit the game?"));
    }

    #[test]
    fn new_game_choice_is_translated() {
        for text in [
            "New game",
            NEW_GAME_MESSAGE,
            DATA_PROBLEM,
            "Against the computer",
            "Two players",
        ] {
            assert!(crate::game::locale::is_translated(text), "{text}");
        }
    }
}
