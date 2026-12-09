//! PTY session and GPUI-only renderer. No platform window handles or native views.
use std::{
    cell::Cell as StateCell,
    io::{Read, Write},
    ops::Range,
    path::{Path, PathBuf},
    rc::Rc,
    sync::mpsc,
    thread,
    time::Duration,
};

use gpui::{prelude::*, *};
use gpui_kit::component::ActiveTheme;
use gpui_kit::component::scroll::{Scrollbar, ScrollbarHandle, ScrollbarMode};
use oltty::config::MacosOptionAsAlt;
use portable_pty::{ChildKiller, CommandBuilder, PtySize};

use crate::vt::{self, Color, Engine, Snapshot};

#[cfg(target_os = "macos")]
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventSourceKeyState(state_id: i32, key: u16) -> bool;
}

fn right_option_is_down() -> bool {
    #[cfg(target_os = "macos")]
    {
        // GPUI discards modifier-side information. Query the current combined
        // session key state: kVK_RightOption = 0x3D (not a keyboard-layout key).
        unsafe { CGEventSourceKeyState(0, 0x3D) }
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

gpui::actions!(oltty, [TerminalTab, TerminalBackTab, TerminalCopy]);

pub fn init(cx: &mut App) {
    // Root binds Tab to focus traversal. Override only while a terminal is
    // focused; tabs and other GPUI controls retain their native navigation.
    cx.bind_keys([
        KeyBinding::new("tab", TerminalTab, Some("OlttyTerminal")),
        KeyBinding::new("shift-tab", TerminalBackTab, Some("OlttyTerminal")),
        KeyBinding::new(
            if cfg!(target_os = "macos") {
                "cmd-c"
            } else {
                "ctrl-shift-c"
            },
            TerminalCopy,
            Some("OlttyTerminal"),
        ),
    ]);
}

enum Command {
    Write(Vec<u8>),
    Resize(PtySize),
}
enum Output {
    Bytes(Vec<u8>),
    Error(String),
    Eof,
    Exited,
}

struct Session {
    commands: mpsc::SyncSender<Command>,
    killer: Option<Box<dyn ChildKiller + Send + Sync>>,
}

impl Session {
    fn spawn(
        shell: &str,
        configured_command: Option<&str>,
        cwd: &Path,
        size: PtySize,
    ) -> Result<(Self, async_channel::Receiver<Output>), String> {
        let pair = portable_pty::native_pty_system()
            // Set the actual grid before the child can query its terminal size.
            .openpty(size)
            .map_err(|e| e.to_string())?;
        // Obtain IO handles before spawning so a failed setup cannot orphan a child.
        let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
        let mut writer = pair.master.take_writer().map_err(|e| e.to_string())?;
        let mut command = match configured_command {
            Some(command) if command.starts_with("direct:") => {
                let program = command["direct:".len()..].trim();
                if program.is_empty() {
                    return Err("Ghostty command direct: value is empty".into());
                }
                CommandBuilder::new(program)
            }
            Some(command) => {
                let command = command.strip_prefix("shell:").unwrap_or(command).trim();
                if command.is_empty() {
                    return Err("Ghostty command value is empty".into());
                }
                let mut builder = CommandBuilder::new(shell);
                #[cfg(target_os = "windows")]
                builder.args(["/S", "/C", command]);
                #[cfg(not(target_os = "windows"))]
                builder.args(["-c", command]);
                builder
            }
            None => CommandBuilder::new(shell),
        };
        command.cwd(cwd);
        command.env("TERM", "xterm-256color");
        command.env("COLORTERM", "truecolor");
        let mut child = pair
            .slave
            .spawn_command(command)
            .map_err(|e| e.to_string())?;
        drop(pair.slave);
        let (commands, inbox) = mpsc::sync_channel(256);
        let session = Self {
            commands,
            killer: Some(child.clone_killer()),
        };
        // Bounded queues apply backpressure rather than accumulating terminal
        // output indefinitely when the UI is busy. Reader never touches GPUI/FFI.
        let (output, receiver) = async_channel::bounded(64);
        let errors = output.clone();
        let exits = output.clone();
        thread::Builder::new()
            .name("oltty-pty-write".into())
            .spawn(move || {
                while let Ok(command) = inbox.recv() {
                    let result = match command {
                        Command::Write(bytes) => writer
                            .write_all(&bytes)
                            .and_then(|_| writer.flush())
                            .map_err(|e| e.to_string()),
                        Command::Resize(size) => {
                            pair.master.resize(size).map_err(|e| e.to_string())
                        }
                    };
                    if let Err(error) = result {
                        let _ = errors.send_blocking(Output::Error(error));
                        break;
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        thread::Builder::new()
            .name("oltty-pty-wait".into())
            .spawn(move || {
                if let Err(error) = child.wait() {
                    let _ = exits.send_blocking(Output::Error(error.to_string()));
                }
                // ConPTY may keep its output pipe open after the child exits.
                // Report process termination directly instead of waiting for
                // the reader thread to observe EOF.
                let _ = exits.send_blocking(Output::Exited);
            })
            .map_err(|e| e.to_string())?;
        thread::Builder::new()
            .name("oltty-pty-read".into())
            .spawn(move || {
                let mut buffer = [0u8; 16384];
                loop {
                    match reader.read(&mut buffer) {
                        Ok(0) => {
                            let _ = output.send_blocking(Output::Eof);
                            break;
                        }
                        Ok(len) => {
                            if output
                                .send_blocking(Output::Bytes(buffer[..len].to_vec()))
                                .is_err()
                            {
                                break;
                            }
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                        Err(error) => {
                            // Unix PTYs commonly return EIO after the slave closes.
                            if !(cfg!(unix) && error.raw_os_error() == Some(5)) {
                                let _ = output.send_blocking(Output::Error(error.to_string()));
                            }
                            let _ = output.send_blocking(Output::Eof);
                            break;
                        }
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok((session, receiver))
    }

    fn send(&self, command: Command) -> Result<(), String> {
        self.commands
            .try_send(command)
            .map_err(|e| format!("PTY input queue: {e}"))
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // Closing a pane terminates its shell. Do not block the UI on kill/wait;
        // the wait worker reaps the child. This does not promise descendant-tree cleanup.
        if let Some(mut killer) = self.killer.take() {
            let _ = thread::Builder::new()
                .name("oltty-pty-close".into())
                .spawn(move || {
                    let _ = killer.kill();
                });
        }
    }
}

struct PendingSession {
    shell: String,
    command: Option<String>,
    cwd: PathBuf,
    scheduled: bool,
}

struct GridLayout {
    size: PtySize,
    metrics: (f32, f32),
}

impl GridLayout {
    fn measure(
        width: f32,
        height: f32,
        cell_width: f32,
        line_height: f32,
        scale: f32,
    ) -> Option<Self> {
        if [width, height, cell_width, line_height, scale]
            .iter()
            .any(|value| !value.is_finite() || *value <= 0.)
            || width < cell_width
            || height < line_height
        {
            return None;
        }
        let metrics = (cell_width * scale, line_height * scale);
        if !metrics.0.is_finite()
            || !metrics.1.is_finite()
            || metrics.0.round() < 1.
            || metrics.1.round() < 1.
        {
            return None;
        }
        Some(Self {
            size: PtySize {
                cols: (width / cell_width).floor().clamp(1., 1000.) as u16,
                rows: (height / line_height).floor().clamp(1., 1000.) as u16,
                pixel_width: (width * scale).round().clamp(0., u16::MAX as f32) as u16,
                pixel_height: (height * scale).round().clamp(0., u16::MAX as f32) as u16,
            },
            metrics,
        })
    }
}

#[derive(Clone)]
struct TerminalScrollHandle(Rc<StateCell<TerminalScrollState>>);

#[derive(Clone, Copy, Default)]
struct TerminalScrollState {
    // Vertical track limits follow the grid; horizontal placement follows the panel.
    bounds: Bounds<Pixels>,
    panel_bounds: Option<Bounds<Pixels>>,
    info: vt::ScrollInfo,
    line_height: f32,
    requested_row: Option<u64>,
}

impl TerminalScrollHandle {
    fn new(info: vt::ScrollInfo, line_height: f32) -> Self {
        Self(Rc::new(StateCell::new(TerminalScrollState {
            info,
            line_height,
            ..TerminalScrollState::default()
        })))
    }

    fn update(&self, info: vt::ScrollInfo, bounds: Bounds<Pixels>, line_height: f32) {
        let mut state = self.0.get();
        state.info = info;
        state.bounds = bounds;
        state.line_height = line_height;
        self.0.set(state);
    }

    fn set_panel_bounds(&self, bounds: Bounds<Pixels>) {
        let mut state = self.0.get();
        state.panel_bounds = Some(bounds);
        self.0.set(state);
    }

    fn take_requested_row(&self) -> Option<u64> {
        let mut state = self.0.get();
        let row = state.requested_row.take();
        self.0.set(state);
        row
    }
}

impl ScrollbarHandle for TerminalScrollHandle {
    fn viewport_bounds(&self) -> Bounds<Pixels> {
        let state = self.0.get();
        let mut bounds = state.bounds;
        if let Some(panel) = state.panel_bounds {
            let right = panel.origin.x + panel.size.width
                - px(crate::appearance::PANEL_SCROLLBAR_RIGHT_INSET);
            bounds.size.width = (right - bounds.origin.x).max(px(0.));
        }
        bounds
    }

    fn offset(&self) -> Point<Pixels> {
        let state = self.0.get();
        let row = state
            .requested_row
            .unwrap_or(state.info.offset)
            .min(state.info.total.saturating_sub(state.info.len));
        point(px(0.), px(-(row as f32) * state.line_height.max(1.)))
    }

    fn set_offset(&self, offset: Point<Pixels>) {
        let y = f32::from(offset.y);
        if !y.is_finite() {
            return;
        }
        let mut state = self.0.get();
        let max = state.info.total.saturating_sub(state.info.len);
        let row = (-y / state.line_height.max(1.))
            .round()
            .clamp(0., max as f32) as u64;
        state.requested_row = (row != state.info.offset).then_some(row);
        self.0.set(state);
        // The built-in scrollbar notifies the containing view. Apply this row
        // in Terminal::render, never mutate VT from scrollbar paint callbacks.
    }

    fn content_size(&self) -> Size<Pixels> {
        let state = self.0.get();
        let viewport = self.viewport_bounds();
        let extra_rows = state.info.total.saturating_sub(state.info.len);
        size(
            viewport.size.width,
            viewport.size.height + px(extra_rows as f32 * state.line_height.max(1.)),
        )
    }
}

pub struct Terminal {
    engine: Engine,
    macos_option_as_alt: MacosOptionAsAlt,
    session: Option<Session>,
    pending_session: Option<PendingSession>,
    layout_size: Option<PtySize>,
    focus: FocusHandle,
    snapshot: Snapshot,
    grid: (u16, u16),
    metrics: (f32, f32),
    line_height: f32,
    theme: Option<(Color, Color)>,
    bounds: Bounds<Pixels>,
    marked: String,
    marked_selection: Range<usize>,
    scroll_remainder: f32,
    scrollbar: TerminalScrollHandle,
    selection_dragging: bool,
    selection_pointer: Option<Point<Pixels>>,
    selection_tick: Option<SelectionTick>,
    error: Option<String>,
    exited: bool,
    _selection_scroll_task: Option<Task<()>>,
    _output_task: Option<Task<()>>,
}

#[derive(Clone, Copy)]
struct SelectionTick {
    x: u16,
    y: u16,
    xpos: f64,
    ypos: f64,
    geometry: vt::SelectionGeometry,
}

pub enum TerminalEvent {
    MetadataChanged,
    Exited,
}
impl EventEmitter<TerminalEvent> for Terminal {}

impl Terminal {
    pub fn spawn<V: 'static>(
        shell: &str,
        command: Option<&str>,
        cwd: &Path,
        macos_option_as_alt: MacosOptionAsAlt,
        cx: &mut Context<V>,
    ) -> Result<Entity<Self>, String> {
        let mut engine = Engine::new(80, 24)?;
        engine.set_cwd(&cwd.to_string_lossy())?;
        engine.colors(
            from_theme(cx.theme().foreground),
            from_theme(rgb(crate::appearance::PANEL_BACKGROUND).into()),
        )?;
        let snapshot = engine.snapshot()?;
        let line_height = grid_line_height(cx.theme().mono_font_size);
        let scrollbar = TerminalScrollHandle::new(snapshot.scrollbar, line_height);
        let pending_session = PendingSession {
            shell: shell.into(),
            command: command.map(Into::into),
            cwd: cwd.into(),
            scheduled: false,
        };
        Ok(cx.new(move |cx| Self {
            engine,
            macos_option_as_alt,
            session: None,
            pending_session: Some(pending_session),
            layout_size: None,
            focus: cx.focus_handle(),
            snapshot,
            grid: (80, 24),
            metrics: (0., 0.),
            line_height,
            theme: None,
            bounds: Bounds::default(),
            marked: String::new(),
            marked_selection: 0..0,
            scroll_remainder: 0.,
            scrollbar,
            selection_dragging: false,
            selection_pointer: None,
            selection_tick: None,
            error: None,
            exited: false,
            _selection_scroll_task: None,
            _output_task: None,
        }))
    }

    pub fn set_macos_option_as_alt(&mut self, value: MacosOptionAsAlt) {
        self.macos_option_as_alt = value;
    }

    fn start_session(&mut self, cx: &mut Context<Self>) {
        let Some(size) = self.layout_size else {
            // A later prepaint invalidated the layout. Wait for a valid one,
            // not an arbitrary timeout or a previously measured placeholder.
            if let Some(pending) = &mut self.pending_session {
                pending.scheduled = false;
            }
            return;
        };
        let Some(pending) = self.pending_session.take() else {
            return;
        };
        // Consuming the request makes launch one-shot, including on failure.
        // The blank VT has already been resized to exactly this PTY grid.
        match Session::spawn(
            &pending.shell,
            pending.command.as_deref(),
            &pending.cwd,
            size,
        ) {
            Ok((session, output)) => {
                self.session = Some(session);
                self._output_task = Some(cx.spawn(async move |this, cx| {
                    while let Ok(message) = output.recv().await {
                        let exited = matches!(message, Output::Exited);
                        if this
                            .update(cx, |terminal: &mut Self, cx| {
                                match message {
                                    Output::Bytes(bytes) => {
                                        let previous_cwd = terminal.snapshot.cwd.clone();
                                        let previous_background = terminal.snapshot.background;
                                        let replies = terminal.engine.feed(&bytes);
                                        terminal.write(replies);
                                        terminal.refresh();
                                        if terminal.snapshot.cwd != previous_cwd
                                            || terminal.snapshot.background != previous_background
                                        {
                                            cx.emit(TerminalEvent::MetadataChanged);
                                        }
                                    }
                                    Output::Error(error) => terminal.error = Some(error),
                                    // Stream closure and process termination are
                                    // independent, especially under ConPTY.
                                    Output::Eof => {}
                                    Output::Exited => {
                                        terminal.exited = true;
                                        cx.emit(TerminalEvent::Exited);
                                    }
                                }
                                cx.notify();
                            })
                            .is_err()
                        {
                            break;
                        }
                        if exited {
                            break;
                        }
                    }
                }));
            }
            Err(error) => self.error = Some(format!("无法启动终端：{error}")),
        }
        cx.notify();
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        cx.notify();
    }

    pub fn cwd(&self) -> &str {
        &self.snapshot.cwd
    }

    pub fn background_color(&self) -> Hsla {
        color(self.snapshot.background).opacity(crate::appearance::PANEL_OPACITY)
    }

    pub fn set_scrollbar_bounds(&self, bounds: Bounds<Pixels>) {
        self.scrollbar.set_panel_bounds(bounds);
    }

    fn write(&mut self, bytes: Vec<u8>) {
        if !bytes.is_empty() && !self.exited {
            if let Some(session) = &self.session {
                if let Err(error) = session.send(Command::Write(bytes)) {
                    self.error = Some(error);
                }
            }
        }
    }

    fn refresh(&mut self) {
        match self.engine.snapshot() {
            Ok(snapshot) => self.snapshot = snapshot,
            Err(error) => self.error = Some(error),
        }
        self.scrollbar
            .update(self.snapshot.scrollbar, self.bounds, self.line_height);
    }

    fn clear_selection(&mut self) {
        // User input/clicks must not be followed by an older scrollbar request.
        let _ = self.scrollbar.take_requested_row();
        self._selection_scroll_task = None;
        self.selection_dragging = false;
        self.selection_pointer = None;
        self.selection_tick = None;
        if let Err(error) = self.engine.clear_selection() {
            self.error = Some(error);
        }
    }

    fn selection_position(
        &self,
        position: Point<Pixels>,
        window: &Window,
    ) -> Option<(u16, u16, f64, f64)> {
        let width = self.metrics.0 / window.scale_factor();
        if width <= 0. || self.line_height <= 0. {
            return None;
        }
        let local = position - self.bounds.origin;
        let x = f32::from(local.x);
        let y = f32::from(local.y);
        let column = (x / width).floor().clamp(0., f32::from(self.grid.0 - 1)) as u16;
        let row = (y / self.line_height)
            .floor()
            .clamp(0., f32::from(self.grid.1 - 1)) as u16;
        let scale = f64::from(window.scale_factor());
        Some((column, row, f64::from(x) * scale, f64::from(y) * scale))
    }

    fn selection_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.bounds.contains(&event.position) {
            return;
        }
        let Some((x, y, xpos, ypos)) = self.selection_position(event.position, window) else {
            return;
        };
        self.focus.focus(window, cx);
        if event.modifiers.shift && event.click_count == 1 {
            match self.engine.can_extend_selection() {
                Ok(true) => {
                    self.selection_dragging = true;
                    self.selection_pointer = Some(event.position);
                    self.update_selection_drag(event.position, window, cx);
                    window.prevent_default();
                    cx.notify();
                    return;
                }
                Ok(false) => {}
                Err(error) => {
                    self.error = Some(error);
                    cx.notify();
                    return;
                }
            }
        }
        match self
            .engine
            .begin_selection(x, y, xpos, ypos, event.click_count)
        {
            Ok(()) => {
                self.selection_dragging = true;
                self.selection_pointer = Some(event.position);
            }
            Err(error) => {
                self.selection_dragging = false;
                self.selection_pointer = None;
                self.selection_tick = None;
                self.engine.reset_selection_gesture();
                self.error = Some(error);
            }
        }
        self.refresh();
        // Keep bubbling: the parent pane updates the workspace's active pane.
        window.prevent_default();
        cx.notify();
    }

    fn update_selection_drag(
        &mut self,
        position: Point<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some((x, y, xpos, ypos)) = self.selection_position(position, window) else {
            return;
        };
        self.selection_pointer = Some(position);
        let geometry = vt::SelectionGeometry {
            columns: u32::from(self.grid.0),
            cell_width: self.metrics.0.round().max(1.) as u32,
            padding_left: 0,
            screen_height: (f32::from(self.bounds.size.height) * window.scale_factor())
                .round()
                .max(1.) as u32,
        };
        self.selection_tick = Some(SelectionTick {
            x,
            y,
            xpos,
            ypos,
            geometry,
        });
        if let Err(error) = self.engine.drag_selection(x, y, xpos, ypos, geometry) {
            self.error = Some(error);
            self.cancel_selection_drag();
        } else {
            self.sync_selection_autoscroll(cx);
        }
        self.refresh();
    }

    fn finish_selection_drag(&mut self, position: Point<Pixels>, window: &Window) {
        self._selection_scroll_task = None;
        if let Some((x, y, _, _)) = self.selection_position(position, window) {
            if let Err(error) = self.engine.release_selection(x, y) {
                self.error = Some(error);
                self.engine.reset_selection_gesture();
            }
        }
        self.selection_dragging = false;
        self.selection_pointer = None;
        self.selection_tick = None;
    }

    fn cancel_selection_drag(&mut self) {
        self._selection_scroll_task = None;
        self.selection_dragging = false;
        self.selection_pointer = None;
        self.selection_tick = None;
        self.engine.reset_selection_gesture();
    }

    fn sync_selection_autoscroll(&mut self, cx: &mut Context<Self>) {
        match self.engine.selection_autoscroll_active() {
            Ok(true) if self._selection_scroll_task.is_none() => self.schedule_selection_scroll(cx),
            Ok(true) => {}
            Ok(false) => self._selection_scroll_task = None,
            Err(error) => {
                self.error = Some(error);
                self.cancel_selection_drag();
            }
        }
    }

    fn schedule_selection_scroll(&mut self, cx: &mut Context<Self>) {
        let timer = cx.background_executor().timer(Duration::from_millis(15));
        self._selection_scroll_task = Some(cx.spawn(async move |this, cx| {
            timer.await;
            let _ = this.update(cx, |terminal, cx| terminal.selection_scroll_tick(cx));
        }));
    }

    fn selection_scroll_tick(&mut self, cx: &mut Context<Self>) {
        if !self.selection_dragging {
            self._selection_scroll_task = None;
            return;
        }
        let Some(tick) = self.selection_tick else {
            self.cancel_selection_drag();
            return;
        };
        if let Err(error) =
            self.engine
                .autoscroll_selection(tick.x, tick.y, tick.xpos, tick.ypos, tick.geometry)
        {
            self.error = Some(error);
            self.cancel_selection_drag();
            cx.notify();
            return;
        }
        self.refresh();
        match self.engine.selection_autoscroll_active() {
            Ok(true) => self.schedule_selection_scroll(cx),
            Ok(false) => self._selection_scroll_task = None,
            Err(error) => {
                self.error = Some(error);
                self.cancel_selection_drag();
            }
        }
        cx.notify();
    }

    fn copy_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.engine.selected_text() {
            Ok(Some(text)) if !text.is_empty() => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
            }
            Ok(_) => {} // No selection: leave clipboard and shell untouched.
            Err(error) => self.error = Some(error),
        }
        cx.stop_propagation();
        window.prevent_default();
        cx.notify();
    }

    fn resize(
        &mut self,
        bounds: Bounds<Pixels>,
        cell_width: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.bounds = bounds;
        self.scrollbar
            .update(self.snapshot.scrollbar, bounds, self.line_height);
        self.layout_size = None;
        // These are the canvas's final content bounds from GPUI prepaint,
        // after pane padding, split layout and font measurement, not window bounds.
        let Some(layout) = GridLayout::measure(
            f32::from(bounds.size.width),
            f32::from(bounds.size.height),
            cell_width,
            self.line_height,
            window.scale_factor(),
        ) else {
            return; // Don't turn zero/placeholder bounds into a fake 1x1 grid.
        };
        let size = layout.size;
        if self.grid != (size.cols, size.rows) || self.metrics != layout.metrics {
            if let Err(error) = self.engine.resize(
                size.cols,
                size.rows,
                layout.metrics.0.round() as u32,
                layout.metrics.1.round() as u32,
            ) {
                self.error = Some(error);
                return;
            }
            let replies = self.engine.take_replies();
            self.write(replies);
            if let Some(session) = &self.session {
                // Retry on a later layout if the resize could not be queued.
                if let Err(error) = session.send(Command::Resize(size)) {
                    self.error = Some(error);
                    return;
                }
            }
            self.grid = (size.cols, size.rows);
            self.metrics = layout.metrics;
            self.refresh();
        }
        self.layout_size = Some(size);
        if let Some(pending) = &mut self.pending_session {
            if !pending.scheduled {
                pending.scheduled = true;
                let view = cx.weak_entity();
                // Finish the current layout/effect cycle first. If prepaint
                // runs again, launch reads its latest validated size instead.
                cx.defer(move |cx| {
                    let _ = view.update(cx, |terminal, cx| terminal.start_session(cx));
                });
            }
        }
    }

    fn send_tab(&mut self, shift: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.marked.is_empty() {
            return;
        }
        // Let Ghostty encode Tab using the terminal's current keyboard mode,
        // rather than traversing UI focus or committing a literal input string.
        match self.engine.key(
            vt::key_code("tab"),
            u16::from(shift),
            "",
            0,
            false,
            self.macos_option_as_alt as i32,
        ) {
            Ok(bytes) => {
                self.clear_selection();
                self.engine.scroll_to_bottom();
                self.write(bytes);
                self.refresh();
            }
            Err(error) => self.error = Some(error),
        }
        cx.stop_propagation();
        window.prevent_default();
        cx.notify();
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let stroke = &event.keystroke;
        // The terminal-local copy action consumes only this shortcut. Ctrl-C
        // remains a key-encoder input (SIGINT) even when there is a selection.
        if stroke.key == "c"
            && !stroke.modifiers.alt
            && if cfg!(target_os = "macos") {
                stroke.modifiers.platform && !stroke.modifiers.control && !stroke.modifiers.shift
            } else {
                stroke.modifiers.control && stroke.modifiers.shift && !stroke.modifiers.platform
            }
        {
            return;
        }
        let paste = stroke.key == "v"
            && if cfg!(target_os = "macos") {
                stroke.modifiers.platform
            } else {
                stroke.modifiers.control && stroke.modifiers.shift
            };
        if paste {
            if let Some(item) = cx.read_from_clipboard() {
                self.paste(item, window, cx);
            }
            cx.stop_propagation();
            window.prevent_default();
            return;
        }
        // Let workspace bindings and native text input run. Text is committed
        // via EntityInputHandler, not both here and through the IME.
        let workspace_binding = !cfg!(target_os = "macos")
            && stroke.modifiers.control
            && ((stroke.modifiers.shift && matches!(stroke.key.as_str(), "t" | "w" | "d" | "q"))
                || (stroke.modifiers.alt && stroke.key == "right"));
        if stroke.modifiers.platform
            || workspace_binding
            || (stroke.modifiers.control && stroke.key == "tab")
        {
            return;
        }
        if !self.marked.is_empty() {
            return;
        }
        let right_option =
            cfg!(target_os = "macos") && stroke.modifiers.alt && right_option_is_down();
        let option_as_alt = cfg!(target_os = "macos")
            && stroke.modifiers.alt
            && self.macos_option_as_alt.applies(right_option);
        let key = vt::key_code(&stroke.key);
        let special = matches!(key, 53 | 58 | 64 | 68..=78 | 120..=145);
        // ElementInputHandler does not expose InputHandler's macOS
        // apple_press_and_hold_enabled opt-out. Consume printable repeat events
        // here before AppKit routes them to its accent/press-and-hold UI.
        // Initial presses and IME-owned events still use native text input;
        // special keys and Ctrl combinations keep the VT repeat encoder path.
        if cfg!(target_os = "macos")
            && event.is_held
            && !event.prefer_character_input
            && !stroke.modifiers.control
            && !option_as_alt
            && !special
            && let Some(text) = stroke.key_char.as_deref()
            && !text.is_empty()
            && text.chars().all(|character| !character.is_control())
        {
            self.replace_text_in_range(None, text, window, cx);
            cx.stop_propagation();
            window.prevent_default();
            return;
        }
        if event.prefer_character_input && stroke.key != "tab" && !option_as_alt {
            return;
        }
        if !special
            && !stroke.modifiers.control
            && (!stroke.modifiers.alt || (cfg!(target_os = "macos") && !option_as_alt))
        {
            return;
        }
        let mods = u16::from(stroke.modifiers.shift)
            | (u16::from(stroke.modifiers.control) << 1)
            | (u16::from(stroke.modifiers.alt) << 2)
            | (u16::from(right_option) << 8); // GHOSTTY_MODS_ALT_SIDE
        // key_char already includes Option's character transformation (e.g. ß).
        // Alt input needs the base character, with Shift but without Option.
        let text = if special {
            String::new()
        } else if option_as_alt {
            match stroke.key.as_str() {
                "space" => " ".into(),
                _ if stroke.key.chars().count() == 1 => {
                    if stroke.modifiers.shift {
                        stroke.key.to_ascii_uppercase()
                    } else {
                        stroke.key.clone()
                    }
                }
                _ => String::new(),
            }
        } else {
            stroke.key_char.clone().unwrap_or_default()
        };
        let unshifted = stroke
            .key
            .chars()
            .next()
            .filter(|_| stroke.key.chars().count() == 1)
            .map(u32::from)
            .unwrap_or(0);
        match self.engine.key(
            key,
            mods,
            &text,
            unshifted,
            event.is_held,
            self.macos_option_as_alt as i32,
        ) {
            Ok(bytes) => {
                self.clear_selection();
                self.engine.scroll_to_bottom();
                self.write(bytes);
                self.refresh();
            }
            Err(error) => self.error = Some(error),
        }
        cx.stop_propagation();
        window.prevent_default();
        cx.notify();
    }

    fn cursor_bounds(&self, cell_width: f32) -> Bounds<Pixels> {
        let (x, y) = self.snapshot.cursor.unwrap_or((0, 0));
        Bounds::new(
            self.bounds.origin
                + point(
                    px(f32::from(x) * cell_width),
                    px(f32::from(y) * self.line_height),
                ),
            size(
                px(cell_width * f32::from(self.snapshot.cursor_columns.max(1))),
                px(self.line_height),
            ),
        )
    }
}

fn color(color: Color) -> Hsla {
    rgb((u32::from(color.r) << 16) | (u32::from(color.g) << 8) | u32::from(color.b)).into()
}
fn from_theme(color: Hsla) -> Color {
    let value = color.to_rgb();
    Color {
        r: (value.r * 255.).round() as u8,
        g: (value.g * 255.).round() as u8,
        b: (value.b * 255.).round() as u8,
    }
}
fn text_run(text: &str, foreground: Hsla, typeface: &Font) -> TextRun {
    TextRun {
        len: text.len(),
        font: typeface.clone(),
        color: foreground,
        background_color: None,
        underline: None,
        strikethrough: None,
    }
}

fn cell_text_run(cell: &vt::Cell, foreground: Hsla, typeface: &Font) -> TextRun {
    let mut run = text_run(&cell.text, foreground, typeface);
    if cell.bold {
        run.font.weight = FontWeight::BOLD;
    }
    if cell.italic {
        run.font.style = FontStyle::Italic;
    }
    run
}

fn paint_cell_decorations(
    cell: &vt::Cell,
    origin: Point<Pixels>,
    width: f32,
    line_height: f32,
    foreground: Hsla,
    window: &mut Window,
) {
    if cell.underline {
        window.paint_quad(fill(
            Bounds::new(
                origin + point(px(0.), px(line_height - 2.)),
                size(px(width), px(1.)),
            ),
            foreground,
        ));
    }
    if cell.strikethrough {
        window.paint_quad(fill(
            Bounds::new(
                origin + point(px(0.), px(line_height / 2.)),
                size(px(width), px(1.)),
            ),
            foreground,
        ));
    }
}

fn grid_line_height(font_size: Pixels) -> f32 {
    // Restore the spacing used before the line-height experiments.
    (f32::from(font_size) * 1.2).ceil()
}

impl Render for Terminal {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(row) = self.scrollbar.take_requested_row() {
            if let Err(error) = self.engine.scroll_to_row(row) {
                self.error = Some(error);
            }
            self.refresh();
        }
        let typeface = font(cx.theme().mono_font_family.clone());
        let measure_font = typeface.clone();
        let font_size = f32::from(cx.theme().mono_font_size);
        let line_height = grid_line_height(px(font_size));
        self.line_height = line_height;
        self.scrollbar
            .update(self.snapshot.scrollbar, self.bounds, line_height);
        let theme = (
            from_theme(cx.theme().foreground),
            // The VT default background belongs to the panel surface, not the
            // window frame. Keep OSC overrides handled by the VT engine.
            from_theme(rgb(crate::appearance::PANEL_BACKGROUND).into()),
        );
        if self.theme != Some(theme) {
            let previous_background = self.snapshot.background;
            if let Err(error) = self.engine.colors(theme.0, theme.1) {
                self.error = Some(error);
            } else {
                self.theme = Some(theme);
            }
            self.refresh();
            if self.snapshot.background != previous_background {
                cx.emit(TerminalEvent::MetadataChanged);
            }
        }
        let view = cx.entity();
        let painter = view.clone();
        let mut root = div()
            .id("terminal-grid")
            .key_context("OlttyTerminal")
            .relative()
            .size_full()
            // The pane still fills its split. Only the character grid is
            // inset; its measured bounds also drive PTY size and IME geometry.
            .p(px(6.))
            .overflow_hidden()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::selection_mouse_down))
            .on_action(cx.listener(|terminal, _: &TerminalCopy, window, cx| {
                terminal.copy_selection(window, cx);
            }))
            .on_action(cx.listener(|terminal, _: &TerminalTab, window, cx| {
                terminal.send_tab(false, window, cx);
            }))
            .on_action(cx.listener(|terminal, _: &TerminalBackTab, window, cx| {
                terminal.send_tab(true, window, cx);
            }))
            .on_scroll(cx.listener(|terminal, event: &ScrollEvent, window, cx| {
                let delta = match event.delta {
                    ScrollDelta::Pixels(delta) => f32::from(delta.y) / terminal.line_height,
                    ScrollDelta::Lines(delta) => delta.y,
                };
                terminal.scroll_remainder -= delta;
                let lines = terminal.scroll_remainder.trunc() as isize;
                terminal.scroll_remainder -= lines as f32;
                if lines != 0 {
                    let local = event.position - terminal.bounds.origin;
                    let scale = window.scale_factor();
                    let position = (f32::from(local.x) * scale, f32::from(local.y) * scale);
                    let screen = (
                        (f32::from(terminal.bounds.size.width) * scale).round() as u32,
                        (f32::from(terminal.bounds.size.height) * scale).round() as u32,
                    );
                    let cell = (
                        terminal.metrics.0.round() as u32,
                        terminal.metrics.1.round() as u32,
                    );
                    let mods = u16::from(event.modifiers.shift)
                        | (u16::from(event.modifiers.control) << 1)
                        | (u16::from(event.modifiers.alt) << 2);
                    let mut encoded = Vec::new();
                    for _ in 0..lines.unsigned_abs() {
                        match terminal
                            .engine
                            .mouse_scroll(lines < 0, mods, position, screen, cell)
                        {
                            Ok(bytes) => encoded.extend(bytes),
                            Err(error) => {
                                terminal.error = Some(error);
                                break;
                            }
                        }
                    }
                    if encoded.is_empty() {
                        for _ in 0..lines.unsigned_abs() {
                            match terminal.engine.alternate_scroll(lines < 0) {
                                Ok(bytes) => encoded.extend(bytes),
                                Err(error) => {
                                    terminal.error = Some(error);
                                    break;
                                }
                            }
                        }
                    }
                    if encoded.is_empty() {
                        terminal.engine.scroll(lines);
                        if terminal.selection_dragging {
                            if let Some(position) = terminal.selection_pointer {
                                terminal.update_selection_drag(position, window, cx);
                            }
                        } else {
                            terminal.refresh();
                        }
                    } else {
                        terminal.clear_selection();
                        terminal.write(encoded);
                    }
                    cx.notify();
                }
                cx.stop_propagation();
            }))
            .child(
                canvas(
                    move |bounds, window, cx| {
                        let run = text_run("M", color(theme.0), &measure_font);
                        let measured_width = f32::from(
                            window
                                .text_system()
                                .shape_line("M".into(), px(font_size), &[run], None)
                                .width,
                        );
                        let scale = window.scale_factor();
                        let width = if measured_width.is_finite()
                            && measured_width > 0.
                            && scale.is_finite()
                            && scale > 0.
                        {
                            (measured_width * scale).round().max(1.) / scale
                        } else {
                            // An unavailable font measurement is not a 1px cell.
                            // GridLayout will leave the shell pending in this case.
                            0.
                        };
                        view.update(cx, |terminal, cx| {
                            terminal.resize(bounds, width, window, cx);
                            (
                                terminal.snapshot.clone(),
                                width,
                                terminal.focus.clone(),
                                terminal.marked.clone(),
                            )
                        })
                    },
                    move |bounds, (snapshot, width, focus, marked), window, cx| {
                        window.handle_input(
                            &focus,
                            ElementInputHandler::new(bounds, painter.clone()),
                            cx,
                        );
                        // Window listeners keep the original drag owner even
                        // outside its pane; a release outside must end the drag.
                        // Register in paint only, as required by GPUI.
                        let moving = painter.downgrade();
                        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                            if phase != DispatchPhase::Capture {
                                return;
                            }
                            let _ = moving.update(cx, |terminal, cx| {
                                if !terminal.selection_dragging {
                                    return;
                                }
                                if event.dragging() {
                                    terminal.update_selection_drag(event.position, window, cx);
                                } else {
                                    terminal.finish_selection_drag(event.position, window);
                                }
                                cx.notify();
                            });
                        });
                        let releasing = painter.downgrade();
                        window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                            if phase != DispatchPhase::Capture || event.button != MouseButton::Left
                            {
                                return;
                            }
                            let _ = releasing.update(cx, |terminal, cx| {
                                if terminal.selection_dragging {
                                    terminal.update_selection_drag(event.position, window, cx);
                                    terminal.finish_selection_drag(event.position, window);
                                    cx.notify();
                                }
                            });
                        });
                        window.with_content_mask(Some(ContentMask { bounds }), |window| {
                            // The parent island owns the default background;
                            // drawing it again would compound its opacity.
                            // Background pass first: wide graphemes may extend into
                            // the next cell and must not be erased by its background.
                            for (y, row) in snapshot.rows.iter().enumerate() {
                                for (x, cell) in row.iter().enumerate() {
                                    if cell.selected || cell.has_background {
                                        let origin = bounds.origin
                                            + point(
                                                px(x as f32 * width),
                                                px(y as f32 * line_height),
                                            );
                                        window.paint_quad(fill(
                                            Bounds::new(origin, size(px(width), px(line_height))),
                                            if cell.selected {
                                                rgb(crate::appearance::SELECTION_BACKGROUND).into()
                                            } else {
                                                color(cell.background)
                                            },
                                        ));
                                    }
                                }
                            }
                            for (y, row) in snapshot.rows.iter().enumerate() {
                                for (x, cell) in row.iter().enumerate() {
                                    let origin = bounds.origin
                                        + point(px(x as f32 * width), px(y as f32 * line_height));
                                    let foreground = if cell.selected {
                                        rgb(crate::appearance::SELECTION_FOREGROUND).into()
                                    } else {
                                        color(cell.foreground).opacity(if cell.faint {
                                            0.5
                                        } else {
                                            1.
                                        })
                                    };
                                    if !cell.text.is_empty() {
                                        let run = cell_text_run(cell, foreground, &typeface);
                                        let line = window.text_system().shape_line(
                                            cell.text.clone().into(),
                                            px(font_size),
                                            &[run],
                                            None,
                                        );
                                        let _ = line.paint(
                                            origin,
                                            px(line_height),
                                            TextAlign::Left,
                                            None,
                                            window,
                                            cx,
                                        );
                                    }
                                    paint_cell_decorations(
                                        cell,
                                        origin,
                                        width,
                                        line_height,
                                        foreground,
                                        window,
                                    );
                                }
                            }
                            if let Some((x, y)) = snapshot.cursor {
                                let columns = usize::from(snapshot.cursor_columns.max(1));
                                let cursor_width = width * columns as f32;
                                let origin = bounds.origin
                                    + point(
                                        px(f32::from(x) * width),
                                        px(f32::from(y) * line_height),
                                    );
                                let hollow =
                                    !focus.is_focused(window) || snapshot.cursor_style == 3;
                                let cursor = match if hollow { 3 } else { snapshot.cursor_style } {
                                    0 => Bounds::new(origin, size(px(2.), px(line_height))),
                                    2 => Bounds::new(
                                        origin + point(px(0.), px(line_height - 2.)),
                                        size(px(cursor_width), px(2.)),
                                    ),
                                    _ => {
                                        Bounds::new(origin, size(px(cursor_width), px(line_height)))
                                    }
                                };
                                // Don't cover selected text with a solid block cursor.
                                let cursor_selected =
                                    snapshot.rows.get(usize::from(y)).is_some_and(|row| {
                                        row.iter()
                                            .skip(usize::from(x))
                                            .take(columns)
                                            .any(|cell| cell.selected)
                                    });
                                if hollow {
                                    window.paint_quad(outline(
                                        cursor,
                                        color(snapshot.cursor_color),
                                        BorderStyle::default(),
                                    ));
                                } else if !cursor_selected {
                                    window.paint_quad(fill(cursor, color(snapshot.cursor_color)));
                                    if snapshot.cursor_style == 1
                                        && let Some(row) = snapshot.rows.get(usize::from(y))
                                    {
                                        // A solid block must not erase its glyph. Repaint
                                        // with the terminal background as cursor text color,
                                        // clipped to the complete one-/two-column block.
                                        // Include the previous cell for glyph overhang,
                                        // without recoloring pixels outside the cursor.
                                        window.with_content_mask(
                                            Some(ContentMask { bounds: cursor }),
                                            |window| {
                                                let foreground = color(snapshot.background);
                                                for column in usize::from(x).saturating_sub(1)
                                                    ..=usize::from(x) + columns - 1
                                                {
                                                    let Some(cell) = row.get(column) else {
                                                        continue;
                                                    };
                                                    let origin = bounds.origin
                                                        + point(
                                                            px(column as f32 * width),
                                                            px(f32::from(y) * line_height),
                                                        );
                                                    if !cell.text.is_empty() {
                                                        let run = cell_text_run(
                                                            cell, foreground, &typeface,
                                                        );
                                                        let line = window.text_system().shape_line(
                                                            cell.text.clone().into(),
                                                            px(font_size),
                                                            &[run],
                                                            None,
                                                        );
                                                        let _ = line.paint(
                                                            origin,
                                                            px(line_height),
                                                            TextAlign::Left,
                                                            None,
                                                            window,
                                                            cx,
                                                        );
                                                    }
                                                    paint_cell_decorations(
                                                        cell,
                                                        origin,
                                                        width,
                                                        line_height,
                                                        foreground,
                                                        window,
                                                    );
                                                }
                                            },
                                        );
                                    }
                                }
                                if !marked.is_empty() {
                                    let run =
                                        text_run(&marked, color(snapshot.cursor_color), &typeface);
                                    let line = window.text_system().shape_line(
                                        marked.into(),
                                        px(font_size),
                                        &[run],
                                        None,
                                    );
                                    let _ = line.paint(
                                        origin,
                                        px(line_height),
                                        TextAlign::Left,
                                        None,
                                        window,
                                        cx,
                                    );
                                }
                            }
                        });
                    },
                )
                .size_full(),
            )
            .child(
                Scrollbar::vertical(&self.scrollbar)
                    .id("terminal-history-scrollbar")
                    .mode(ScrollbarMode::Hover)
                    .styles(|styles| {
                        // Split axes through viewport bounds: grid top/bottom,
                        // panel right minus a small gap. No extra vertical inset.
                        let radius = px(crate::appearance::PANEL_SCROLLBAR_RADIUS);
                        styles
                            .thumb(|style| style.inset(px(0.)).radius(radius))
                            .thumb_hover(|style| style.inset(px(0.)).radius(radius))
                            .thumb_active(|style| style.inset(px(0.)).radius(radius))
                    }),
            );
        if let Some(message) = self
            .error
            .as_deref()
            .or(self.exited.then_some("shell 已退出"))
        {
            root = root.child(
                div()
                    .absolute()
                    .top_1()
                    .left_1()
                    .text_size(cx.theme().mono_font_size)
                    .text_color(cx.theme().danger)
                    .child(message.to_string()),
            );
        }
        root
    }
}

impl EntityInputHandler for Terminal {
    fn paste(&mut self, item: ClipboardItem, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = item.text() {
            match self.engine.paste(&text) {
                Ok(bytes) => {
                    self.clear_selection();
                    self.engine.scroll_to_bottom();
                    self.write(bytes);
                    self.refresh();
                }
                Err(error) => self.error = Some(error),
            }
            cx.notify();
        }
    }
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let text: Vec<u16> = self.marked.encode_utf16().collect();
        let range = range.start.min(text.len())..range.end.min(text.len());
        *adjusted = Some(range.clone());
        Some(String::from_utf16_lossy(text.get(range)?))
    }
    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.marked_selection.clone(),
            reversed: false,
        })
    }
    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        (!self.marked.is_empty()).then(|| 0..self.marked.encode_utf16().count())
    }
    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.marked.clear();
        self.marked_selection = 0..0;
        cx.notify();
    }
    fn replace_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.marked.clear();
        self.marked_selection = 0..0;
        self.clear_selection();
        self.engine.scroll_to_bottom();
        self.write(text.as_bytes().to_vec());
        self.refresh();
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }
    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selection: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut current: Vec<u16> = self.marked.encode_utf16().collect();
        let range = range.unwrap_or(0..current.len());
        let start = range.start.min(current.len());
        let end = range.end.max(start).min(current.len());
        current.splice(start..end, text.encode_utf16());
        self.marked = String::from_utf16_lossy(&current);
        let len = current.len();
        let selected = selection.unwrap_or(len..len);
        self.marked_selection = selected.start.min(len)..selected.end.min(len);
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }
    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        _: Bounds<Pixels>,
        window: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        Some(self.cursor_bounds((self.metrics.0 / window.scale_factor()).max(1.)))
    }
    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}
