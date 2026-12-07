//! Torrent list table with sortable headers and a column visibility menu.

use egui::Ui;
use egui_extras::{Column, TableBuilder};

use crate::app::{AppData, SortDir, SortKey};
use crate::format::{bytes_to_human_readable_str, now_epoch_secs, seconds_to_human_readable_str, timestamp_to_date_string};
use crate::torrent::{status_string, Torrent};

use crate::ui::progressbar::{self, BarStyle};

/// Default column width, used when the config has no size for the column.
const DEFAULT_COLUMN_WIDTH: f32 = 110.0;

/// Deferred mutations from row/header interactions, applied after the table
/// is drawn to keep borrows of `data` simple.
#[derive(Default)]
struct TableActions {
    sort_toggle: Option<SortKey>,
    row_click: Option<(u32, bool)>, // (id, ctrl)
    header_menu: Option<egui::Pos2>,
    resize: Option<(SortKey, f32)>,
}

pub fn draw(data: &mut AppData, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    let torrents: Vec<Torrent> = data.filtered_torrents().into_iter().cloned().collect();
    let columns = data.visible_columns();
    let n_rows = torrents.len();
    let mut actions = TableActions::default();

    let mut builder = TableBuilder::new(ui).id_salt("torrents");
    for key in &columns {
        let width = data
            .column_sizes
            .get(key)
            .map(|size| *size as f32)
            .unwrap_or(DEFAULT_COLUMN_WIDTH);
        builder = builder.column(Column::exact(width));
    }

    builder
        .header(20.0, |mut header| {
            for key in &columns {
                header.col(|ui| {
                    let rect = ui.available_rect_before_wrap();
                    let resp = ui.interact(
                        rect,
                        egui::Id::unique(("header", *key)),
                        egui::Sense::click(),
                    );
                    let arrow = if data.sort_by.column == *key {
                        if data.sort_by.direction == SortDir::Asc {
                            " \u{2191}"
                        } else {
                            " \u{2193}"
                        }
                    } else {
                        ""
                    };
                    ui.label(format!("{}{arrow}", key.label()));
                    if resp.clicked() {
                        actions.sort_toggle = Some(*key);
                    }
                    if resp.secondary_clicked() {
                        if let Some(pos) = ui.input(|i| i.pointer.latest_pos()) {
                            actions.header_menu = Some(pos);
                        }
                    }
                    // Drag handle on the right edge resizes the column.
                    let handle = egui::Rect::from_center_size(
                        egui::pos2(rect.right() - 3.0, rect.center().y),
                        egui::vec2(6.0, rect.height()),
                    );
                    if ui
                        .interact(
                            handle,
                            egui::Id::unique(("col_resize", *key)),
                            egui::Sense::drag(),
                        )
                        .dragged()
                    {
                        actions.resize = Some((*key, ctx.input(|i| i.pointer.delta().x)));
                    }
                });
            }
        })
        .body(|body| {
            body.rows(22.0, n_rows, |mut row| {
                let t = &torrents[row.index()];
                row.set_selected(data.selected.contains(&t.id));
                for key in &columns {
                    row.col(|ui| {
                        let rect = ui.available_rect_before_wrap();
                        let resp = ui.interact(
                            rect,
                            egui::Id::unique(("rowcell", t.id, *key)),
                            egui::Sense::click(),
                        );
                        draw_cell(ui, t, *key, data);
                        if resp.clicked() {
                            let ctrl = ctx.input(|i| i.modifiers.ctrl);
                            actions.row_click = Some((t.id, ctrl));
                        }
                    });
                }
            });
        });

    // Apply deferred interactions.
    if let Some(key) = actions.sort_toggle {
        if data.sort_by.column == key {
            data.sort_by.direction = if data.sort_by.direction == SortDir::Asc {
                SortDir::Desc
            } else {
                SortDir::Asc
            };
        } else {
            data.sort_by.column = key;
            data.sort_by.direction = SortDir::Asc;
        }
    }
    if let Some((id, ctrl)) = actions.row_click {
        if ctrl {
            if !data.selected.remove(&id) {
                data.selected.insert(id);
            }
        } else {
            data.selected.clear();
            data.selected.insert(id);
        }
        if data.show_details_panel && data.current_details_id().is_none() {
            // No target left, nothing in flight to wait for. While a target
            // exists the previous details stay visible until the driver's
            // refetch for the new one lands.
            data.details = None;
        }
    }
    if let Some(pos) = actions.header_menu {
        data.menu = Some((super::MenuKind::Columns, pos));
    }
    if let Some((key, delta)) = actions.resize {
        let entry = data
            .column_sizes
            .entry(key)
            .or_insert(DEFAULT_COLUMN_WIDTH as f64);
        *entry = (*entry + delta as f64).clamp(40.0, 2000.0);
    }

    if let Some((super::MenuKind::Columns, pos)) = data.menu {
        super::menu_popup(&ctx, data, super::MenuKind::Columns, pos, columns_content);
    }
}

/// Percent done for the Done column. Some daemons report no progress for
/// finished torrents; the remaining-bytes fields say it better.
fn done_percent(t: &Torrent) -> f64 {
    if t.percent_done <= 0.0 && t.left_until_done == 0 && t.size_when_done > 0 {
        100.0
    } else {
        t.percent_done * 100.0
    }
}

fn draw_cell(ui: &mut Ui, t: &Torrent, key: SortKey, data: &AppData) {
    let now = now_epoch_secs();

    let bytes = |v: u64| bytes_to_human_readable_str(v, 2);
    let right = |ui: &mut Ui, text: String| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(text);
        });
    };

    match key {
        SortKey::Name => {
            ui.label(&t.name);
        }
        SortKey::TotalSize => right(ui, bytes(t.total_size)),
        SortKey::SizeWhenDone => right(ui, bytes(t.size_when_done)),
        SortKey::LeftUntilDone => right(ui, bytes(t.left_until_done)),
        SortKey::HaveValid => right(ui, bytes(t.have_valid)),
        SortKey::DownloadedEver => right(ui, bytes(t.downloaded_ever)),
        SortKey::UploadedEver => right(ui, bytes(t.uploaded_ever)),
        SortKey::SimpleRatio => {
            let text = if t.uploaded_ever == 0 {
                "-".to_string()
            } else if t.downloaded_ever == 0 {
                "\u{221e}".to_string()
            } else {
                format!("{:.2}", t.uploaded_ever as f64 / t.downloaded_ever as f64)
            };
            right(ui, text);
        }
        SortKey::PercentDone => {
            let percent = done_percent(t);
            progressbar::draw(ui, percent, None, progressbar::torrent_style(t, data), true);
        }
        SortKey::RateDownload => {
            let text = if t.rate_download > 0 {
                format!("{}/s", bytes(t.rate_download))
            } else {
                String::new()
            };
            right(ui, text);
        }
        SortKey::RateUpload => {
            let text = if t.rate_upload > 0 {
                format!("{}/s", bytes(t.rate_upload))
            } else {
                String::new()
            };
            right(ui, text);
        }
        SortKey::Status => {
            ui.label(status_string(t));
        }
        SortKey::AddedDate => {
            ui.label(date_or_empty(t.added_date));
        }
        SortKey::PeersSendingToUs => {
            let text = if t.cached_seeds_total < 0 {
                format!("{}", t.peers_sending_to_us)
            } else {
                format!("{} / {}", t.peers_sending_to_us, t.cached_seeds_total)
            };
            right(ui, text);
        }
        SortKey::PeersGettingFromUs => {
            let text = if t.cached_peers_total < 0 {
                format!("{}", t.peers_getting_from_us)
            } else {
                format!("{} / {}", t.peers_getting_from_us, t.cached_peers_total)
            };
            right(ui, text);
        }
        SortKey::Eta => {
            let text = if t.eta >= 0 {
                seconds_to_human_readable_str(t.eta)
            } else if t.eta == -1 {
                String::new()
            } else {
                "\u{221e}".to_string()
            };
            ui.label(text);
        }
        SortKey::UploadRatio => {
            let text = if t.upload_ratio < 0.0 {
                String::new()
            } else {
                format!("{:.2}", t.upload_ratio)
            };
            right(ui, text);
        }
        SortKey::UploadRatioProgress => {
            let limit = data.session.as_ref().map_or(2.0, |s| s.ratio_limit());
            let now = (t.upload_ratio / limit).clamp(0.0, 1.0) * 100.0;
            let label = (t.upload_ratio >= 0.0).then(|| format!("{:.2}", t.upload_ratio));
            let fill = if t.upload_ratio >= limit {
                BarStyle::GREEN
            } else {
                BarStyle::DEFAULT_FILL
            };
            progressbar::draw(
                ui,
                now,
                label.as_deref(),
                BarStyle {
                    fill,
                    animate: false,
                },
                true,
            );
        }
        SortKey::Tracker => {
            ui.label(&t.cached_main_tracker);
        }
        SortKey::TrackerStatus => {
            ui.label(&t.cached_tracker_status);
        }
        SortKey::TrackerDownloads => {
            let text = if t.cached_tracker_dl_count >= 0 {
                format!("{}", t.cached_tracker_dl_count)
            } else {
                String::new()
            };
            right(ui, text);
        }
        SortKey::Error => {
            ui.label(&t.cached_error);
        }
        SortKey::DoneDate => {
            ui.label(date_or_empty(t.done_date));
        }
        SortKey::ActivityDate => {
            let text = if t.activity_date == 0 {
                String::new()
            } else {
                let seconds = now - t.activity_date;
                if seconds < 30 {
                    "now".to_string()
                } else {
                    format!("{} ago", seconds_to_human_readable_str(seconds))
                }
            };
            right(ui, text);
        }
        SortKey::DownloadDir => {
            ui.label(&t.download_dir);
        }
        SortKey::BandwidthPriority => {
            let text = match t.bandwidth_priority {
                0 => "Low",
                1 => "Normal",
                2 => "High",
                _ => "",
            };
            ui.label(text);
        }
        SortKey::Id => right(ui, format!("{}", t.id)),
        SortKey::QueuePosition => {
            let text = if t.queue_position < 0 {
                String::new()
            } else {
                format!("{}", t.queue_position)
            };
            right(ui, text);
        }
        SortKey::SecondsSeeding => {
            ui.label(seconds_to_human_readable_str(t.seconds_seeding as i64));
        }
        SortKey::IsPrivate => {
            ui.label(if t.is_private { "Yes" } else { "No" });
        }
        SortKey::Labels => {
            ui.label(t.labels.join(", "));
        }
        SortKey::Group => {
            ui.label(&t.group);
        }
        SortKey::FileCount => right(ui, format!("{}", t.file_count)),
        SortKey::PieceCount => right(ui, format!("{}", t.piece_count)),
        SortKey::MetadataPercentComplete => {
            progressbar::draw(
                ui,
                t.metadata_percent_complete * 100.0,
                None,
                progressbar::torrent_style(t, data),
                true,
            );
        }
    }
}

fn date_or_empty(ts: i64) -> String {
    if ts > 0 {
        timestamp_to_date_string(ts)
    } else {
        String::new()
    }
}

fn columns_content(ui: &mut Ui, data: &mut AppData) {
    let mut row_rects: Vec<(SortKey, egui::Rect)> = Vec::new();
    for key in data.column_order.iter().copied() {
        let mut visible = *data.column_visibility.get(&key).unwrap_or(&true);
        let row_top = ui.cursor().min.y;
        ui.horizontal(|ui| {
            ui.set_width(240.0);
            ui.horizontal(|ui| {
                if ui.checkbox(&mut visible, key.label()).changed() {
                    data.column_visibility.insert(key, visible);
                }
                // Keep the grip clear of the overlay scroll bar at the row's
                // right edge; dragging there would scroll the menu instead.
                let gap = (ui.available_width() - 26.0).max(0.0);
                ui.add_space(gap);
                let handle = ui
                    .label(egui::RichText::new("\u{283F}").weak())
                    .on_hover_cursor(egui::CursorIcon::Grab);
                if handle.contains_pointer() && ui.input(|i| i.pointer.any_pressed()) {
                    data.column_drag = Some(key);
                }
            });
        });
        let r = ui.min_rect();
        row_rects.push((key, egui::Rect::from_min_max(egui::pos2(r.min.x, row_top), r.max)));
    }

    // Resolve a finished drag: the row under the pointer at release is the
    // drop position, like the original react-beautiful-dnd columns menu.
    if data.column_drag.is_some() && !ui.input(|i| i.pointer.any_down()) {
        if let Some(p) = ui.input(|i| i.pointer.latest_pos()) {
            if let Some(src) = data.column_drag {
                if let Some((target, _)) =
                    row_rects.iter().find(|(k, r)| *k != src && r.contains(p))
                {
                    reorder_column(data, src, *target);
                }
            }
        }
        data.column_drag = None;
    }
}

/// Move `src` to `target`'s position in the column order.
fn reorder_column(data: &mut AppData, src: SortKey, target: SortKey) {
    if let (Some(from), Some(to)) = (
        data.column_order.iter().position(|k| *k == src),
        data.column_order.iter().position(|k| *k == target),
    ) {
        let moved = data.column_order.remove(from);
        data.column_order.insert(to, moved);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::torrent::Torrent;

    #[test]
    fn done_percent_falls_back_for_finished() {
        let mut t = Torrent::default();
        assert_eq!(done_percent(&t), 0.0);
        t.percent_done = 0.5;
        assert_eq!(done_percent(&t), 50.0);
        t.percent_done = 0.0;
        t.left_until_done = 0;
        t.size_when_done = 100;
        assert_eq!(done_percent(&t), 100.0);
        t.size_when_done = 0;
        assert_eq!(done_percent(&t), 0.0);
    }
}