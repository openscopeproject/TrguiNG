//! Layout, mirroring the original app:
//! toolbar on top, statusbar at the very bottom; between them an outer
//! vertical split whose top half is a horizontal split (filters | table)
//! and whose bottom half is the details panel spanning the full width.

pub mod details;
pub mod filters_panel;
pub mod progressbar;
pub mod statusbar;
pub mod table;
pub mod toolbar;

use egui::Ui;

/// Draw the whole application into the root `Ui` of the frame.
///
/// Panel order matters: edges are carved off the remaining area in call
/// order, so `top`/`bottom`/`left` come before the `CentralPanel` that
/// fills whatever is left.
pub fn draw(data: &mut crate::app::AppData, ui: &mut Ui) {
    egui::Panel::top("toolbar").show(ui, |ui| toolbar::draw(data, ui));
    egui::Panel::bottom("statusbar").show(ui, |ui| statusbar::draw(data, ui));
    if data.show_details_panel {
        // Carved before the left panel so it spans the full width, like the
        // outer vertical split of the original SplitLayout.
        egui::Panel::bottom("details")
            .resizable(true)
            .default_size(280.0)
            .show(ui, |ui| details::draw(data, ui));
    }
    egui::Panel::left("filters")
        .resizable(true)
        .default_size(260.0)
        .show(ui, |ui| filters_panel::draw(data, ui));
    egui::CentralPanel::default().show(ui, |ui| table::draw(data, ui));
}

/// The context menus of the app; only one can be open at a time.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum MenuKind {
    Columns,
    FilterOptions,
}

/// Draw the open context menu as a borderless popup at `pos`.
///
/// Closes on a press outside the popup or on Escape, like the original
/// Mantine menus (`closeOnClickOutside`). `add` renders the menu body.
pub fn menu_popup(
    ctx: &egui::Context,
    data: &mut crate::app::AppData,
    kind: MenuKind,
    pos: egui::Pos2,
    add: impl FnOnce(&mut Ui, &mut crate::app::AppData),
) {
    let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let press_outside = ctx.input(|i| match (i.pointer.any_pressed(), i.pointer.latest_pos()) {
        (true, Some(p)) => !data.menu_rect.map_or(true, |r| r.contains(p)),
        _ => false,
    });
    if escape || press_outside {
        data.menu = None;
        data.menu_rect = None;
        return;
    }

    let mut popup_rect = egui::Rect::NOTHING;
    let max_h = ctx.viewport_rect().height() - 8.0;
    let resp = egui::Area::new(egui::Id::unique(("ctx_menu", kind)))
        .fixed_pos(pos)
        .order(egui::Order::Tooltip)
        .constrain(false)
        .show(ctx, |ui| {
            egui::Frame::menu(ui.style()).show(ui, |ui| {
                // Like the original ScrollArea.Autosize: cap at viewport height.
                let mut source = egui::containers::scroll_area::ScrollSource::default();
                // Dragging menu rows must reorder them, not scroll the menu
                // (touch-screen detection would otherwise enable drag-scroll).
                source.drag = egui::containers::scroll_area::DragScroll::Never;
                let scroll = egui::ScrollArea::vertical()
                    .max_height(max_h)
                    .scroll_source(source);
                scroll.show(ui, |ui| add(ui, data));
            });
            popup_rect = ui.min_rect();
        });
    let _ = resp;
    data.menu_rect = Some(popup_rect);
}

/// Download/upload speeds of the filtered torrents, formatted for the
/// window title.
pub fn speeds_string(data: &crate::app::AppData) -> String {
    let filtered = data.filtered_torrents();
    let down: u64 = filtered.iter().map(|t| t.rate_download).sum();
    let up: u64 = filtered.iter().map(|t| t.rate_upload).sum();
    format!(
        "\u{2193} {}/s \u{2191} {}/s",
        crate::format::byte_rate_to_human_readable_str(down as i64),
        crate::format::byte_rate_to_human_readable_str(up as i64)
    )
}

pub fn window_title(data: &crate::app::AppData) -> String {
    format!("Transmission GUI - {} ({})", data.hostname, speeds_string(data))
}