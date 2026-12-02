#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

extern crate gpui_kit as gpui;

mod app;
mod appearance;
mod assets;
#[cfg(target_os = "macos")]
mod locale;
mod split_handle;
mod terminal;
mod vt;

fn main() {
    // Locale/environment mutation must precede GPUI and PTY worker threads.
    #[cfg(target_os = "macos")]
    locale::init();
    app::run();
}
