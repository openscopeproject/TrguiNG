//! Details panel: tabs and panes for General / Files / Pieces / Peers /
//! Trackers / Server statistics, mirroring details.tsx.

use egui::Ui;
use egui_extras::{Column, TableBuilder};

use crate::app::{AppData, DetailsTab};
use crate::format::{
    bytes_to_human_readable_str, ensure_path_delimiter, file_system_safe_name,
    now_epoch_secs, seconds_to_human_readable_str, timestamp_to_date_string,
};
use crate::rpc::StatEntry;
use crate::torrent::{
    decode_pieces, peer_flags, piece_have, status_string, tracker_announce_state, wanted_pieces,
    Torrent,
};
use crate::ui::progressbar::{self, BarStyle};

pub fn draw(data: &mut AppData, ui: &mut Ui) {
    // egui persists the post-content rect as a panel's size (PanelState), so
    // content shorter than the panel collapses it on the next frame. Pin the
    // content height to the allocated panel height so the persisted rect
    // equals the panel rect.
    ui.set_min_height(ui.max_rect().height());
    draw_inner(data, ui);
}

fn draw_inner(data: &mut AppData, ui: &mut Ui) {
    let has_torrent = data.details.is_some();
    // Tab bar; Server statistics is pushed to the right edge.
    ui.horizontal(|ui| {
        tab(ui, data, DetailsTab::General, "General".to_string(), has_torrent);
        let files_label = match data.details.as_ref() {
            Some(t) if t.files.len() == 1 => format!("File ({})", t.files.len()),
            Some(t) => format!("Files ({})", t.files.len()),
            None => "Files".to_string(),
        };
        tab(ui, data, DetailsTab::Files, files_label, has_torrent);
        let pieces_label = match data.details.as_ref() {
            Some(t) if t.piece_count == 1 => format!("Piece ({})", t.piece_count),
            Some(t) => format!("Pieces ({})", t.piece_count),
            None => "Pieces".to_string(),
        };
        tab(ui, data, DetailsTab::Pieces, pieces_label, has_torrent);
        tab(ui, data, DetailsTab::Peers, "Peers".to_string(), has_torrent);
        tab(ui, data, DetailsTab::Trackers, "Trackers".to_string(), has_torrent);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let active = data.details_tab == DetailsTab::ServerStats;
            if ui.selectable_label(active, "Server statistics").clicked() {
                data.details_tab = DetailsTab::ServerStats;
            }
        });
    });
    ui.separator();

    if data.details_tab == DetailsTab::ServerStats {
        server_stats_pane(data, ui);
        return;
    }

    let Some(t) = data.details.as_ref() else {
        return;
    };
    match data.details_tab {
        DetailsTab::General => general_pane(t, data, ui),
        DetailsTab::Files => files_pane(t, data, ui),
        DetailsTab::Pieces => pieces_pane(t, ui),
        DetailsTab::Peers => peers_pane(t, data, ui),
        DetailsTab::Trackers => trackers_pane(t, ui),
        DetailsTab::ServerStats => {}
    }
}

fn tab(ui: &mut Ui, data: &mut AppData, tab: DetailsTab, label: String, enabled: bool) {
    let active = data.details_tab == tab;
    ui.add_enabled_ui(enabled, |ui| {
        if ui.selectable_label(active, label).clicked() {
            data.details_tab = tab;
        }
    });
}

fn general_pane(t: &Torrent, data: &AppData, ui: &mut Ui) {
    // Download bar
    let (prefix, percent) = if t.status == 2 {
        ("Verified", t.recheck_progress)
    } else if t.status == 4 && t.piece_count == 0 {
        ("Downloading metadata", t.metadata_percent_complete)
    } else if t.status == 0 {
        ("Stopped", t.percent_done)
    } else {
        ("Downloaded", t.percent_done)
    };
    let now = (percent * 1000.0).floor();
    let label = format!("{prefix}: {}%", now / 10.0);
    progressbar::draw(
        ui,
        now / 10.0,
        Some(&label),
        progressbar::torrent_style(t, data),
        false,
    );
    ui.add_space(4.0);

    egui::ScrollArea::vertical().show(ui, |ui| {
        let width = ui.available_width();

        ui.separator();
        ui.label(egui::RichText::new("Transfer").weak());
        let cols = if width > 850.0 { 3 } else { 1 };
        let hashfails = if t.piece_size > 0 {
            t.corrupt_ever as f64 / t.piece_size as f64
        } else {
            0.0
        };
        let speed = format!("{}/s", bytes_to_human_readable_str(t.rate_download, 2));
        let speed = if t.seconds_downloading > 0 {
            let avg = t.downloaded_ever as f64 / t.seconds_downloading as f64;
            format!(
                "{speed} (average: {}/s)",
                bytes_to_human_readable_str(avg as u64, 2)
            )
        } else {
            speed
        };
        let seeding_time = seconds_to_human_readable_str(t.seconds_seeding as i64);
        let ratio = format!("{:.5}", t.upload_ratio);
        let items: Vec<(String, String)> = vec![
            ("Status:".into(), status_string(t)),
            ("Error:".into(), t.cached_error.clone()),
            (
                "Remaining:".into(),
                format!(
                    "{} ({})",
                    seconds_to_human_readable_str(t.eta),
                    bytes_to_human_readable_str(t.left_until_done, 2)
                ),
            ),
            ("Downloaded:".into(), bytes_to_human_readable_str(t.downloaded_ever, 2)),
            ("Uploaded:".into(), bytes_to_human_readable_str(t.uploaded_ever, 2)),
            (
                "Wasted:".into(),
                format!(
                    "{} ({} hashfail{})",
                    bytes_to_human_readable_str(t.corrupt_ever, 2),
                    fmt_count(hashfails),
                    if hashfails == 1.0 { "" } else { "s" }
                ),
            ),
            ("Download speed:".into(), speed),
            ("Upload speed:".into(), format!("{}/s", bytes_to_human_readable_str(t.rate_upload, 2))),
            (
                "Share ratio:".into(),
                if seeding_time.is_empty() {
                    ratio
                } else {
                    format!("{ratio} ({seeding_time})")
                },
            ),
            ("Download limit:".into(), speed_limit(t.download_limited, t.download_limit)),
            ("Upload limit:".into(), speed_limit(t.upload_limited, t.upload_limit)),
            ("Bandwidth group:".into(), t.group.clone()),
            ("Seeds:".into(), connected(t.peers_sending_to_us, t.cached_seeds_total)),
            ("Peers:".into(), connected(t.peers_getting_from_us, t.cached_peers_total)),
            ("Max peers:".into(), t.max_connected_peers.to_string()),
            ("Tracker:".into(), t.cached_main_tracker.clone()),
            ("Tracker update on:".into(), tracker_update_on(t)),
            ("Last active:".into(), date_or_empty(t.activity_date)),
        ];
        detail_grid(ui, "transfer", cols, &items);

        ui.add_space(6.0);
        ui.separator();
        ui.label(egui::RichText::new("Torrent").weak());
        let cols = if width > 850.0 { 2 } else { 1 };
        let created = if t.date_created > 0 {
            timestamp_to_date_string(t.date_created)
        } else {
            String::new()
        };
        let created = if t.creator.is_empty() {
            created
        } else {
            format!("{created} by {}", t.creator)
        };
        let items: Vec<(String, String)> = vec![
            (
                "Full path:".into(),
                format!(
                    "{}{}",
                    ensure_path_delimiter(&t.download_dir),
                    file_system_safe_name(&t.name)
                ),
            ),
            ("Created:".into(), created),
            ("Total size:".into(), total_size_label(t)),
            ("Pieces:".into(), pieces_label(t)),
            ("Hash:".into(), t.hash_string.clone()),
            ("Comment:".into(), t.comment.clone()),
            ("Added on:".into(), date_or_empty(t.added_date)),
            ("Completed on:".into(), date_or_empty(t.done_date)),
            ("Magnet link:".into(), t.magnet_link.clone()),
            ("Labels:".into(), t.labels.join(", ")),
        ];
        detail_grid(ui, "torrent", cols, &items);
    });
}

fn detail_grid(ui: &mut Ui, id: &str, cols: usize, items: &[(String, String)]) {
    egui::Grid::new(id)
        .num_columns(cols)
        .spacing([24.0, 4.0])
        .show(ui, |ui| {
            for (i, (name, value)) in items.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(name).weak());
                    ui.label(value.clone());
                });
                if (i + 1) % cols == 0 {
                    ui.end_row();
                }
            }
        });
}

fn files_pane(t: &Torrent, data: &AppData, ui: &mut Ui) {
    let n = t.files.len().min(t.file_stats.len());
    let mut builder = TableBuilder::new(ui).id_salt("files");
    for width in [24.0, 300.0, 80.0, 80.0, 100.0, 70.0] {
        builder = builder.column(Column::initial(width).resizable(true));
    }
    builder
        .header(20.0, |mut header| {
            let labels = ["", "Name", "Size", "Done", "Percent", "Priority"];
            for label in labels {
                header.col(|ui| {
                    ui.label(label);
                });
            }
        })
        .body(|body| {
            body.rows(22.0, n, |mut row| {
                let i = row.index();
                row.col(|ui| {
                    let mut wanted = t.file_stats[i].wanted.is_set();
                    ui.add_enabled(false, egui::Checkbox::new(&mut wanted, ""));
                });
                row.col(|ui| {
                    ui.label(&t.files[i].name);
                });
                row.col(|ui| {
                    right(ui, bytes_to_human_readable_str(t.files[i].length, 2));
                });
                row.col(|ui| {
                    right(ui, bytes_to_human_readable_str(t.file_stats[i].bytes_completed, 2));
                });
                row.col(|ui| {
                    let now = if t.files[i].length > 0 {
                        t.file_stats[i].bytes_completed as f64 / t.files[i].length as f64 * 100.0
                    } else {
                        0.0
                    };
                    let fill = if !data.colorful_progressbars {
                        BarStyle::DEFAULT_FILL
                    } else if !t.file_stats[i].wanted.is_set() {
                        BarStyle::GREY
                    } else if now == 100.0 {
                        BarStyle::GREEN
                    } else {
                        BarStyle::DEFAULT_FILL
                    };
                    progressbar::draw(
                        ui,
                        now,
                        None,
                        BarStyle {
                            fill,
                            animate: false,
                        },
                        true,
                    );
                });
                row.col(|ui| {
                    let text = match t.priorities.get(i) {
                        Some(0) => "Low",
                        Some(1) => "Normal",
                        Some(2) => "High",
                        _ => "Mixed",
                    };
                    ui.label(text);
                });
            });
        });
}

fn pieces_pane(t: &Torrent, ui: &mut Ui) {
    let rect = ui.available_rect_before_wrap();
    ui.allocate_rect(rect, egui::Sense::hover());
    let piece_count = t.piece_count as usize;
    if piece_count == 0 || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let (cols, _rows) = grid_dims(piece_count, rect.width(), rect.height());
    let pieces = decode_pieces(t);
    let wanted = wanted_pieces(t);
    let cell = rect.width() / cols as f32;
    let painter = ui.painter();
    for i in 0..piece_count {
        let r = i / cols;
        let c = i % cols;
        let cell_rect = egui::Rect::from_min_size(
            egui::pos2(rect.min.x + c as f32 * cell, rect.min.y + r as f32 * cell),
            egui::vec2(cell, cell),
        );
        let color = if piece_have(&pieces, i) {
            egui::Color32::from_rgb(70, 130, 180) // steelblue
        } else if wanted.get(i).copied().unwrap_or(false) {
            egui::Color32::from_rgb(175, 238, 238) // paleturquoise
        } else {
            egui::Color32::from_rgb(192, 192, 192) // silver
        };
        painter.rect_filled(cell_rect, 0.0, color);
    }
}

/// Grid dimensions like piecescanvas.tsx.
fn grid_dims(piece_count: usize, width: f32, height: f32) -> (usize, usize) {
    if piece_count == 0 {
        return (1, 1);
    }
    let max_piece = 20.0f32;
    let min_columns = ((width / max_piece).ceil() as usize).max(1);
    if piece_count < min_columns && height >= max_piece {
        return (piece_count, 1);
    }
    let ratio = width / height;
    let mut cols = ((piece_count as f32 * ratio).sqrt().ceil() as usize).max(min_columns);
    let mut rows = ((piece_count as f32) / (cols as f32)).ceil() as usize;
    while (cols as f32) < (rows as f32) * ratio {
        cols += 1;
        rows = ((piece_count as f32) / (cols as f32)).ceil() as usize;
    }
    (cols, rows)
}

fn peers_pane(t: &Torrent, data: &AppData, ui: &mut Ui) {
    let n = t.peers.len();
    let widths = [120.0, 50.0, 100.0, 90.0, 80.0, 80.0, 70.0, 120.0];
    let mut builder = TableBuilder::new(ui).id_salt("peers");
    for width in widths {
        builder = builder.column(Column::initial(width).resizable(true));
    }
    builder
        .header(20.0, |mut header| {
            let labels = [
                "Address", "Port", "Client", "Have", "Up speed", "Down speed", "Encrypted", "Status",
            ];
            for label in labels {
                header.col(|ui| {
                    ui.label(label);
                });
            }
        })
        .body(|body| {
            body.rows(22.0, n, |mut row| {
                let peer = &t.peers[row.index()];
                let flags = peer_flags(peer);
                row.col(|ui| {
                    ui.label(&peer.address);
                });
                row.col(|ui| {
                    right(ui, peer.port.to_string());
                });
                row.col(|ui| {
                    ui.label(&peer.client_name);
                });
                row.col(|ui| {
                    let now = peer.progress * 100.0;
                    let active = peer.rate_to_client > 0 || peer.rate_to_peer > 0;
                    let fill = if data.colorful_progressbars && now == 100.0 {
                        BarStyle::GREEN
                    } else {
                        BarStyle::DEFAULT_FILL
                    };
                    progressbar::draw(
                        ui,
                        now,
                        None,
                        BarStyle {
                            fill,
                            animate: data.animated_progressbars && active,
                        },
                        true,
                    );
                });
                row.col(|ui| {
                    right(ui, byte_rate_or_empty(peer.rate_to_peer));
                });
                row.col(|ui| {
                    right(ui, byte_rate_or_empty(peer.rate_to_client));
                });
                row.col(|ui| {
                    ui.label(flags.encrypted);
                });
                row.col(|ui| {
                    ui.label(&flags.status);
                });
            });
        });
}

fn trackers_pane(t: &Torrent, ui: &mut Ui) {
    let n = t.tracker_stats.len();
    let widths = [200.0, 90.0, 90.0, 60.0, 60.0, 80.0];
    let mut builder = TableBuilder::new(ui).id_salt("trackers");
    for width in widths {
        builder = builder.column(Column::initial(width).resizable(true));
    }
    let now = now_epoch_secs();
    builder
        .header(20.0, |mut header| {
            let labels = [
                "Announce URL", "Status", "Next update", "Seeds", "Peers", "Downloads",
            ];
            for label in labels {
                header.col(|ui| {
                    ui.label(label);
                });
            }
        })
        .body(|body| {
            body.rows(22.0, n, |mut row| {
                let tracker = &t.tracker_stats[row.index()];
                row.col(|ui| {
                    ui.label(&tracker.announce);
                });
                row.col(|ui| {
                    ui.label(tracker_announce_state(tracker));
                });
                row.col(|ui| {
                    let text = if tracker.announce_state != 1 {
                        "-".to_string()
                    } else {
                        let seconds = tracker.next_announce_time - now;
                        if seconds > 0 {
                            seconds_to_human_readable_str(seconds)
                        } else {
                            "-".to_string()
                        }
                    };
                    ui.label(text);
                });
                row.col(|ui| {
                    right(ui, tracker.seeder_count.to_string());
                });
                row.col(|ui| {
                    right(ui, tracker.leecher_count.to_string());
                });
                row.col(|ui| {
                    right(ui, tracker.download_count.to_string());
                });
            });
        });
}

fn server_stats_pane(data: &AppData, ui: &mut Ui) {
    egui::ScrollArea::vertical().show(ui, |ui| {
        let Some(stats) = data.session_stats.as_ref() else {
            return;
        };
        ui.separator();
        ui.label(egui::RichText::new("Session").weak());
        stats_table(ui, "session", &stats.current);
        ui.add_space(6.0);
        ui.separator();
        ui.label(egui::RichText::new("Cumulative").weak());
        stats_table(ui, "cumulative", &stats.cumulative);
    });
}

fn stats_table(ui: &mut Ui, id: &str, s: &StatEntry) {
    let ratio = if s.downloaded_bytes == 0 {
        "\u{221e}".to_string()
    } else {
        format!("{:.2}", s.uploaded_bytes as f64 / s.downloaded_bytes as f64)
    };
    let mut items: Vec<(String, String)> = vec![
        ("Downloaded".into(), bytes_to_human_readable_str(s.downloaded_bytes, 2)),
        ("Uploaded".into(), bytes_to_human_readable_str(s.uploaded_bytes, 2)),
        ("Ratio".into(), ratio),
        ("Files added".into(), s.files_added.to_string()),
        ("Active".into(), seconds_to_human_readable_str(s.seconds_active as i64)),
    ];
    if s.session_count > 1 {
        items.push(("Session count".into(), s.session_count.to_string()));
    }
    detail_grid(ui, id, 2, &items);
}

fn right(ui: &mut Ui, text: String) {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.label(text);
    });
}

fn byte_rate_or_empty(value: u64) -> String {
    if value > 0 {
        format!("{}/s", bytes_to_human_readable_str(value, 2))
    } else {
        String::new()
    }
}

fn speed_limit(limited: bool, limit: i64) -> String {
    if !limited {
        "-".to_string()
    } else if limit < 0 {
        "\u{221e}".to_string()
    } else {
        format!("{}/s", bytes_to_human_readable_str((limit * 1024) as u64, 2))
    }
}

fn connected(count: u32, total: i64) -> String {
    if total < 0 {
        count.to_string()
    } else {
        format!("{count} of {total} connected")
    }
}

fn tracker_update_on(t: &Torrent) -> String {
    if t.tracker_stats.is_empty() {
        return String::new();
    }
    let tracker = &t.tracker_stats[0];
    if tracker.announce_state == 2 || tracker.announce_state == 3 {
        "-".to_string()
    } else {
        timestamp_to_date_string(tracker.next_announce_time)
    }
}

fn date_or_empty(ts: i64) -> String {
    if ts > 0 {
        timestamp_to_date_string(ts)
    } else {
        String::new()
    }
}

fn total_size_label(t: &Torrent) -> String {
    if t.total_size == 0 {
        "?".to_string()
    } else {
        format!(
            "{} ({} done)",
            bytes_to_human_readable_str(t.total_size, 2),
            bytes_to_human_readable_str(t.size_when_done.saturating_sub(t.left_until_done), 2)
        )
    }
}

fn pieces_label(t: &Torrent) -> String {
    if t.total_size == 0 {
        "?".to_string()
    } else {
        let have = if t.total_size == t.have_valid {
            t.piece_count as f64
        } else {
            let piece_size = if t.piece_size > 0 { t.piece_size } else { 1 };
            t.have_valid as f64 / piece_size as f64
        };
        format!(
            "{} x {} (have {})",
            t.piece_count,
            bytes_to_human_readable_str(t.piece_size, 2),
            have.round() as i64
        )
    }
}

/// JS number interpolation: integers stay integers, fractions print as-is.
fn fmt_count(v: f64) -> String {
    if v.fract() == 0.0 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}