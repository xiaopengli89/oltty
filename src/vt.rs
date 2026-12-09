//! Small, app-owned C ABI adapter for libghostty-vt (not libghostty-internal).
//!
//! ABI source: the official libghostty-vt 1.0.2 release headers.
//! do.nu prepares prebuilt libraries; build.rs links statically on macOS and
//! dynamically on Windows.
//! All handles stay on the UI thread and snapshots own their data.
use std::{
    ffi::{c_char, c_void},
    ptr,
    rc::Rc,
};

type Handle = *mut c_void;
type ResultCode = i32;

// terminal.h and selection.h added INVALID sentinels since the old dev ABI.
const OPT_USERDATA: i32 = 1;
const OPT_WRITE_PTY: i32 = 2;
const OPT_PWD: i32 = 11;
const OPT_FOREGROUND: i32 = 12;
const OPT_BACKGROUND: i32 = 13;
const OPT_SELECTION: i32 = 22;
const DATA_PWD: i32 = 13;
const DATA_SELECTION: i32 = 31;
const DATA_MODE: i32 = 37;
const GESTURE_REF: i32 = 1;
const GESTURE_POSITION: i32 = 2;
const GESTURE_BEHAVIORS: i32 = 7;
const GESTURE_GEOMETRY: i32 = 9;
const GESTURE_VIEWPORT: i32 = 10;
const GESTURE_DATA_CLICK_COUNT: i32 = 1;
const GESTURE_DATA_AUTOSCROLL: i32 = 3;

#[repr(C)]
struct GhosttyString {
    ptr: *const u8,
    len: usize,
}

#[repr(C)]
struct CodepointBuffer {
    ptr: *mut u32,
    cap: usize,
    len: usize,
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
union StyleColorValue {
    palette: u8,
    rgb: Color,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct StyleColor {
    tag: u8,
    value: StyleColorValue,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Style {
    foreground: StyleColor,
    background: StyleColor,
    underline_color: StyleColor,
    flags: u16,
    reserved: u16,
}

#[repr(C)]
union ScrollValue {
    delta: isize,
    row: usize,
    padding: [u64; 2],
}
#[repr(C)]
struct Scroll {
    tag: i32,
    value: ScrollValue,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct ScrollInfo {
    pub total: u64,
    pub offset: u64,
    pub len: u64,
}

#[repr(C)]
struct ModeConfig {
    mode: u16,
    value: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct PointCoordinate {
    x: u16,
    y: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
union PointValue {
    coordinate: PointCoordinate,
    padding: [u64; 2],
}
#[repr(C)]
struct GridPoint {
    tag: i32,
    value: PointValue,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct GridRef {
    node: Handle,
    x: u16,
    y: u16,
}
#[repr(C)]
struct Selection {
    start: GridRef,
    end: GridRef,
    rectangle: bool,
}
#[repr(C)]
struct RowSelection {
    size: usize,
    start_x: u16,
    end_x: u16,
}
#[repr(C)]
struct SurfacePosition {
    x: f64,
    y: f64,
}
#[repr(C)]
struct MousePosition {
    x: f32,
    y: f32,
}
#[repr(C)]
struct MouseEncoderSize {
    size: usize,
    screen_width: u32,
    screen_height: u32,
    cell_width: u32,
    cell_height: u32,
    padding_top: u32,
    padding_bottom: u32,
    padding_right: u32,
    padding_left: u32,
}
#[repr(C)]
struct SelectionBehaviors {
    single_click: i32,
    double_click: i32,
    triple_click: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SelectionGeometry {
    pub columns: u32,
    pub cell_width: u32,
    pub padding_left: u32,
    pub screen_height: u32,
}

// Linked C symbols (macOS static / Windows dynamic); private call sites own handles.
macro_rules! api {
    ($($name:ident: ($($arg:ty),*) -> $ret:ty),* $(,)?) => {
        struct Api {
            $($name: unsafe extern "C" fn($($arg),*) -> $ret,)*
        }
        unsafe extern "C" {
            $(fn $name($(_: $arg),*) -> $ret;)*
        }
        impl Api {
            fn linked() -> Self {
                Self { $($name,)* }
            }
        }
    }
}

api! {
    ghostty_build_info: (i32, *mut c_void) -> ResultCode,
    ghostty_cell_get: (u64, i32, *mut c_void) -> ResultCode,
    ghostty_terminal_new: (*const c_void, *mut Handle, u16, u16) -> ResultCode,
    ghostty_terminal_free: (Handle) -> (),
    ghostty_terminal_resize: (Handle, u16, u16, u32, u32) -> ResultCode,
    ghostty_terminal_set: (Handle, i32, *const c_void) -> ResultCode,
    ghostty_terminal_get: (Handle, i32, *mut c_void) -> ResultCode,
    ghostty_terminal_vt_write: (Handle, *const u8, usize) -> (),
    ghostty_terminal_scroll_viewport: (Handle, Scroll) -> ResultCode,
    ghostty_render_state_new: (*const c_void, *mut Handle) -> ResultCode,
    ghostty_render_state_free: (Handle) -> (),
    ghostty_render_state_update: (Handle, Handle) -> ResultCode,
    ghostty_render_state_get: (Handle, i32, *mut c_void) -> ResultCode,
    ghostty_render_state_row_iterator_new: (*const c_void, *mut Handle) -> ResultCode,
    ghostty_render_state_row_iterator_free: (Handle) -> (),
    ghostty_render_state_row_iterator_next: (Handle) -> bool,
    ghostty_render_state_row_get: (Handle, i32, *mut c_void) -> ResultCode,
    ghostty_render_state_row_cells_new: (*const c_void, *mut Handle) -> ResultCode,
    ghostty_render_state_row_cells_free: (Handle) -> (),
    ghostty_render_state_row_cells_next: (Handle) -> bool,
    ghostty_render_state_row_cells_get: (Handle, i32, *mut c_void) -> ResultCode,
    ghostty_key_encoder_new: (*const c_void, *mut Handle) -> ResultCode,
    ghostty_key_encoder_free: (Handle) -> (),
    ghostty_key_encoder_set: (Handle, i32, *const c_void) -> ResultCode,
    ghostty_key_encoder_set_from_terminal: (Handle, Handle) -> ResultCode,
    ghostty_key_encoder_encode: (Handle, Handle, *mut u8, usize, *mut usize) -> ResultCode,
    ghostty_key_event_new: (*const c_void, *mut Handle) -> ResultCode,
    ghostty_key_event_free: (Handle) -> (),
    ghostty_key_event_set_action: (Handle, i32) -> ResultCode,
    ghostty_key_event_set_key: (Handle, i32) -> ResultCode,
    ghostty_key_event_set_mods: (Handle, u16) -> ResultCode,
    ghostty_key_event_set_utf8: (Handle, GhosttyString) -> ResultCode,
    ghostty_key_event_set_unshifted_codepoint: (Handle, u32) -> ResultCode,
    ghostty_mouse_encoder_new: (*const c_void, *mut Handle) -> ResultCode,
    ghostty_mouse_encoder_free: (Handle) -> (),
    ghostty_mouse_encoder_set: (Handle, i32, *const c_void) -> ResultCode,
    ghostty_mouse_encoder_set_from_terminal: (Handle, Handle) -> ResultCode,
    ghostty_mouse_encoder_encode: (Handle, Handle, *mut u8, usize, *mut usize) -> ResultCode,
    ghostty_mouse_event_new: (*const c_void, *mut Handle) -> ResultCode,
    ghostty_mouse_event_free: (Handle) -> (),
    ghostty_mouse_event_set_action: (Handle, i32) -> ResultCode,
    ghostty_mouse_event_set_button: (Handle, i32) -> ResultCode,
    ghostty_mouse_event_set_mods: (Handle, u16) -> ResultCode,
    ghostty_mouse_event_set_position: (Handle, MousePosition) -> ResultCode,
    ghostty_paste_encode: (*mut c_char, usize, bool, *mut u8, usize, *mut usize) -> ResultCode,
    ghostty_terminal_grid_ref: (Handle, GridPoint, *mut GridRef) -> ResultCode,
    ghostty_selection_gesture_new: (*const c_void, *mut Handle) -> ResultCode,
    ghostty_selection_gesture_free: (Handle, Handle) -> (),
    ghostty_selection_gesture_reset: (Handle, Handle) -> (),
    ghostty_selection_gesture_event_new: (*const c_void, *mut Handle, i32) -> ResultCode,
    ghostty_selection_gesture_event_free: (Handle) -> (),
    ghostty_selection_gesture_event_set: (Handle, i32, *const c_void) -> ResultCode,
    ghostty_selection_gesture_event: (Handle, Handle, Handle, *mut Selection) -> ResultCode,
    ghostty_selection_gesture_get: (Handle, Handle, i32, *mut c_void) -> ResultCode,
    ghostty_formatter_terminal_new: (*const c_void, *mut Handle, Handle) -> ResultCode,
    ghostty_formatter_set: (Handle, i32, *const c_void) -> ResultCode,
    ghostty_formatter_format_buf: (Handle, *mut u8, usize, *mut usize) -> ResultCode,
    ghostty_formatter_free: (Handle) -> (),
}

// Fixed-layout values in 1.0.2 (not sized/versioned structs).
const _: () = {
    assert!(std::mem::size_of::<StyleColor>() == 4);
    assert!(std::mem::size_of::<Style>() == 16);
};
#[cfg(target_pointer_width = "64")]
const _: () = {
    assert!(std::mem::size_of::<GridRef>() == 16);
    assert!(std::mem::size_of::<Selection>() == 40);
    assert!(std::mem::size_of::<CodepointBuffer>() == 24);
};

#[derive(Clone, Default)]
pub struct Cell {
    pub text: String,
    pub foreground: Color,
    pub background: Color,
    /// An explicit background or reverse-video fill, not the panel default.
    pub has_background: bool,
    pub bold: bool,
    pub italic: bool,
    pub faint: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub selected: bool,
}
#[derive(Clone, Default)]
pub struct Snapshot {
    pub cwd: String,
    pub rows: Vec<Vec<Cell>>,
    pub background: Color,
    pub cursor: Option<(u16, u16)>,
    /// Cursor drawing starts at the leading cell and covers one or two columns.
    pub cursor_columns: u16,
    pub cursor_color: Color,
    pub cursor_style: i32,
    pub scrollbar: ScrollInfo,
}

pub struct Engine {
    api: Rc<Api>,
    terminal: Handle,
    state: Handle,
    rows: Handle,
    cells: Handle,
    encoder: Handle,
    event: Handle,
    mouse_encoder: Handle,
    mouse_event: Handle,
    formatter: Handle,
    gesture: Handle,
    selection_press: Handle,
    selection_release: Handle,
    selection_drag: Handle,
    selection_autoscroll: Handle,
    // Box address stays stable even if Engine moves. The callback never reenters
    // the terminal or blocks on PTY IO; replies are drained after the VT write.
    replies: Box<Vec<u8>>,
}

fn check(code: ResultCode) -> Result<(), String> {
    if code == 0 {
        Ok(())
    } else {
        Err(format!("libghostty-vt error {code}"))
    }
}

unsafe extern "C" fn write_pty(_: Handle, userdata: *mut c_void, data: *const u8, len: usize) {
    if len == 0 {
        return;
    }
    // SAFETY: userdata is Engine's live boxed reply buffer and data is valid
    // for this synchronous callback. No references to that buffer coexist.
    let replies = unsafe { &mut *userdata.cast::<Vec<u8>>() };
    replies.extend_from_slice(unsafe { std::slice::from_raw_parts(data, len) });
}

impl Engine {
    fn mode_enabled(&self, mode: u16) -> Result<bool, String> {
        let mut config = ModeConfig { mode, value: false };
        // SAFETY: MODE writes the value for the requested DEC mode into the
        // fixed-layout config without retaining its pointer.
        check(unsafe {
            (self.api.ghostty_terminal_get)(
                self.terminal,
                DATA_MODE,
                (&mut config as *mut ModeConfig).cast(),
            )
        })?;
        Ok(config.value)
    }

    pub fn set_cwd(&mut self, cwd: &str) -> Result<(), String> {
        let value = GhosttyString {
            ptr: cwd.as_ptr(),
            len: cwd.len(),
        };
        // SAFETY: PWD copies the valid GhosttyString and its bytes.
        check(unsafe {
            (self.api.ghostty_terminal_set)(
                self.terminal,
                OPT_PWD,
                (&value as *const GhosttyString).cast(),
            )
        })
    }

    fn cwd(&self) -> Result<String, String> {
        let mut value = GhosttyString {
            ptr: ptr::null(),
            len: 0,
        };
        // SAFETY: PWD data 13 writes a borrowed GhosttyString. Copy it before
        // any mutating VT call; no pointer to engine-owned data escapes.
        unsafe {
            check((self.api.ghostty_terminal_get)(
                self.terminal,
                DATA_PWD,
                (&mut value as *mut GhosttyString).cast(),
            ))?;
            if value.len == 0 {
                return Ok(String::new());
            }
            if value.ptr.is_null() {
                return Err("Invalid VT cwd pointer".into());
            }
            Ok(cwd_path(&String::from_utf8_lossy(
                std::slice::from_raw_parts(value.ptr, value.len),
            )))
        }
    }

    pub fn new(cols: u16, rows: u16) -> Result<Self, String> {
        let api = Rc::new(Api::linked());
        let mut version = [0usize; 3];
        // SAFETY: build_info version keys 6..=8 each write a size_t.
        for (key, out) in (6..=8).zip(version.iter_mut()) {
            check(unsafe { (api.ghostty_build_info)(key, (out as *mut usize).cast()) })?;
        }
        if version != [1, 0, 2] {
            return Err(format!("Expected libghostty-vt 1.0.2, found {version:?}"));
        }
        let mut engine = Self {
            api,
            terminal: ptr::null_mut(),
            state: ptr::null_mut(),
            rows: ptr::null_mut(),
            cells: ptr::null_mut(),
            encoder: ptr::null_mut(),
            event: ptr::null_mut(),
            mouse_encoder: ptr::null_mut(),
            mouse_event: ptr::null_mut(),
            formatter: ptr::null_mut(),
            gesture: ptr::null_mut(),
            selection_press: ptr::null_mut(),
            selection_release: ptr::null_mut(),
            selection_drag: ptr::null_mut(),
            selection_autoscroll: ptr::null_mut(),
            replies: Box::default(),
        };
        // SAFETY: all out-pointers are valid, NULL allocator selects the default.
        // Drop releases each successful allocation if any later step fails.
        unsafe {
            check((engine.api.ghostty_terminal_new)(
                ptr::null(),
                &mut engine.terminal,
                cols,
                rows,
            ))?;
            check((engine.api.ghostty_render_state_new)(
                ptr::null(),
                &mut engine.state,
            ))?;
            check((engine.api.ghostty_render_state_row_iterator_new)(
                ptr::null(),
                &mut engine.rows,
            ))?;
            check((engine.api.ghostty_render_state_row_cells_new)(
                ptr::null(),
                &mut engine.cells,
            ))?;
            check((engine.api.ghostty_key_encoder_new)(
                ptr::null(),
                &mut engine.encoder,
            ))?;
            check((engine.api.ghostty_key_event_new)(
                ptr::null(),
                &mut engine.event,
            ))?;
            check((engine.api.ghostty_mouse_encoder_new)(
                ptr::null(),
                &mut engine.mouse_encoder,
            ))?;
            check((engine.api.ghostty_mouse_event_new)(
                ptr::null(),
                &mut engine.mouse_event,
            ))?;
            check((engine.api.ghostty_formatter_terminal_new)(
                ptr::null(),
                &mut engine.formatter,
                engine.terminal,
            ))?;
            let enabled = true;
            // Default emit is PLAIN and trim is true; explicitly enable unwrap.
            check((engine.api.ghostty_formatter_set)(
                engine.formatter,
                2,
                (&enabled as *const bool).cast(),
            ))?;
            check((engine.api.ghostty_selection_gesture_new)(
                ptr::null(),
                &mut engine.gesture,
            ))?;
            check((engine.api.ghostty_selection_gesture_event_new)(
                ptr::null(),
                &mut engine.selection_press,
                0,
            ))?;
            check((engine.api.ghostty_selection_gesture_event_new)(
                ptr::null(),
                &mut engine.selection_release,
                1,
            ))?;
            check((engine.api.ghostty_selection_gesture_event_new)(
                ptr::null(),
                &mut engine.selection_drag,
                2,
            ))?;
            check((engine.api.ghostty_selection_gesture_event_new)(
                ptr::null(),
                &mut engine.selection_autoscroll,
                3,
            ))?;
            check((engine.api.ghostty_terminal_set)(
                engine.terminal,
                OPT_USERDATA,
                (&mut *engine.replies as *mut Vec<u8>).cast(),
            ))?;
            check((engine.api.ghostty_terminal_set)(
                engine.terminal,
                OPT_WRITE_PTY,
                write_pty as *const c_void,
            ))?;
        }
        Ok(engine)
    }

    pub fn feed(&mut self, bytes: &[u8]) -> Vec<u8> {
        // SAFETY: terminal is live; input remains valid for the synchronous call.
        unsafe { (self.api.ghostty_terminal_vt_write)(self.terminal, bytes.as_ptr(), bytes.len()) };
        self.take_replies()
    }

    pub fn take_replies(&mut self) -> Vec<u8> {
        std::mem::take(&mut *self.replies)
    }

    pub fn reset_selection_gesture(&mut self) {
        // SAFETY: reset releases only gesture-owned tracked references. The
        // terminal's installed selection has its own tracked endpoints.
        unsafe { (self.api.ghostty_selection_gesture_reset)(self.gesture, self.terminal) };
    }

    pub fn clear_selection(&mut self) -> Result<(), String> {
        self.reset_selection_gesture();
        // SAFETY: SELECTION accepts NULL to clear the active selection.
        check(unsafe { (self.api.ghostty_terminal_set)(self.terminal, OPT_SELECTION, ptr::null()) })
    }

    pub fn begin_selection(
        &mut self,
        x: u16,
        y: u16,
        xpos: f64,
        ypos: f64,
        click_count: usize,
    ) -> Result<(), String> {
        self.clear_selection()?;
        let behavior = match click_count {
            0 | 1 => 0, // CELL
            2 => 1,     // WORD
            _ => 2,     // LINE
        };
        // GPUI supplies the platform click count. The gesture was just reset,
        // so choose its press/drag granularity directly instead of maintaining
        // another click timer. All entries use the same chosen behavior.
        let behaviors = SelectionBehaviors {
            single_click: behavior,
            double_click: behavior,
            triple_click: behavior,
        };
        // SAFETY: option 7 copies GhosttySelectionGestureBehaviors (three C enums).
        check(unsafe {
            (self.api.ghostty_selection_gesture_event_set)(
                self.selection_press,
                GESTURE_BEHAVIORS,
                (&behaviors as *const SelectionBehaviors).cast(),
            )
        })?;
        self.selection_event(self.selection_press, x, y, xpos, ypos, None)
    }

    pub fn drag_selection(
        &mut self,
        x: u16,
        y: u16,
        xpos: f64,
        ypos: f64,
        geometry: SelectionGeometry,
    ) -> Result<(), String> {
        self.selection_event(self.selection_drag, x, y, xpos, ypos, Some(geometry))
    }

    pub fn release_selection(&mut self, x: u16, y: u16) -> Result<(), String> {
        unsafe {
            let mut reference: GridRef = std::mem::zeroed();
            check((self.api.ghostty_terminal_grid_ref)(
                self.terminal,
                GridPoint {
                    tag: 1, // VIEWPORT
                    value: PointValue {
                        coordinate: PointCoordinate { x, y: u32::from(y) },
                    },
                },
                &mut reference,
            ))?;
            check((self.api.ghostty_selection_gesture_event_set)(
                self.selection_release,
                GESTURE_REF,
                (&reference as *const GridRef).cast(),
            ))?;
            let code = (self.api.ghostty_selection_gesture_event)(
                self.gesture,
                self.terminal,
                self.selection_release,
                ptr::null_mut(),
            );
            if code == -4 { Ok(()) } else { check(code) }
        }
    }

    pub fn can_extend_selection(&self) -> Result<bool, String> {
        unsafe {
            let mut selection: Selection = std::mem::zeroed();
            let selection_code = (self.api.ghostty_terminal_get)(
                self.terminal,
                DATA_SELECTION,
                (&mut selection as *mut Selection).cast(),
            );
            if selection_code == -4 {
                return Ok(false);
            }
            check(selection_code)?;
            let mut click_count = 0_u8;
            check((self.api.ghostty_selection_gesture_get)(
                self.gesture,
                self.terminal,
                GESTURE_DATA_CLICK_COUNT,
                (&mut click_count as *mut u8).cast(),
            ))?;
            Ok(click_count > 0)
        }
    }

    pub fn selection_autoscroll_active(&self) -> Result<bool, String> {
        let mut direction = 0_i32;
        check(unsafe {
            (self.api.ghostty_selection_gesture_get)(
                self.gesture,
                self.terminal,
                GESTURE_DATA_AUTOSCROLL,
                (&mut direction as *mut i32).cast(),
            )
        })?;
        match direction {
            0 => Ok(false),
            1 | 2 => Ok(true),
            _ => Err(format!(
                "Invalid selection autoscroll direction {direction}"
            )),
        }
    }

    pub fn autoscroll_selection(
        &mut self,
        x: u16,
        y: u16,
        xpos: f64,
        ypos: f64,
        geometry: SelectionGeometry,
    ) -> Result<(), String> {
        unsafe {
            let viewport = PointCoordinate { x, y: u32::from(y) };
            let position = SurfacePosition { x: xpos, y: ypos };
            check((self.api.ghostty_selection_gesture_event_set)(
                self.selection_autoscroll,
                GESTURE_VIEWPORT,
                (&viewport as *const PointCoordinate).cast(),
            ))?;
            check((self.api.ghostty_selection_gesture_event_set)(
                self.selection_autoscroll,
                GESTURE_POSITION,
                (&position as *const SurfacePosition).cast(),
            ))?;
            check((self.api.ghostty_selection_gesture_event_set)(
                self.selection_autoscroll,
                GESTURE_GEOMETRY,
                (&geometry as *const SelectionGeometry).cast(),
            ))?;
            let mut selection: Selection = std::mem::zeroed();
            let code = (self.api.ghostty_selection_gesture_event)(
                self.gesture,
                self.terminal,
                self.selection_autoscroll,
                &mut selection,
            );
            if code == -4 {
                return Ok(());
            }
            check(code)?;
            check((self.api.ghostty_terminal_set)(
                self.terminal,
                OPT_SELECTION,
                (&selection as *const Selection).cast(),
            ))
        }
    }

    fn selection_event(
        &mut self,
        event: Handle,
        x: u16,
        y: u16,
        xpos: f64,
        ypos: f64,
        geometry: Option<SelectionGeometry>,
    ) -> Result<(), String> {
        // SAFETY: fixed structs match grid_ref.h/selection.h. Resolve a fresh
        // viewport ref immediately before use; no terminal mutation intervenes.
        // The native gesture tracks its anchor and validates screen generation,
        // so output, reflow or primary/alternate switches cannot expose stale pins.
        unsafe {
            let mut reference: GridRef = std::mem::zeroed();
            check((self.api.ghostty_terminal_grid_ref)(
                self.terminal,
                GridPoint {
                    tag: 1, // VIEWPORT
                    value: PointValue {
                        coordinate: PointCoordinate { x, y: u32::from(y) },
                    },
                },
                &mut reference,
            ))?;
            let position = SurfacePosition { x: xpos, y: ypos };
            check((self.api.ghostty_selection_gesture_event_set)(
                event,
                GESTURE_REF,
                (&reference as *const GridRef).cast(),
            ))?;
            check((self.api.ghostty_selection_gesture_event_set)(
                event,
                GESTURE_POSITION,
                (&position as *const SurfacePosition).cast(),
            ))?;
            if let Some(geometry) = geometry {
                check((self.api.ghostty_selection_gesture_event_set)(
                    event,
                    GESTURE_GEOMETRY,
                    (&geometry as *const SelectionGeometry).cast(),
                ))?;
            }
            let mut selection: Selection = std::mem::zeroed();
            let code = (self.api.ghostty_selection_gesture_event)(
                self.gesture,
                self.terminal,
                event,
                &mut selection,
            );
            if code == -4 {
                // A plain click or a drag back to the anchor has no selection.
                return check((self.api.ghostty_terminal_set)(
                    self.terminal,
                    OPT_SELECTION,
                    ptr::null(),
                ));
            }
            check(code)?;
            // Install immediately: SELECTION copies into terminal-owned tracked
            // state. Neither snapshot endpoint is retained by this Rust adapter.
            check((self.api.ghostty_terminal_set)(
                self.terminal,
                OPT_SELECTION,
                (&selection as *const Selection).cast(),
            ))
        }
    }

    pub fn selected_text(&self) -> Result<Option<String>, String> {
        // SAFETY: copy the active selection into the formatter immediately, with
        // no intervening terminal mutation. Refresh these untracked endpoints
        // every time; never format a selection left over from an earlier call.
        unsafe {
            let mut selection: Selection = std::mem::zeroed();
            let code = (self.api.ghostty_terminal_get)(
                self.terminal,
                DATA_SELECTION,
                (&mut selection as *mut Selection).cast(),
            );
            if code == -4 {
                return Ok(None);
            }
            check(code)?;
            check((self.api.ghostty_formatter_set)(
                self.formatter,
                4, // SELECTION; formatter copies, does not mutate the terminal.
                (&selection as *const Selection).cast(),
            ))?;
            let mut len = 0;
            let code = (self.api.ghostty_formatter_format_buf)(
                self.formatter,
                ptr::null_mut(),
                0,
                &mut len,
            );
            if code != -3 {
                check(code)?;
            }
            if len == 0 {
                return Ok(Some(String::new()));
            }
            let mut bytes = vec![0; len];
            check((self.api.ghostty_formatter_format_buf)(
                self.formatter,
                bytes.as_mut_ptr(),
                bytes.len(),
                &mut len,
            ))?;
            if len > bytes.len() {
                return Err("Invalid selection formatter length".into());
            }
            bytes.truncate(len);
            Ok(Some(
                String::from_utf8(bytes).map_err(|error| error.to_string())?,
            ))
        }
    }

    pub fn scroll_to_bottom(&mut self) {
        // SAFETY: BOTTOM ignores the value; initialize the complete union anyway.
        unsafe {
            (self.api.ghostty_terminal_scroll_viewport)(
                self.terminal,
                Scroll {
                    tag: 1,
                    value: ScrollValue { padding: [0; 2] },
                },
            );
        };
    }

    pub fn paste(&mut self, text: &str) -> Result<Vec<u8>, String> {
        let mut mode = ModeConfig {
            mode: 2004,
            value: false,
        };
        // SAFETY: MODE output is a GhosttyTerminalModeConfig initialized with
        // the requested DEC mode (ansi bit unset). Encoder buffers are owned.
        unsafe {
            check((self.api.ghostty_terminal_get)(
                self.terminal,
                DATA_MODE,
                (&mut mode as *mut ModeConfig).cast(),
            ))?;
            // Without a confirmation UI, reject rather than silently execute
            // multiline unbracketed pastes or a forged paste terminator.
            if (!mode.value && text.contains(['\r', '\n'])) || text.contains("\x1b[201~") {
                return Err(
                    "已拒绝可能执行命令的粘贴；多行粘贴需要 shell 启用 bracketed paste".into(),
                );
            }
            let mut input = text.as_bytes().to_vec();
            let mut output = vec![0u8; input.len() + 12];
            let mut len = 0usize;
            check((self.api.ghostty_paste_encode)(
                input.as_mut_ptr().cast(),
                input.len(),
                mode.value,
                output.as_mut_ptr(),
                output.len(),
                &mut len,
            ))?;
            if len > output.len() {
                return Err("Invalid paste encoder length".into());
            }
            output.truncate(len);
            Ok(output)
        }
    }

    pub fn resize(&mut self, cols: u16, rows: u16, width: u32, height: u32) -> Result<(), String> {
        // SAFETY: live terminal, caller clamps nonzero dimensions.
        check(unsafe {
            (self.api.ghostty_terminal_resize)(self.terminal, cols, rows, width, height)
        })
    }

    pub fn scroll(&mut self, delta: isize) {
        // SAFETY: tag DELTA (2) selects the initialized delta union member.
        unsafe {
            (self.api.ghostty_terminal_scroll_viewport)(
                self.terminal,
                Scroll {
                    tag: 2,
                    value: ScrollValue { delta },
                },
            );
        };
    }

    pub fn scroll_to_row(&mut self, row: u64) -> Result<(), String> {
        let row = usize::try_from(row).map_err(|_| "Scroll row is out of range".to_owned())?;
        // SAFETY: ROW (3) selects size_t; VT clamps to its scrollable row space.
        check(unsafe {
            (self.api.ghostty_terminal_scroll_viewport)(
                self.terminal,
                Scroll {
                    tag: 3,
                    value: ScrollValue { row },
                },
            )
        })
    }

    pub fn colors(&mut self, foreground: Color, background: Color) -> Result<(), String> {
        // SAFETY: color options accept GhosttyColorRgb pointers and copy them.
        unsafe {
            check((self.api.ghostty_terminal_set)(
                self.terminal,
                OPT_FOREGROUND,
                (&foreground as *const Color).cast(),
            ))?;
            check((self.api.ghostty_terminal_set)(
                self.terminal,
                OPT_BACKGROUND,
                (&background as *const Color).cast(),
            ))
        }
    }

    // SAFETY contract: private call sites must match key's documented output type.
    unsafe fn state_get<T>(&self, key: i32, out: &mut T) -> Result<(), String> {
        check(unsafe {
            (self.api.ghostty_render_state_get)(self.state, key, (out as *mut T).cast())
        })
    }
    unsafe fn cell_get<T>(&self, key: i32, out: &mut T) -> Result<(), String> {
        check(unsafe {
            (self.api.ghostty_render_state_row_cells_get)(self.cells, key, (out as *mut T).cast())
        })
    }

    pub fn snapshot(&mut self) -> Result<Snapshot, String> {
        // SAFETY: each getter uses the exact type specified by render.h. Iterator
        // data is copied before the next update. No C-owned pointers escape.
        unsafe {
            check((self.api.ghostty_render_state_update)(
                self.state,
                self.terminal,
            ))?;
            let mut snapshot = Snapshot {
                cwd: self.cwd()?,
                ..Snapshot::default()
            };
            check((self.api.ghostty_terminal_get)(
                self.terminal,
                9, // SCROLLBAR: three uint64_t values (total, offset, len).
                (&mut snapshot.scrollbar as *mut ScrollInfo).cast(),
            ))?;
            let mut foreground = Color::default();
            self.state_get(5, &mut snapshot.background)?;
            self.state_get(6, &mut foreground)?;
            snapshot.cursor_color = foreground;
            let mut has_cursor_color = false;
            self.state_get(8, &mut has_cursor_color)?;
            if has_cursor_color {
                self.state_get(7, &mut snapshot.cursor_color)?;
            }
            let mut visible = false;
            let mut in_viewport = false;
            self.state_get(11, &mut visible)?;
            self.state_get(14, &mut in_viewport)?;
            self.state_get(10, &mut snapshot.cursor_style)?;
            if visible && in_viewport {
                let (mut x, mut y) = (0u16, 0u16);
                self.state_get(15, &mut x)?;
                self.state_get(16, &mut y)?;
                snapshot.cursor = Some((x, y));
                snapshot.cursor_columns = 1;
            }
            check((self.api.ghostty_render_state_get)(
                self.state,
                4,
                (&mut self.rows as *mut Handle).cast(),
            ))?;
            while (self.api.ghostty_render_state_row_iterator_next)(self.rows) {
                let mut selection = RowSelection {
                    size: std::mem::size_of::<RowSelection>(),
                    start_x: 0,
                    end_x: 0,
                };
                let code = (self.api.ghostty_render_state_row_get)(
                    self.rows,
                    4,
                    (&mut selection as *mut RowSelection).cast(),
                );
                let selected_range = if code == -4 {
                    None
                } else {
                    check(code)?;
                    Some(usize::from(selection.start_x)..=usize::from(selection.end_x))
                };
                check((self.api.ghostty_render_state_row_get)(
                    self.rows,
                    3,
                    (&mut self.cells as *mut Handle).cast(),
                ))?;
                let mut row = Vec::new();
                while (self.api.ghostty_render_state_row_cells_next)(self.cells) {
                    let mut cell = Cell {
                        foreground,
                        background: snapshot.background,
                        selected: selected_range
                            .as_ref()
                            .is_some_and(|range| range.contains(&row.len())),
                        ..Cell::default()
                    };
                    // No explicit color returns NO_VALUE; use terminal defaults.
                    let background_code = (self.api.ghostty_render_state_row_cells_get)(
                        self.cells,
                        5,
                        (&mut cell.background as *mut Color).cast(),
                    );
                    if background_code != -4 {
                        check(background_code)?;
                        cell.has_background = true;
                    }
                    let _ = self.cell_get(6, &mut cell.foreground);
                    let mut style: Style = std::mem::zeroed();
                    self.cell_get(2, &mut style)?;
                    if style.flags & (1 << 4) != 0 {
                        std::mem::swap(&mut cell.foreground, &mut cell.background);
                        cell.has_background = true;
                    }
                    cell.bold = style.flags & (1 << 0) != 0;
                    cell.italic = style.flags & (1 << 1) != 0;
                    cell.faint = style.flags & (1 << 2) != 0;
                    cell.underline = (style.flags >> 8) & 0x7 != 0;
                    cell.strikethrough = style.flags & (1 << 6) != 0;
                    let mut count = 0u32;
                    self.cell_get(3, &mut count)?;
                    if count > 0 && style.flags & (1 << 5) == 0 {
                        let mut codepoints = vec![0u32; count as usize];
                        let mut buffer = CodepointBuffer {
                            ptr: codepoints.as_mut_ptr(),
                            cap: codepoints.len(),
                            len: 0,
                        };
                        self.cell_get(4, &mut buffer)?;
                        if buffer.len > codepoints.len() {
                            return Err("Invalid grapheme buffer length".into());
                        }
                        codepoints.truncate(buffer.len);
                        cell.text = codepoints.into_iter().filter_map(char::from_u32).collect();
                    }
                    if let Some((x, y)) = snapshot.cursor
                        && usize::from(x) == row.len()
                        && usize::from(y) == snapshot.rows.len()
                    {
                        // RAW returns a GhosttyCell (uint64_t); WIDE writes a
                        // GhosttyCellWide (C enum). Do not guess width from text.
                        let mut raw = 0u64;
                        self.cell_get(1, &mut raw)?;
                        let mut wide = 0i32;
                        check((self.api.ghostty_cell_get)(
                            raw,
                            3,
                            (&mut wide as *mut i32).cast(),
                        ))?;
                        match wide {
                            1 => snapshot.cursor_columns = 2, // WIDE
                            2 => {
                                // A cursor on the trailing spacer still covers
                                // the complete glyph, anchored at its first cell.
                                snapshot.cursor = Some((x.saturating_sub(1), y));
                                snapshot.cursor_columns = 2;
                            }
                            _ => {} // NARROW or a soft-wrap spacer head.
                        }
                    }
                    row.push(cell);
                }
                snapshot.rows.push(row);
            }
            Ok(snapshot)
        }
    }

    pub fn key(
        &mut self,
        key: i32,
        mods: u16,
        text: &str,
        unshifted: u32,
        repeat: bool,
        macos_option_as_alt: i32,
    ) -> Result<Vec<u8>, String> {
        // SAFETY: all handles live; text and output buffer remain valid until
        // encoding finishes. The reused event has every used field reset here.
        unsafe {
            check((self.api.ghostty_key_encoder_set_from_terminal)(
                self.encoder,
                self.terminal,
            ))?;
            if cfg!(target_os = "macos") {
                // set_from_terminal resets this option to FALSE every time.
                // Option 7 takes a GhosttyOptionAsAlt (C int), copied here.
                check((self.api.ghostty_key_encoder_set)(
                    self.encoder,
                    7,
                    (&macos_option_as_alt as *const i32).cast(),
                ))?;
            }
            check((self.api.ghostty_key_event_set_action)(
                self.event,
                if repeat { 2 } else { 1 },
            ))?;
            check((self.api.ghostty_key_event_set_key)(self.event, key))?;
            check((self.api.ghostty_key_event_set_mods)(self.event, mods))?;
            check((self.api.ghostty_key_event_set_unshifted_codepoint)(
                self.event, unshifted,
            ))?;
            check((self.api.ghostty_key_event_set_utf8)(
                self.event,
                GhosttyString {
                    ptr: text.as_ptr(),
                    len: text.len(),
                },
            ))?;
            let mut bytes = vec![0u8; 256];
            let mut len = 0usize;
            let mut code = (self.api.ghostty_key_encoder_encode)(
                self.encoder,
                self.event,
                bytes.as_mut_ptr(),
                bytes.len(),
                &mut len,
            );
            if code == -3 && len > bytes.len() {
                bytes.resize(len, 0);
                code = (self.api.ghostty_key_encoder_encode)(
                    self.encoder,
                    self.event,
                    bytes.as_mut_ptr(),
                    bytes.len(),
                    &mut len,
                );
            }
            // set_utf8 borrows its bytes until reset/free. Clear it even when
            // encoding fails, before the caller's text can be dropped.
            check((self.api.ghostty_key_event_set_utf8)(
                self.event,
                GhosttyString {
                    ptr: ptr::null(),
                    len: 0,
                },
            ))?;
            check(code)?;
            if len > bytes.len() {
                return Err("Invalid key encoder length".into());
            }
            bytes.truncate(len);
            Ok(bytes)
        }
    }

    pub fn mouse_scroll(
        &mut self,
        up: bool,
        mods: u16,
        position: (f32, f32),
        screen: (u32, u32),
        cell: (u32, u32),
    ) -> Result<Vec<u8>, String> {
        let geometry = MouseEncoderSize {
            size: std::mem::size_of::<MouseEncoderSize>(),
            screen_width: screen.0,
            screen_height: screen.1,
            cell_width: cell.0.max(1),
            cell_height: cell.1.max(1),
            padding_top: 0,
            padding_bottom: 0,
            padding_right: 0,
            padding_left: 0,
        };
        // SAFETY: the encoder copies its geometry and event fields. Syncing it
        // from the terminal makes disabled mouse tracking encode zero bytes.
        unsafe {
            check((self.api.ghostty_mouse_encoder_set_from_terminal)(
                self.mouse_encoder,
                self.terminal,
            ))?;
            check((self.api.ghostty_mouse_encoder_set)(
                self.mouse_encoder,
                3, // SIZE
                (&geometry as *const MouseEncoderSize).cast(),
            ))?;
            check((self.api.ghostty_mouse_event_set_action)(
                self.mouse_event,
                0, // PRESS
            ))?;
            check((self.api.ghostty_mouse_event_set_button)(
                self.mouse_event,
                if up { 4 } else { 5 },
            ))?;
            check((self.api.ghostty_mouse_event_set_mods)(
                self.mouse_event,
                mods,
            ))?;
            check((self.api.ghostty_mouse_event_set_position)(
                self.mouse_event,
                MousePosition {
                    x: position.0,
                    y: position.1,
                },
            ))?;
            let mut bytes = vec![0u8; 128];
            let mut len = 0usize;
            let mut code = (self.api.ghostty_mouse_encoder_encode)(
                self.mouse_encoder,
                self.mouse_event,
                bytes.as_mut_ptr(),
                bytes.len(),
                &mut len,
            );
            if code == -3 && len > bytes.len() {
                bytes.resize(len, 0);
                code = (self.api.ghostty_mouse_encoder_encode)(
                    self.mouse_encoder,
                    self.mouse_event,
                    bytes.as_mut_ptr(),
                    bytes.len(),
                    &mut len,
                );
            }
            check(code)?;
            if len > bytes.len() {
                return Err("Invalid mouse encoder length".into());
            }
            bytes.truncate(len);
            Ok(bytes)
        }
    }

    pub fn alternate_scroll(&mut self, up: bool) -> Result<Vec<u8>, String> {
        let alternate_screen =
            self.mode_enabled(47)? || self.mode_enabled(1047)? || self.mode_enabled(1049)?;
        if !alternate_screen || !self.mode_enabled(1007)? {
            return Ok(Vec::new());
        }
        self.key(key_code(if up { "up" } else { "down" }), 0, "", 0, false, 0)
    }
}

// OSC 7 stores a file URI, while OSC 9/1337 may store a plain path. Decode
// only URIs: a literal percent sign in a plain directory must remain literal.
fn cwd_path(raw: &str) -> String {
    let Some(uri) = raw.strip_prefix("file://") else {
        return raw.into();
    };
    let Some(start) = uri.find('/') else {
        return raw.into();
    };
    let path = uri[start..].split(['?', '#']).next().unwrap_or("");
    let input = path.as_bytes();
    let mut decoded = Vec::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        if input[i] == b'%' && i + 2 < input.len() {
            let high = char::from(input[i + 1]).to_digit(16);
            let low = char::from(input[i + 2]).to_digit(16);
            if let (Some(high), Some(low)) = (high, low) {
                decoded.push((high * 16 + low) as u8);
                i += 3;
                continue;
            }
        }
        decoded.push(input[i]);
        i += 1;
    }
    let decoded = String::from_utf8_lossy(&decoded).into_owned();
    if cfg!(windows) && decoded.as_bytes().get(2) == Some(&b':') {
        decoded[1..].into()
    } else {
        decoded
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        // SAFETY: handles are unique, freed once, before the callback userdata
        // is dropped. Partial initialization is OK.
        unsafe {
            if !self.mouse_event.is_null() {
                (self.api.ghostty_mouse_event_free)(self.mouse_event);
            }
            if !self.mouse_encoder.is_null() {
                (self.api.ghostty_mouse_encoder_free)(self.mouse_encoder);
            }
            if !self.selection_drag.is_null() {
                (self.api.ghostty_selection_gesture_event_free)(self.selection_drag);
            }
            if !self.selection_autoscroll.is_null() {
                (self.api.ghostty_selection_gesture_event_free)(self.selection_autoscroll);
            }
            if !self.selection_release.is_null() {
                (self.api.ghostty_selection_gesture_event_free)(self.selection_release);
            }
            if !self.selection_press.is_null() {
                (self.api.ghostty_selection_gesture_event_free)(self.selection_press);
            }
            if !self.gesture.is_null() {
                (self.api.ghostty_selection_gesture_free)(self.gesture, self.terminal);
            }
            if !self.event.is_null() {
                (self.api.ghostty_key_event_free)(self.event);
            }
            if !self.formatter.is_null() {
                (self.api.ghostty_formatter_free)(self.formatter);
            }
            if !self.encoder.is_null() {
                (self.api.ghostty_key_encoder_free)(self.encoder);
            }
            if !self.cells.is_null() {
                (self.api.ghostty_render_state_row_cells_free)(self.cells);
            }
            if !self.rows.is_null() {
                (self.api.ghostty_render_state_row_iterator_free)(self.rows);
            }
            if !self.state.is_null() {
                (self.api.ghostty_render_state_free)(self.state);
            }
            if !self.terminal.is_null() {
                (self.api.ghostty_terminal_free)(self.terminal);
            }
        }
    }
}

/// GPUI key labels -> GhosttyKey enum values in key/event.h.
pub fn key_code(key: &str) -> i32 {
    match key {
        "backspace" => 53,
        "enter" => 58,
        "space" => 63,
        "tab" => 64,
        "delete" => 68,
        "end" => 69,
        "home" => 71,
        "insert" => 72,
        "pagedown" => 73,
        "pageup" => 74,
        "down" => 75,
        "left" => 76,
        "right" => 77,
        "up" => 78,
        "escape" => 120,
        "`" => 1,
        "\\" => 2,
        "[" => 3,
        "]" => 4,
        "," => 5,
        "=" => 16,
        "-" => 46,
        "." => 47,
        "'" => 48,
        ";" => 49,
        "/" => 50,
        _ if key.len() == 1 && key.as_bytes()[0].is_ascii_lowercase() => {
            20 + i32::from(key.as_bytes()[0] - b'a')
        }
        _ if key.len() == 1 && key.as_bytes()[0].is_ascii_digit() => {
            6 + i32::from(key.as_bytes()[0] - b'0')
        }
        _ => key
            .strip_prefix('f')
            .and_then(|n| n.parse::<i32>().ok())
            .filter(|n| (1..=25).contains(n))
            .map(|n| 120 + n)
            .unwrap_or(0),
    }
}
