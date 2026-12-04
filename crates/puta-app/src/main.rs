#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Puta (ಪುಟ): the desktop application shell.

mod app;
mod canvas;
mod commands;
mod dialogs;
mod engine;
mod io;
mod ops;
mod panels;
mod place;
mod pm;
mod render;
mod shot;
mod state;
mod story_editor;
mod theme;
mod toolbar;
mod view;

fn main() -> eframe::Result {
    env_logger::init();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Puta")
            .with_inner_size([1360.0, 860.0])
            .with_min_inner_size([800.0, 520.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Puta",
        options,
        Box::new(|cc| Ok(Box::new(app::PutaApp::new(cc)))),
    )
}
