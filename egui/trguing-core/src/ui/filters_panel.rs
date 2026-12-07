//! Left filter panel: status / directories / labels / trackers sections and
//! the options context menu, mirroring filters.tsx.

use std::collections::HashMap;

use egui::Ui;

use crate::app::{status_filter_rows, AppData};
use crate::filters::{build_dir_tree, flatten_tree, DirNode, Filter};
use crate::format::bytes_to_human_readable_str;
use crate::torrent::Torrent;

pub fn draw(data: &mut AppData, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    let panel_rect = ui.available_rect_before_wrap();

    // Right-click inside the panel opens the options menu.
    let sec_click = ui.input(|i| i.pointer.secondary_clicked());
    let ptr = ui.input(|i| i.pointer.latest_pos());
    if sec_click && ptr.is_some_and(|p| panel_rect.contains(p)) {
        if let Some(pos) = ptr {
            data.menu = Some((super::MenuKind::FilterOptions, pos));
        }
    }
    // Precompute everything derived from the torrent list up front, so the
    // drawing closure below can take `data` mutably without also capturing a
    // borrow into it.
    let torrents: Vec<&Torrent> = data.torrents.values().collect();
    let status_rows = status_filter_rows(data);

    let dir_nodes: Vec<DirNode> = {
        let mut entries: Vec<(String, u64)> = torrents
            .iter()
            .map(|t| (t.download_dir.clone(), t.size_when_done))
            .collect();
        entries.sort();
        let tree = build_dir_tree(&entries, &data.expanded_dirs, data.compact_dirs);
        flatten_tree(&tree)
    };

    let mut no_labels_count = 0usize;
    let mut no_labels_size = 0u64;
    let mut labels: HashMap<String, (usize, u64)> = HashMap::new();
    let mut trackers: HashMap<String, (usize, u64)> = HashMap::new();
    for t in &torrents {
        if t.labels.is_empty() {
            no_labels_count += 1;
            no_labels_size += t.size_when_done;
        }
        for l in &t.labels {
            let entry = labels.entry(l.clone()).or_default();
            entry.0 += 1;
            entry.1 += t.size_when_done;
        }
        let entry = trackers.entry(t.cached_main_tracker.clone()).or_default();
        entry.0 += 1;
        entry.1 += t.size_when_done;
    }
    let mut label_keys: Vec<String> = labels.keys().cloned().collect();
    label_keys.sort();
    let mut tracker_keys: Vec<String> = trackers.keys().cloned().collect();
    tracker_keys.sort();

    egui::ScrollArea::vertical().show(ui, |ui| {
        if data.filter_sections.status {
            section_header(ui, "Status");
            for (filter, count, size) in &status_rows {
                let required = *filter == Filter::All;
                let visible = required
                    || data
                        .status_filters_visibility
                        .get(filter.label().as_str())
                        .copied()
                        .unwrap_or(true);
                if !visible {
                    continue;
                }
                filter_row(ui, data, filter, &filter.label(), *count, *size);
            }
        }

        if data.filter_sections.directories {
            section_header(ui, "Directories");
            for node in &dir_nodes {
                dir_row(ui, data, node);
            }
        }

        if data.filter_sections.labels {
            section_header(ui, "Labels");
            filter_row(
                ui,
                data,
                &Filter::NoLabels,
                "<No labels>",
                no_labels_count,
                no_labels_size,
            );
            for k in &label_keys {
                let (count, size) = labels[k];
                filter_row(ui, data, &Filter::Label(k.clone()), k, count, size);
            }
        }

        if data.filter_sections.trackers {
            section_header(ui, "Trackers");
            for k in &tracker_keys {
                let (count, size) = trackers[k];
                filter_row(ui, data, &Filter::Tracker(k.clone()), k, count, size);
            }
        }
    });

    if let Some((super::MenuKind::FilterOptions, pos)) = data.menu {
        super::menu_popup(&ctx, data, super::MenuKind::FilterOptions, pos, options_content);
    }
}

fn section_header(ui: &mut Ui, name: &str) {
    ui.add_space(4.0);
    ui.separator();
    ui.label(egui::RichText::new(name).weak());
}

fn size_label(size: u64) -> String {
    format!("[{}]", bytes_to_human_readable_str(size, 1))
}

fn filter_row(
    ui: &mut Ui,
    data: &mut AppData,
    filter: &Filter,
    label: &str,
    count: usize,
    size: u64,
) {
    let id = filter.id();
    let selected = data.filters.iter().any(|f| f.id() == id);
    ui.horizontal(|ui| {
        let resp = ui.selectable_label(selected, format!("{label} ({count})"));
        if data.show_sizes_in_filters {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(size_label(size));
            });
        }
        if resp.clicked() {
            let toggle = ui.input(|i| i.modifiers.ctrl);
            data.set_filter(filter.clone(), toggle);
        }
    });
}

fn dir_row(ui: &mut Ui, data: &mut AppData, node: &DirNode) {
    let indent = ((node.level as f32) * 1.4 + 0.25).max(0.0) * 14.0;
    let expandable = !node.children.is_empty();
    let id = format!("dir-{}", node.path);
    let selected = data.filters.iter().any(|f| f.id() == id);
    ui.horizontal(|ui| {
        ui.add_space(indent);
        if expandable {
            let expanded = data.expanded_dirs.contains(&node.path);
            let glyph = if expanded { "-" } else { "+" };
            if ui.small_button(glyph).clicked() {
                if expanded {
                    data.expanded_dirs.remove(&node.path);
                } else {
                    data.expanded_dirs.insert(node.path.clone());
                }
            }
        } else {
            ui.add_space(18.0);
        }
        let count = if data.recursive_dirs || node.count == node.recursive_count {
            format!("({})", node.recursive_count)
        } else {
            format!("({}/{})", node.count, node.recursive_count)
        };
        let resp = ui.selectable_label(selected, format!("{} {}", node.name, count));
        if data.show_sizes_in_filters {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(size_label(node.size));
            });
        }
        if resp.clicked() {
            let toggle = ui.input(|i| i.modifiers.ctrl);
            data.set_filter(Filter::Dir { path: node.path.clone() }, toggle);
        }
    });
}

fn options_content(ui: &mut Ui, data: &mut AppData) {
    ui.checkbox(&mut data.filter_sections.status, "Status");
    ui.checkbox(&mut data.filter_sections.directories, "Directories");
    ui.checkbox(&mut data.filter_sections.labels, "Labels");
    ui.checkbox(&mut data.filter_sections.trackers, "Trackers");
    ui.separator();
    ui.label(egui::RichText::new("Status filters").weak());
    for name in [
        "Downloading",
        "Completed",
        "Active",
        "Inactive",
        "Running",
        "Stopped",
        "Error",
        "Waiting",
        "Magnetizing",
    ] {
        let entry = data.status_filters_visibility.entry(name).or_insert(true);
        if ui.checkbox(entry, name).changed() {
            // Hiding a filter also deselects it, as in the original.
            if !*entry {
                data.filters.retain(|f| f.label() != name);
            }
        }
    }
    ui.separator();
    ui.checkbox(&mut data.compact_dirs, "Compact Directories");
    if ui.checkbox(&mut data.recursive_dirs, "Recursive Directories").changed() {
        data.filters.clear();
    }
    ui.checkbox(&mut data.show_sizes_in_filters, "Show sizes");
}