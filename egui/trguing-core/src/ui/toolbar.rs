//! Top toolbar. Same controls as the original; everything except the search
//! box is out of scope for this port and rendered disabled.

use egui::Ui;

use crate::app::AppData;

// Disabled toolbar buttons are decorative; their responses are intentionally ignored.
#[allow(unused_must_use)]
pub fn draw(data: &mut AppData, ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.add_enabled_ui(false, |ui| {
            ui.button("Add torrent file");
            ui.button("Add magnet");
            ui.separator();
            ui.button("Start");
            ui.button("Pause");
            ui.button("Remove");
            ui.separator();
            ui.button("Move up");
            ui.button("Move down");
            ui.separator();
            ui.button("Move");
            ui.button("Set labels");
            ui.menu_button("Priority", |ui| {
                ui.add_enabled_ui(false, |ui| {
                    ui.button("High");
                    ui.button("Normal");
                    ui.button("Low");
                });
            });
            ui.separator();
            ui.button("Alt speed");
        });

        let search_width = (ui.available_width() - 220.0).max(120.0);
        ui.add_sized(
            egui::vec2(search_width, ui.spacing().interact_size.y),
            egui::TextEdit::singleline(&mut data.search).hint_text("Search"),
        );
        if ui.button("x").on_hover_text("Clear search").clicked() {
            data.search.clear();
        }

        ui.add_enabled_ui(false, |ui| {
            ui.menu_button("Layout", |ui| {
                ui.button("Change layout");
                ui.button("Toggle filters");
                ui.button("Toggle details");
                ui.separator();
                ui.button("Export settings");
                ui.button("Import settings");
            });
            ui.button("Daemon settings");
        });
    });
}