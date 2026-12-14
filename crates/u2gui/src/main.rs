mod app;
mod backups;
mod controller;
mod icons;
mod input;
mod shapes;
mod theme;
mod widgets;
mod worker;

use eframe::egui;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("8BitDo Ultimate 2")
            .with_app_id("u2gui")
            .with_inner_size([1000.0, 700.0])
            .with_min_inner_size([780.0, 520.0]),
        ..Default::default()
    };
    eframe::run_native(
        "8BitDo Ultimate 2",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}
