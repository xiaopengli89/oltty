#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

extern crate gpui_kit as gpui;

mod app;
mod appearance;
mod assets;
mod split_handle;
mod terminal;
mod vt;

fn main() {
    app::run();
}
