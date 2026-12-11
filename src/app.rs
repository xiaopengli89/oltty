use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

use crate::{
    appearance::{
        NEW_TAB_BUTTON_GAP, NEW_TAB_ICON_SIZE, PANEL_GAP, PANEL_RADIUS, PANEL_TOP_GAP,
        TAB_BACKGROUND, TAB_DIRECTORY_MAX_WIDTH, TAB_DIRECTORY_MIN_WIDTH, TAB_DIRECTORY_SIDE_GAP,
        TAB_OPACITY, TAB_PREFERRED_WIDTH, TAB_SELECTED_BACKGROUND, TAB_SELECTED_OPACITY,
        TAB_UNDERLINE_COLOR, TITLE_BAR_DRAG_GAP, WINDOW_BACKGROUND, abbreviate_home, tab_directory,
        tab_height, title_bar_height, traffic_light_y,
    },
    terminal::{Terminal, TerminalEvent},
};
use gpui::{prelude::*, *};
use gpui_kit::component::{
    ActiveTheme, Icon, IconName, Sizable, Size as ComponentSize, Theme, ThemeMode, TitleBar,
    button::{Button, ButtonCustomVariant, ButtonVariants},
    kbd::Kbd,
    menu::DropdownMenu,
    resizable::{ResizableState, h_resizable, resizable_panel, v_resizable},
    tab::{Tab, TabBar},
};
use oltty::config::{BackgroundFit, BackgroundImage, GhosttyConfig, MacosOptionAsAlt};
use oltty::workspace::{Axis, Layout, PaneId, SplitId, TabId, Workspace};

gpui::actions!(
    oltty,
    [
        NewTab,
        ClosePane,
        CloseTab,
        SplitRight,
        SplitDown,
        NextTab,
        PreviousTab,
        NextPane,
        ReloadConfig,
        Quit
    ]
);

#[derive(Clone, Debug, PartialEq, Eq, Action)]
#[action(namespace = oltty, no_json)]
struct SelectNumberedTab {
    number: usize,
}

fn apply_typography(config: &GhosttyConfig, cx: &mut App) {
    Theme::update(cx, |theme| {
        theme.font_family = config.family.clone().into();
        theme.mono_font_family = config.family.clone().into();
        theme.font_size = px(config.logical_size());
        theme.mono_font_size = theme.font_size;
    });
}

fn default_shell() -> String {
    std::env::var("SHELL")
        .ok()
        .filter(|shell| !shell.is_empty())
        .unwrap_or_else(|| {
            if cfg!(windows) {
                std::env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".into())
            } else {
                "/bin/sh".into()
            }
        })
}

fn validate_background(mut background: BackgroundImage) -> BackgroundImage {
    if let Some(path) = &background.path {
        if !path.is_file() {
            eprintln!(
                "Ghostty background image is not a readable file: {}",
                path.display()
            );
            background.path = None;
        }
    }
    background
}

pub fn run() {
    gpui_kit::application()
        .with_assets(crate::assets::AppAssets)
        .run(|cx| {
            gpui_kit::init(cx);
            crate::terminal::init(cx);
            let typography = GhosttyConfig::load();
            Theme::change(ThemeMode::Dark, None, cx);
            apply_typography(&typography, cx);
            Theme::update(cx, |theme| {
                // Keep the user's theme radius independent of panel corners.
                theme.radius = px(4.);
                // Retain the background token separately from tab track colors.
                theme.background =
                    Hsla::from(rgb(TAB_SELECTED_BACKGROUND)).opacity(TAB_SELECTED_OPACITY);
                theme.foreground = rgb(0xd4d7dd).into();
                // Underline uses the primary token, not a selected background.
                theme.primary = rgb(TAB_UNDERLINE_COLOR).into();
                theme.primary_hover = theme.primary;
                theme.primary_active = theme.primary;
                theme.primary_foreground = rgb(0xe0e3e9).into();
                theme.secondary = Hsla::from(rgb(TAB_BACKGROUND)).opacity(TAB_OPACITY);
                theme.secondary_hover = rgb(0x303844).into();
                theme.secondary_active = rgb(0x3d4858).into();
                theme.secondary_foreground = rgb(0xc0c5ce).into();
                theme.danger = rgb(0xc42b1c).into();
                theme.danger_active = rgb(0x9f2115).into();
                theme.danger_foreground = rgb(0xffffff).into();
                theme.muted_foreground = rgb(0x929baa).into();
                theme.border = rgb(0x323a46).into();
                theme.ring = rgb(0x69768a).into();
                theme.tab_active = theme.primary;
                theme.tab_active_foreground =
                    rgb(crate::appearance::TAB_SELECTED_FOREGROUND).into();
                theme.tab_foreground = rgb(0xb0b8c2).into();
                // The strip and traffic-light area belong to the window.
                theme.tab_bar = rgb(WINDOW_BACKGROUND).into();
                theme.title_bar = theme.tab_bar;
                theme.tab_bar_segmented = Hsla::from(rgb(TAB_BACKGROUND)).opacity(TAB_OPACITY);
                theme.title_bar_border = theme.border;
                theme.popover = rgb(0x202329).into();
                theme.popover_foreground = theme.foreground;
                // Also replace any registered gradient token with a solid fill.
                theme.tokens.primary = theme.primary.into();
                theme.tokens.secondary = theme.secondary.into();
                theme.tokens.background = theme.background.into();
                theme.tokens.tab_bar_segmented = theme.tab_bar_segmented.into();
            });
            let [
                new_tab,
                close_pane,
                close_tab,
                split_right,
                split_down,
                quit,
            ]: [&'static str; 6] = if cfg!(target_os = "macos") {
                [
                    "cmd-t",
                    "cmd-w",
                    "cmd-shift-w",
                    "cmd-d",
                    "cmd-shift-d",
                    "cmd-q",
                ]
            } else {
                [
                    "ctrl-shift-t",
                    "ctrl-shift-w",
                    "ctrl-shift-alt-w",
                    "ctrl-shift-d",
                    "ctrl-shift-alt-d",
                    "ctrl-shift-q",
                ]
            };
            cx.bind_keys([
                KeyBinding::new(new_tab, NewTab, Some("Oltty")),
                KeyBinding::new(close_pane, ClosePane, Some("Oltty")),
                KeyBinding::new(close_tab, CloseTab, Some("Oltty")),
                KeyBinding::new(split_right, SplitRight, Some("Oltty")),
                KeyBinding::new(split_down, SplitDown, Some("Oltty")),
                KeyBinding::new("ctrl-tab", NextTab, Some("Oltty")),
                KeyBinding::new("ctrl-shift-tab", PreviousTab, Some("Oltty")),
                KeyBinding::new(
                    if cfg!(target_os = "macos") {
                        "cmd-alt-right"
                    } else {
                        "ctrl-alt-right"
                    },
                    NextPane,
                    Some("Oltty"),
                ),
                KeyBinding::new(quit, Quit, None),
            ]);
            #[cfg(target_os = "macos")]
            {
                let numbered_tabs = [
                    "cmd-1", "cmd-2", "cmd-3", "cmd-4", "cmd-5", "cmd-6", "cmd-7", "cmd-8", "cmd-9",
                ];
                cx.bind_keys(numbered_tabs.into_iter().enumerate().map(|(index, key)| {
                    KeyBinding::new(key, SelectNumberedTab { number: index + 1 }, Some("Oltty"))
                }));
            }
            cx.on_action(|_: &Quit, cx| cx.quit());
            if cfg!(target_os = "macos") {
                cx.set_menus([Menu::new("Oltty").items([
                    MenuItem::action("Reload Config", ReloadConfig),
                    MenuItem::separator(),
                    MenuItem::action("Quit Oltty", Quit),
                ])]);
            }
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            let mut titlebar = TitleBar::title_bar_options();
            // Windows taskbar and Win+Tab previews use the native window title
            // even though the visible title bar is custom-drawn.
            titlebar.title = Some("Oltty".into());
            if cfg!(target_os = "macos") {
                titlebar.traffic_light_position = Some(point(
                    px(12.),
                    px(traffic_light_y(typography.logical_size())),
                ));
            }
            let options = WindowOptions {
                titlebar: Some(titlebar),
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1100.), px(720.)),
                    cx,
                ))),
                window_min_size: Some(size(px(520.), px(320.))),
                // Full-size content with no separately drawn system title bar.
                // TitleBar reserves space for macOS traffic lights and owns dragging.
                ..TitleBar::window_options()
            };
            if let Err(error) = gpui_kit::open_window(options, cx, move |window, cx| {
                cx.new(move |cx| TerminalWorkspace::new(window, cx, typography))
            }) {
                eprintln!("Cannot open Oltty: {error}");
                cx.quit();
            }
            cx.activate(true);
        });
}

struct TerminalWorkspace {
    workspace: Workspace,
    terminals: HashMap<PaneId, Entity<Terminal>>,
    terminal_subscriptions: HashMap<PaneId, Subscription>,
    exited_panes: HashSet<PaneId>,
    split_states: HashMap<SplitId, Entity<ResizableState>>,
    root_focus: FocusHandle,
    tab_scroll: ScrollHandle,
    revealed_tab: Option<TabId>,
    shell: String,
    command: Option<String>,
    macos_option_as_alt: MacosOptionAsAlt,
    directory: PathBuf,
    home_directory: Option<PathBuf>,
    error: Option<String>,
    background: BackgroundImage,
    background_color: u32,
    background_cache: Entity<RetainAllImageCache>,
}

impl TerminalWorkspace {
    fn new(window: &mut Window, cx: &mut Context<Self>, config: GhosttyConfig) -> Self {
        let home_directory = ["HOME", "USERPROFILE"]
            .into_iter()
            .filter_map(std::env::var_os)
            .filter(|home| !home.is_empty())
            .map(PathBuf::from)
            .find(|home| home.is_absolute() && home.is_dir());
        let directory = home_directory
            .clone()
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
        let mut view = Self {
            workspace: Workspace::default(),
            terminals: HashMap::new(),
            terminal_subscriptions: HashMap::new(),
            exited_panes: HashSet::new(),
            split_states: HashMap::new(),
            root_focus: cx.focus_handle(),
            tab_scroll: ScrollHandle::new(),
            revealed_tab: None,
            shell: default_shell(),
            command: config.command,
            macos_option_as_alt: config.macos_option_as_alt,
            directory,
            home_directory,
            error: None,
            background: validate_background(config.background),
            background_color: config.background_color.unwrap_or(WINDOW_BACKGROUND),
            background_cache: RetainAllImageCache::new(cx),
        };
        view.root_focus.focus(window, cx);
        view.add_tab(window, cx);
        view
    }

    fn reload_config(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let config = GhosttyConfig::load();
        apply_typography(&config, cx);
        self.command = config.command;
        self.macos_option_as_alt = config.macos_option_as_alt;
        self.background = validate_background(config.background);
        self.background_color = config.background_color.unwrap_or(WINDOW_BACKGROUND);
        // Reload the file even when its path did not change; cancel stale loads.
        self.background_cache
            .update(cx, |cache, cx| cache.clear(window, cx));
        #[cfg(target_os = "macos")]
        {
            window.set_traffic_light_position(point(
                px(12.),
                px(traffic_light_y(f32::from(cx.theme().mono_font_size))),
            ));
        }
        // Rendering remeasures glyphs and resizes the VT/PTY without replacing
        // sessions. Hidden tabs use the new typography when shown again.
        for terminal in self.terminals.values() {
            terminal.update(cx, |terminal, cx| {
                terminal.set_macos_option_as_alt(self.macos_option_as_alt);
                cx.notify();
            });
        }
        self.focus_active_terminal(window, cx);
        cx.refresh_windows();
        cx.notify();
    }

    fn spawn_terminal(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Option<PaneId> {
        // Capture the source pane's real cwd before a new tab/split changes focus.
        // Never use cwd_label: it is display-only and removes control characters.
        let directory = self.spawn_directory(cx);
        let id = self.workspace.allocate_pane();
        match Terminal::spawn(
            &self.shell,
            self.command.as_deref(),
            &directory,
            self.macos_option_as_alt,
            cx,
        ) {
            Ok(terminal) => {
                let subscription = cx.subscribe(&terminal, move |view, _, event, cx| {
                    if matches!(event, TerminalEvent::Exited) {
                        view.exited_panes.insert(id);
                    }
                    cx.notify();
                });
                self.terminal_subscriptions.insert(id, subscription);
                self.terminals.insert(id, terminal);
                self.error = None;
                Some(id)
            }
            Err(error) => {
                self.error = Some(format!("无法启动终端：{error}"));
                cx.notify();
                None
            }
        }
    }

    fn spawn_directory(&self, cx: &App) -> PathBuf {
        if let Some(tab) = self.workspace.active()
            && let Some(terminal) = self.terminals.get(&tab.active_pane)
        {
            let cwd = terminal.read(cx).cwd();
            if !cwd.is_empty() && Path::new(cwd).is_absolute() {
                return PathBuf::from(cwd);
            }
        }
        // First session, missing metadata, or an unusable relative cwd.
        self.directory.clone()
    }

    fn add_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.spawn_terminal(window, cx) {
            self.workspace.new_tab(id);
            self.sync_terminals(window, cx);
        }
    }

    fn split(&mut self, axis: Axis, window: &mut Window, cx: &mut Context<Self>) {
        if self.workspace.active().is_none() {
            self.add_tab(window, cx);
            return;
        }
        if let Some(id) = self.spawn_terminal(window, cx) {
            if !self.workspace.split_active(id, axis) {
                self.terminals.remove(&id);
                self.terminal_subscriptions.remove(&id);
            }
            self.sync_terminals(window, cx);
        }
    }

    // Inactive tabs remain alive; only their GPUI elements leave the layout.
    fn sync_terminals(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Keep inactive tabs' sizes, but release state for collapsed/closed splits.
        let live_splits: HashSet<_> = self
            .workspace
            .tabs()
            .iter()
            .flat_map(|tab| tab.layout.split_ids())
            .collect();
        self.split_states.retain(|id, _| live_splits.contains(id));
        let focused = self.workspace.active().map(|tab| tab.active_pane);
        for (id, terminal) in &self.terminals {
            terminal.update(cx, |terminal, cx| {
                if focused == Some(*id) {
                    terminal.focus(window, cx);
                }
            });
        }
        if focused.is_none() {
            self.root_focus.focus(window, cx);
        }
        cx.notify();
    }

    fn focus_active_terminal(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(tab) = self.workspace.active() else {
            return false;
        };
        let Some(terminal) = self.terminals.get(&tab.active_pane).cloned() else {
            return false;
        };
        terminal.update(cx, |terminal, cx| terminal.focus(window, cx));
        true
    }

    fn background_mouse_down(
        &mut self,
        _: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // track_focus gives this background an automatic mouse-focus handler.
        // For unclaimed clicks, keep keyboard/IME input on the active terminal
        // rather than moving it to a container that cannot accept terminal input.
        // If a child claimed focus, leave it alone. The root-focused exception
        // also handles the case where GPUI's default handler ran before ours.
        if (!window.default_prevented() || self.root_focus.is_focused(window))
            && self.focus_active_terminal(window, cx)
        {
            window.prevent_default();
        }
        // Do not stop propagation: title bar movement, tab controls and resize
        // handles retain their own listeners and drag behavior.
    }

    fn select_tab(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) {
        if self.workspace.select_tab(id) {
            self.sync_terminals(window, cx);
        }
    }

    fn select_numbered_tab(&mut self, number: usize, window: &mut Window, cx: &mut Context<Self>) {
        // Resolve the current position, not a pane/tab ID or a captured index.
        // Closing a tab changes the displayed numbers and shortcuts together.
        let Some(id) = number
            .checked_sub(1)
            .and_then(|index| self.workspace.tabs().get(index))
            .map(|tab| tab.id)
        else {
            return;
        };
        self.select_tab(id, window, cx);
    }

    fn close_pane(&mut self, id: PaneId, window: &mut Window, cx: &mut Context<Self>) {
        self.exited_panes.remove(&id);
        if self.workspace.close_pane(id) {
            self.terminals.remove(&id);
            self.terminal_subscriptions.remove(&id);
            self.sync_terminals(window, cx);
            if self.workspace.tabs().is_empty() {
                window.remove_window();
            }
        }
    }

    fn close_tab(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) {
        for pane in self.workspace.close_tab(id) {
            self.terminals.remove(&pane);
            self.terminal_subscriptions.remove(&pane);
        }
        self.sync_terminals(window, cx);
        if self.workspace.tabs().is_empty() {
            window.remove_window();
        }
    }

    fn scroll_tabs(
        &mut self,
        event: &ScrollEvent,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let max = self.tab_scroll.max_offset().x;
        if !f32::from(max).is_finite() || max <= px(0.) {
            return false;
        }
        let delta = event.delta.pixel_delta(window.line_height());
        // Handle both device formats here: native horizontal trackpad input,
        // vertical/diagonal swipes, and a mouse wheel that only has a Y axis.
        let movement = if delta.x.abs() > delta.y.abs() {
            delta.x
        } else {
            delta.y
        };
        if !f32::from(movement).is_finite() || movement == px(0.) {
            return false;
        }
        let offset = self.tab_scroll.offset();
        let x = (offset.x + movement).clamp(-max, px(0.));
        if x != offset.x {
            self.tab_scroll.set_offset(point(x, offset.y));
            cx.notify();
        }
        // Consume at the edge too, so native handling cannot apply the same
        // step again or turn it into a scroll of another part of the window.
        true
    }

    fn render_title_bar(&mut self, window: &Window, cx: &mut Context<Self>) -> TitleBar {
        let trailing_padding = px(if cfg!(windows) { 0. } else { PANEL_GAP });
        let scrolling = cx.weak_entity();
        let active_tab = self.workspace.active().map(|tab| tab.id);
        let tabs: Vec<_> = self
            .workspace
            .tabs()
            .iter()
            .map(|tab| (tab.id, self.cwd_label(tab.active_pane, cx)))
            .collect();
        let selected = tabs.iter().position(|(id, _)| Some(*id) == active_tab);
        // Kit reveals pointer-selected tabs itself. Also reveal tabs selected
        // by shortcuts or created outside the strip, once their layout is ready.
        if active_tab != self.revealed_tab {
            if let Some(index) = selected {
                self.tab_scroll.scroll_to_item(index);
            }
            self.revealed_tab = active_tab;
        }
        let font_size = f32::from(cx.theme().mono_font_size);
        let compact = font_size <= 16.;
        let new_tab_button_size = px(tab_height(font_size));
        let menu_width = if cfg!(windows) {
            new_tab_button_size
        } else {
            px(0.)
        };
        // TitleBar itself reserves platform controls and constrains this child.
        // This upper bound only subtracts controls owned by oltty.
        let max_tab_width = (window.viewport_size().width
            - trailing_padding
            - menu_width
            - new_tab_button_size
            - px(TITLE_BAR_DRAG_GAP + NEW_TAB_BUTTON_GAP))
        .max(px(0.));
        // Measure the actual Kbd text instead of reserving several font-size
        // multiples on both sides. Include Kbd's px_1 padding/min_w_5 and the
        // 20px close-button slot, leaving space around both floating controls.
        let minimum_control_width = px(20.).max(window.rem_size() * 1.25);
        let control_width = if cfg!(target_os = "macos") {
            (1..=9)
                .map(|number| {
                    let text = Kbd::format(&Keystroke {
                        modifiers: Modifiers {
                            platform: true,
                            ..Modifiers::default()
                        },
                        key: number.to_string(),
                        key_char: None,
                    });
                    let run = TextRun {
                        len: text.len(),
                        font: font(cx.theme().mono_font_family.clone()),
                        color: cx.theme().tab_foreground,
                        background_color: None,
                        underline: None,
                        strikethrough: None,
                    };
                    window
                        .text_system()
                        .shape_line(text.into(), cx.theme().mono_font_size, &[run], None)
                        .width
                        + window.rem_size() * 0.5
                })
                .fold(minimum_control_width, |max, width| max.max(width))
        } else {
            minimum_control_width
        };
        let control_inset = control_width + px(TAB_DIRECTORY_SIDE_GAP);
        // Underline's built-in gap is 10px for XSmall and 12px for Small.
        let tab_gap = px(if compact { 10. } else { 12. });
        let gaps_width = tab_gap * tabs.len().saturating_sub(1) as f32;
        let count = tabs.len() as f32;
        let minimum_width = px(TAB_DIRECTORY_MIN_WIDTH) + control_inset * 2.;
        let preferred_width = px(TAB_PREFERRED_WIDTH).max(minimum_width);
        let item_width = if tabs.is_empty() {
            minimum_width
        } else {
            ((max_tab_width - gaps_width) / count).clamp(minimum_width, preferred_width)
        };
        // Few tabs stop at a comfortable width; more share the available area,
        // until their minimum is reached and the existing scroller takes over.
        let bar_width = (item_width * count + gaps_width).min(max_tab_width);
        let mut tab_bar = TabBar::new("terminal-tabs")
            .underline()
            .with_size(if compact {
                ComponentSize::XSmall
            } else {
                ComponentSize::Small
            })
            .flex_none()
            // Use the width actually assigned by TitleBar, capped for a short
            // tab list. Otherwise the outer viewport merely clips this bar
            // and its ScrollHandle sees no overflow to scroll.
            .w_full()
            .min_w_0()
            .max_w(bar_width)
            .h(px(tab_height(font_size)))
            .bg(cx.theme().transparent)
            // Keep each tab on one line, including while the group overflows.
            .max_width(item_width)
            .track_scroll(&self.tab_scroll);
        if let Some(index) = selected {
            tab_bar = tab_bar.selected_index(index);
        }
        for (index, (id, label)) in tabs.into_iter().enumerate() {
            let number = index + 1;
            let selected = active_tab == Some(id);
            let foreground = if selected {
                cx.theme().tab_active_foreground
            } else {
                cx.theme().tab_foreground
            };
            let display_label =
                tab_directory(&abbreviate_home(&label, self.home_directory.as_deref())).to_owned();
            // Selected and inactive tabs share the exact same glyph shadow;
            // only their foreground colors differ.
            let text_shadow =
                Hsla::from(rgb(0x000000)).opacity(crate::appearance::TAB_TEXT_SHADOW_OPACITY);
            let shadow_offset = px(crate::appearance::TAB_TEXT_SHADOW_OFFSET_Y);
            // Resolve the registered binding before choosing its display form.
            // Unbound tabs have no prefix, not even an ordinal placeholder.
            let shortcut_hint =
                Kbd::binding_for_action(&SelectNumberedTab { number }, Some("Oltty"), window).map(
                    |kbd| {
                        let kbd = kbd
                            .font_family(cx.theme().mono_font_family.clone())
                            .text_size(cx.theme().mono_font_size)
                            .bg(cx.theme().transparent);
                        div()
                            .relative()
                            // Only the foreground contributes to layout; the
                            // shadow is decorative and has no mouse handlers.
                            .child(
                                div()
                                    .absolute()
                                    .left_0()
                                    .top(shadow_offset)
                                    .child(kbd.clone().text_color(text_shadow)),
                            )
                            .child(kbd.text_color(foreground))
                            .into_any_element()
                    },
                );
            // Button installs its own hover handler. Customize its palette,
            // not InteractiveElement::hover (which would register it twice).
            let close_style = ButtonCustomVariant::new(cx).foreground(foreground);
            tab_bar = tab_bar.child(
                Tab::new()
                    .flex_none()
                    .w(item_width)
                    .aria_label(format!("{number}: {label}"))
                    .child(
                        div()
                            .relative()
                            .size_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .px(control_inset)
                            // The component's inner content fills the whole tab.
                            // Neither floating control participates in its width.
                            .when_some(shortcut_hint, |content, hint| {
                                content.child(
                                    div()
                                        .absolute()
                                        .left_0()
                                        .top_0()
                                        .h_full()
                                        .flex()
                                        .items_center()
                                        .child(hint),
                                )
                            })
                            .child(
                                div()
                                    .relative()
                                    .w_full()
                                    .min_w(px(TAB_DIRECTORY_MIN_WIDTH))
                                    .max_w(px(TAB_DIRECTORY_MAX_WIDTH))
                                    .font_family(cx.theme().mono_font_family.clone())
                                    .text_size(cx.theme().mono_font_size)
                                    // Both layers inherit the same typography,
                                    // width and line height, including ellipsis.
                                    .child(
                                        div()
                                            .absolute()
                                            .left_0()
                                            .top(shadow_offset)
                                            .w_full()
                                            .whitespace_nowrap()
                                            .text_ellipsis()
                                            .text_align(TextAlign::Center)
                                            .text_color(text_shadow)
                                            .child(display_label.clone()),
                                    )
                                    .child(
                                        div()
                                            .w_full()
                                            .whitespace_nowrap()
                                            .text_ellipsis()
                                            .text_align(TextAlign::Center)
                                            .text_color(foreground)
                                            .child(display_label),
                                    ),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .right_0()
                                    .top_0()
                                    .h_full()
                                    .w(px(20.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    // Same XSmall icon sizing and centering as
                                    // the button, offset only for the shadow.
                                    // This decorative layer adds no handlers.
                                    .child(
                                        div()
                                            .absolute()
                                            .left_0()
                                            .top(shadow_offset)
                                            .size_full()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(
                                                Icon::new(IconName::Close)
                                                    .xsmall()
                                                    .text_color(text_shadow),
                                            ),
                                    )
                                    .child(
                                        Button::new(("close-tab", id))
                                            .custom(close_style)
                                            .xsmall()
                                            .size(px(16.))
                                            .icon(IconName::Close)
                                            .accessibility_label("关闭标签")
                                            .tab_stop(false)
                                            .on_click(cx.listener(move |view, _, window, cx| {
                                                cx.stop_propagation();
                                                view.close_tab(id, window, cx);
                                            })),
                                    ),
                            ),
                    )
                    .on_click(
                        cx.listener(move |view, _, window, cx| view.select_tab(id, window, cx)),
                    ),
            );
        }
        TitleBar::new()
            .h(px(title_bar_height(font_size)))
            .bg(cx.theme().transparent)
            .border_b_0()
            .child(
                div()
                    .flex()
                    .items_center()
                    .h_full()
                    // TitleBar's intermediate bar does not shrink. Give this
                    // flex child a zero basis so its intrinsic TabBar width
                    // cannot push the trailing caption controls off-screen.
                    .w_0()
                    .flex_1()
                    .min_w_0()
                    .pr(trailing_padding)
                    .when(cfg!(windows), |header| {
                        let action_context = self.root_focus.clone();
                        let workspace = cx.weak_entity();
                        header.child(
                            div()
                                .flex_none()
                                .size(new_tab_button_size)
                                // DropdownMenu adds a wrapper around its trigger. Occlude
                                // at the outer boundary so Windows cannot return HTCAPTION.
                                .occlude()
                                .child(
                                    Button::new("application-menu")
                                        .custom(
                                            ButtonCustomVariant::new(cx)
                                                .foreground(rgb(0xc9d1df).into()),
                                        )
                                        .with_size(ComponentSize::Size(
                                            px(NEW_TAB_ICON_SIZE / 0.75),
                                        ))
                                        .size(new_tab_button_size)
                                        .flex_none()
                                        .icon(gpui_kit::assets::IconName::Menu)
                                        .accessibility_label("菜单")
                                        .tab_stop(false)
                                        .dropdown_menu(move |menu, _, _| {
                                            menu.action_context(action_context.clone())
                                                .menu("Reload Config", Box::new(ReloadConfig))
                                        })
                                        .on_open_change(move |open, window, cx| {
                                            if !open {
                                                let workspace = workspace.clone();
                                                // Let the menu finish restoring its own focus first.
                                                window.defer(cx, move |window, cx| {
                                                    let _ = workspace.update(cx, |view, cx| {
                                                        view.focus_active_terminal(window, cx);
                                                    });
                                                });
                                            }
                                        }),
                                ),
                        )
                    })
                    // Plain spacers remain part of TitleBar's drag surface.
                    .child(div().flex_none().w(px(TITLE_BAR_DRAG_GAP)).h_full())
                    .child(
                        div()
                            .id("terminal-tab-viewport")
                            .relative()
                            .flex()
                            .items_center()
                            .justify_center()
                            .h_full()
                            .flex_1()
                            .min_w_0()
                            // A finite cap is needed through TitleBar's intermediate
                            // flex wrappers, not just on the inner scrolling element.
                            .max_w(max_tab_width)
                            .overflow_hidden()
                            // Register capture handling before the TabBar paints its
                            // native scroll listeners. Reuse its handle, not a nested
                            // scroller. A normal hitbox respects occluding menus.
                            .child(
                                canvas(
                                    |bounds, window, _| {
                                        window.insert_hitbox(bounds, HitboxBehavior::Normal)
                                    },
                                    move |_, hitbox, window, _| {
                                        let scrolling = scrolling.clone();
                                        window.on_mouse_event(
                                            move |event: &ScrollEvent, phase, window, cx| {
                                                if phase != DispatchPhase::Capture
                                                    || !hitbox.id.should_handle_scroll(window)
                                                {
                                                    return;
                                                }
                                                let _ = scrolling.update(cx, |view, cx| {
                                                    if view.scroll_tabs(event, window, cx) {
                                                        cx.stop_propagation();
                                                    }
                                                });
                                            },
                                        );
                                    },
                                )
                                .absolute()
                                .top_0()
                                .left_0()
                                .size_full(),
                            )
                            .child(tab_bar),
                    )
                    .child(div().flex_none().w(px(NEW_TAB_BUTTON_GAP)).h_full())
                    .child(
                        Button::new("new-tab")
                            .custom(ButtonCustomVariant::new(cx).foreground(rgb(0xc9d1df).into()))
                            // Button derives its icon at 75% of custom size;
                            // keep the visible icon at 16px and outer bounds unchanged.
                            .with_size(ComponentSize::Size(px(NEW_TAB_ICON_SIZE / 0.75)))
                            .size(new_tab_button_size)
                            .flex_none()
                            .icon(gpui_kit::assets::IconName::CircleFadingPlus)
                            .accessibility_label("新建标签")
                            .tab_stop(false)
                            .occlude()
                            .on_click(cx.listener(|view, _, window, cx| {
                                cx.stop_propagation();
                                view.add_tab(window, cx);
                            })),
                    ),
            )
    }

    fn render_layout(&mut self, layout: &Layout, cx: &mut Context<Self>) -> AnyElement {
        match layout {
            Layout::Pane(id) => {
                let id = *id;
                let terminal = self
                    .terminals
                    .get(&id)
                    .expect("every layout leaf owns a terminal");
                let active = self
                    .workspace
                    .active()
                    .is_some_and(|tab| tab.active_pane == id);
                let scrollbar_terminal = terminal.clone();
                let pane = div()
                    .id(("pane", id))
                    .relative()
                    .flex_1()
                    .flex_basis(px(0.))
                    .min_w_0()
                    .min_h_0()
                    // Paint the translucent surface once. The terminal canvas
                    // must not lay another default background over this fill.
                    .bg(terminal.read(cx).background_color())
                    .rounded(px(PANEL_RADIUS))
                    .border_1()
                    .border_color(if active { rgb(0x495568) } else { rgb(0x303846) })
                    .shadow(vec![BoxShadow {
                        color: rgba(0x00000038).into(),
                        offset: point(px(0.), px(2.)),
                        blur_radius: px(8.),
                        spread_radius: px(0.),
                        inset: false,
                    }])
                    // Keep the rectangular terminal canvas inside the island's
                    // rounded silhouette; terminal adds its own grid inset.
                    .p(px(4.))
                    .overflow_hidden()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |view, event, window, cx| {
                            if view.workspace.focus_pane(id) {
                                cx.notify();
                            }
                            // Start selection across the entire pane, not just
                            // the character grid inside its two padding layers.
                            if let Some(terminal) = view.terminals.get(&id).cloned() {
                                terminal.update(cx, |terminal, cx| {
                                    terminal.selection_mouse_down(event, window, cx);
                                });
                            }
                        }),
                    )
                    // Supply the panel's right edge; vertical scrollbar limits
                    // still come from the character grid's padded bounds.
                    .child(
                        canvas(
                            move |bounds, _, cx| {
                                scrollbar_terminal.read(cx).set_scrollbar_bounds(bounds);
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .inset_0(),
                    )
                    .child(terminal.clone());
                let pane = pane.child(
                    div()
                        .absolute()
                        .bottom(px(8.))
                        .right(px(8.))
                        .max_w(relative(0.7))
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .font_family(cx.theme().mono_font_family.clone())
                        .text_size(cx.theme().mono_font_size)
                        .line_height(relative(1.4))
                        .text_color(cx.theme().muted_foreground)
                        .child(abbreviate_home(
                            &self.cwd_label(id, cx),
                            self.home_directory.as_deref(),
                        )),
                );
                pane.into_any_element()
            }
            Layout::Split {
                id,
                axis,
                first,
                second,
            } => {
                let state = self
                    .split_states
                    .entry(*id)
                    .or_insert_with(|| cx.new(|_| ResizableState::default()))
                    .clone();
                let first_content = self.render_layout(first, cx);
                let second_content = self.render_layout(second, cx);
                let group_id = ("terminal-split", *id);
                let group = match axis {
                    Axis::Horizontal => h_resizable(group_id),
                    Axis::Vertical => v_resizable(group_id),
                };
                let (first_panel, second_panel) = match axis {
                    // Half the gap on each side puts the built-in handle at its
                    // centre without covering a pane or fighting size management.
                    Axis::Horizontal => (
                        resizable_panel().pr(px(PANEL_GAP / 2.)),
                        resizable_panel().pl(px(PANEL_GAP / 2.)),
                    ),
                    Axis::Vertical => (
                        resizable_panel().pb(px(PANEL_GAP / 2.)),
                        resizable_panel().pt(px(PANEL_GAP / 2.)),
                    ),
                };
                group
                    .with_state(&state)
                    .with_handle_appearance(crate::split_handle::appearance())
                    .child(first_panel.child(first_content))
                    .child(second_panel.child(second_content))
                    .into_any_element()
            }
        }
    }

    fn cwd_label(&self, pane: PaneId, cx: &App) -> String {
        let cwd = self
            .terminals
            .get(&pane)
            .map(|terminal| terminal.read(cx).cwd());
        let fallback = self.directory.to_string_lossy();
        let cwd = cwd
            .filter(|cwd| !cwd.is_empty())
            .unwrap_or(fallback.as_ref());
        // A directory may contain newlines; don't let them break the UI label.
        cwd.chars().filter(|c| !c.is_control()).collect()
    }
}

impl Render for TerminalWorkspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let exited_panes: Vec<_> = self.exited_panes.drain().collect();
        for pane in exited_panes {
            self.close_pane(pane, window, cx);
        }
        let title_bar = self.render_title_bar(window, cx);
        let image_fit = match self.background.fit {
            BackgroundFit::Contain => ObjectFit::Contain,
            BackgroundFit::Cover => ObjectFit::Cover,
            BackgroundFit::Stretch => ObjectFit::Fill,
            BackgroundFit::None => ObjectFit::None,
        };

        let mut root =
            div()
                .relative()
                .key_context("Oltty")
                .track_focus(&self.root_focus)
                .on_any_mouse_down(cx.listener(Self::background_mouse_down))
                .size_full()
                .overflow_hidden()
                .flex()
                .flex_col()
                .bg(rgb(self.background_color))
                .text_color(cx.theme().foreground)
                .font_family(cx.theme().mono_font_family.clone())
                .text_size(cx.theme().mono_font_size)
                // One image under the complete window, never under each pane.
                // The absolute child doesn't change the foreground layout.
                .when_some(self.background.path.clone(), |root, path| {
                    root.child(
                        img(path)
                            .image_cache(&self.background_cache)
                            .id("window-background-image")
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full()
                            .object_fit(image_fit)
                            .opacity(self.background.opacity)
                            .with_loading(|| div().into_any_element())
                            .with_fallback(|| div().into_any_element()),
                    )
                })
                .on_action(cx.listener(|view, _: &ReloadConfig, window, cx| {
                    view.reload_config(window, cx);
                }))
                .on_action(cx.listener(|view, _: &NewTab, window, cx| view.add_tab(window, cx)))
                .on_action(cx.listener(|view, _: &SplitRight, window, cx| {
                    view.split(Axis::Horizontal, window, cx)
                }))
                .on_action(cx.listener(|view, _: &SplitDown, window, cx| {
                    view.split(Axis::Vertical, window, cx)
                }))
                .on_action(cx.listener(|view, _: &ClosePane, window, cx| {
                    if let Some(id) = view.workspace.active().map(|tab| tab.active_pane) {
                        view.close_pane(id, window, cx);
                    }
                }))
                .on_action(cx.listener(|view, _: &CloseTab, window, cx| {
                    if let Some(id) = view.workspace.active().map(|tab| tab.id) {
                        view.close_tab(id, window, cx);
                    }
                }))
                .on_action(cx.listener(|view, _: &NextTab, window, cx| {
                    view.workspace.cycle_tab(true);
                    view.sync_terminals(window, cx);
                }))
                .on_action(cx.listener(|view, _: &PreviousTab, window, cx| {
                    view.workspace.cycle_tab(false);
                    view.sync_terminals(window, cx);
                }))
                .on_action(cx.listener(|view, _: &NextPane, window, cx| {
                    view.workspace.cycle_pane();
                    view.sync_terminals(window, cx);
                }))
                .on_action(cx.listener(|view, action: &SelectNumberedTab, window, cx| {
                    view.select_numbered_tab(action.number, window, cx);
                    cx.stop_propagation();
                    window.prevent_default();
                }))
                .child(title_bar);
        if let Some(error) = &self.error {
            root = root.child(
                div()
                    .p_2()
                    .text_color(cx.theme().danger)
                    .child(error.clone()),
            );
        }
        let layout = self.workspace.active().map(|tab| tab.layout.clone());
        let content = if let Some(layout) = layout {
            self.render_layout(&layout, cx)
        } else {
            div()
                .p_4()
                .child("暂无终端。按 ⌘T 新建标签重试。")
                .into_any_element()
        };
        root.child(
            div()
                .flex()
                .flex_1()
                .min_h_0()
                .min_w_0()
                // Expose the window surface around panels and between splits.
                .px(px(PANEL_GAP))
                .pb(px(PANEL_GAP))
                .pt(px(PANEL_TOP_GAP))
                .child(content),
        )
    }
}
