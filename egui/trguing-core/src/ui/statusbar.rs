//! Bottom status bar, mirroring statusbar.tsx. Section visibility toggles
//! and the global speeds option are out of scope; sections render as
//! configured defaults.

use egui::Ui;

use crate::app::AppData;
use crate::format::{byte_rate_to_human_readable_str, bytes_to_human_readable_str};
use crate::torrent::Torrent;

pub fn draw(data: &AppData, ui: &mut Ui) {
    let filtered = data.filtered_torrents();
    let down: u64 = filtered.iter().map(|t| t.rate_download).sum();
    let up: u64 = filtered.iter().map(|t| t.rate_upload).sum();
    let total: u64 = filtered.iter().map(|t| t.size_when_done).sum();

    let selected: Vec<&&Torrent> = filtered
        .iter()
        .filter(|t| data.selected.contains(&t.id))
        .collect();
    let size_selected: u64 = selected.iter().map(|t| t.size_when_done).sum();
    let size_done: u64 = selected.iter().map(|t| t.have_valid).sum();
    let size_left: u64 = selected
        .iter()
        .map(|t| t.size_when_done.saturating_sub(t.have_valid))
        .sum();

    let session = data.session.as_ref();
    let version = session.and_then(|s| s.version()).unwrap_or("<not connected>");
    let hostname = if data.hostname.is_empty() || data.hostname == "unknown" {
        "unknown"
    } else {
        data.hostname.as_str()
    };
    let down_limit = session.map(|s| s.down_limit_kbps()).unwrap_or(-1);
    let up_limit = session.map(|s| s.up_limit_kbps()).unwrap_or(-1);
    let free = session.map(|s| s.free_space()).unwrap_or(0.0);

    ui.horizontal(|ui| {
        ui.label(format!("{version} at {hostname}"));
        ui.label(format!(
            "\u{2193} {}/s ({})",
            bytes_to_human_readable_str(down, 2),
            byte_rate_to_human_readable_str(down_limit * 1024)
        ));
        ui.label(format!(
            "\u{2191} {}/s ({})",
            bytes_to_human_readable_str(up, 2),
            byte_rate_to_human_readable_str(up_limit * 1024)
        ));
        ui.label(format!(
            "Free: {}",
            bytes_to_human_readable_str(free as u64, 2)
        ));
        ui.label(format!(
            "Total: {}",
            bytes_to_human_readable_str(total, 2)
        ));
        ui.label(format!(
            "Selected: {}, done {}, left {}",
            bytes_to_human_readable_str(size_selected, 2),
            bytes_to_human_readable_str(size_done, 2),
            bytes_to_human_readable_str(size_left, 2)
        ));
    });
}