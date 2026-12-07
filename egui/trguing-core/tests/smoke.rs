//! Headless smoke tests: run the real UI code against canned RPC data and
//! check filtering/search state. egui renders into a plain `Context`, no
//! window needed, so every pane's draw code is exercised.

use trguing_core::app::{AppData, DetailsTab};
use trguing_core::filters::Filter;
use trguing_core::rpc::{self, PollEvent};
use trguing_core::torrent::process_torrent;

const TORRENTS_JSON: &str = r#"[
  {
    "id": 1, "name": "ubuntu-desktop.iso", "status": 4,
    "totalSize": 5000000000, "sizeWhenDone": 5000000000,
    "leftUntilDone": 2500000000, "haveValid": 2500000000,
    "percentDone": 0.5, "rateDownload": 1250000, "rateUpload": 60000,
    "downloadDir": "/downloads/isos", "labels": ["linux"],
    "trackerStats": [{
      "announce": "http://tracker.example.com/announce", "announceState": 1,
      "hasAnnounced": true, "lastAnnounceSucceeded": true,
      "lastAnnounceTime": 1, "nextAnnounceTime": 9999999999,
      "downloadCount": 99, "host": "tracker.example.com",
      "leecherCount": 17, "seederCount": 42, "id": 1
    }],
    "files": [{"name": "ubuntu-desktop.iso", "length": 5000000000}],
    "fileStats": [{"bytesCompleted": 2500000000, "wanted": true}],
    "peers": [{
      "address": "1.2.3.4", "port": 6881, "clientName": "qBittorrent",
      "flagStr": "EeIDu", "progress": 0.42,
      "rateToPeer": 300000, "rateToClient": 500000
    }],
    "pieceCount": 19073, "priorities": [0]
  },
  {
    "id": 2, "name": "debian-netinst.iso", "status": 6,
    "totalSize": 640000000, "sizeWhenDone": 640000000,
    "leftUntilDone": 0, "haveValid": 640000000, "percentDone": 1.0,
    "uploadRatio": 2.5, "rateUpload": 310000,
    "downloadDir": "/downloads/isos", "labels": ["linux"],
    "trackerStats": [{
      "announce": "https://trackers.example.org/announce", "announceState": 1,
      "nextAnnounceTime": 9999999999, "downloadCount": 5,
      "host": "trackers.example.org", "leecherCount": 5,
      "seederCount": 120, "id": 1
    }],
    "files": [{"name": "debian-netinst.iso", "length": 640000000}],
    "fileStats": [{"bytesCompleted": 640000000, "wanted": true}],
    "peers": [], "pieceCount": 2441, "priorities": [0]
  },
  {
    "id": 3, "name": "archlinux.iso", "status": 0,
    "totalSize": 1200000000, "sizeWhenDone": 1200000000,
    "error": 2, "errorString": "Tracker give warning: no response",
    "downloadDir": "/downloads/other", "labels": [],
    "files": [{"name": "archlinux.iso", "length": 1200000000}],
    "fileStats": [{"bytesCompleted": 0, "wanted": true}],
    "peers": [], "pieceCount": 4579, "priorities": [0]
  }
]"#;

fn loaded_data() -> AppData {
    let args = serde_json::json!({ "torrents": serde_json::from_str::<serde_json::Value>(TORRENTS_JSON).unwrap() });
    let mut data = AppData::default();
    for t in rpc::parse_torrents(args).unwrap() {
        let t = process_torrent(t);
        data.torrents.insert(t.id, t);
    }
    data.set_hostname();
    data
}

/// Render one frame of the whole UI; panics if any draw code misbehaves.
fn render(data: &mut AppData) {
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        trguing_core::ui::draw(data, ui);
    });
    // No backend here; drop the frame's texture deltas explicitly.
    output.textures_delta.clear();
}

#[test]
fn torrents_parse_and_filter() {
    let mut data = loaded_data();
    assert_eq!(data.torrents.len(), 3);

    // Default: everything visible, sorted by name ascending.
    assert_eq!(data.filtered_torrents().len(), 3);

    data.set_filter(Filter::Downloading, false);
    let names: Vec<&str> = data.filtered_torrents().iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, vec!["ubuntu-desktop.iso"]);

    // Ctrl-click adds; filters combine with AND, as in server.tsx.
    data.set_filter(
        Filter::Dir {
            path: "/downloads/isos".to_string(),
        },
        true,
    );
    assert_eq!(data.filtered_torrents().len(), 1);

    // Toggling an active filter removes it again.
    data.set_filter(
        Filter::Dir {
            path: "/downloads/isos".to_string(),
        },
        true,
    );
    assert_eq!(data.filtered_torrents().len(), 1);

    data.search = "debian".to_string();
    assert_eq!(data.filtered_torrents().len(), 0);
}

#[test]
fn dir_filter_matches_download_dir() {
    let mut data = loaded_data();
    data.set_filter(
        Filter::Dir {
            path: "/downloads/isos".to_string(),
        },
        false,
    );
    let names: Vec<&str> = data.filtered_torrents().iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names.len(), 2, "isos dir holds ubuntu + debian");
}

#[test]
fn details_panel_renders_every_tab() {
    let mut data = loaded_data();
    let id = data.torrents.keys().copied().next().unwrap();
    data.selected.insert(id);
    data.details = Some(data.torrents[&id].clone());
    assert_eq!(data.current_details_id(), Some(id));

    for tab in [
        DetailsTab::General,
        DetailsTab::Files,
        DetailsTab::Pieces,
        DetailsTab::Peers,
        DetailsTab::Trackers,
        DetailsTab::ServerStats,
    ] {
        data.details_tab = tab;
        render(&mut data);
    }

    // Details without a prior torrent-selection poll still render empty.
    data.details = None;
    render(&mut data);
}

#[test]
fn handle_events_updates_state() {
    let mut data = loaded_data();
    let json = serde_json::from_str::<serde_json::Value>(TORRENTS_JSON).unwrap();
    let args = serde_json::json!({ "torrents": json });
    let list = rpc::parse_torrents(args).unwrap();
    data.handle_event(PollEvent::Torrents(Ok(list)));
    assert_eq!(data.torrents.len(), 3);
    assert!(data.error.is_none());

    data.handle_event(PollEvent::Torrents(Err("boom".to_string())));
    assert_eq!(data.error.as_deref(), Some("boom"));
}

#[test]
fn progress_bar_height_follows_availability() {
    // A bar in a table row fills the row; in an unconstrained pane (details)
    // it stays at text height instead of swallowing the panel.
    let ctx = egui::Context::default();
    let mut input = egui::RawInput::default();
    input.screen_rect = Some(egui::Rect::from_min_size(
        egui::pos2(0.0, 0.0),
        egui::vec2(1200.0, 800.0),
    ));
    let mut heights = [0.0f32; 2];
    let mut avail = [0.0f32; 2];
    let mut idx = 0;
    let mut output = ctx.run_ui(input, |ctx| {
        for (id, size) in [("row", 22.0), ("pane", 600.0)] {
            egui::Panel::top(id).exact_size(size).show(ctx, |ui| {
                avail[idx] = ui.available_size().y;
                heights[idx] = trguing_core::ui::progressbar::draw(
                    ui,
                    50.0,
                    None,
                    trguing_core::ui::progressbar::BarStyle {
                        fill: trguing_core::ui::progressbar::BarStyle::DEFAULT_FILL,
                        animate: false,
                    },
                    false,
                )
                .height();
                idx += 1;
            });
        }
    });
    output.textures_delta.clear();
    // Row-constrained: the bar fills the space it is given.
    assert!(
        (heights[0] - avail[0]).abs() < 0.5,
        "row bar must fill the row: {} vs {}",
        heights[0],
        avail[0]
    );
    // Unconstrained pane: text height, not the whole panel.
    assert!(
        heights[1] > 5.0 && heights[1] < 40.0,
        "pane bar must stay at text height: {}",
        heights[1]
    );
}

#[test]
fn details_survive_updates_until_refetch() {
    let mut data = loaded_data();
    let mut ids: Vec<u32> = data.torrents.keys().copied().collect();
    ids.sort_unstable();
    let (id_a, id_b) = (ids[0], ids[1]);

    let mut rich = data.torrents[&id_a].clone();
    let rich_files = rich.files.len() + 1;
    rich.files.push(trguing_core::torrent::TorrentFile {
        name: "payload.bin".to_string(),
        length: 42,
    });
    data.selected.clear();
    data.selected.insert(id_a);
    data.handle_event(PollEvent::Details(Ok(rich)));
    assert_eq!(data.details.as_ref().unwrap().files.len(), rich_files);

    // A list update must not replace the rich payload with the thin row.
    let json = serde_json::from_str::<serde_json::Value>(TORRENTS_JSON).unwrap();
    let list = rpc::parse_torrents(serde_json::json!({ "torrents": json })).unwrap();
    data.handle_event(PollEvent::Torrents(Ok(list)));
    let details = data.details.as_ref().unwrap();
    assert_eq!(details.id, id_a);
    assert_eq!(details.files.len(), rich_files);

    // Moving the selection keeps the previous payload visible while the
    // refetch is in flight; a late response for the old target is dropped.
    data.selected.clear();
    data.selected.insert(id_b);
    let mut stale = data.torrents[&id_a].clone();
    stale.files.push(trguing_core::torrent::TorrentFile {
        name: "stale.bin".to_string(),
        length: 1,
    });
    data.handle_event(PollEvent::Details(Ok(stale)));
    assert_eq!(data.details.as_ref().unwrap().id, id_a);
    let mut fresh = data.torrents[&id_b].clone();
    fresh.files.push(trguing_core::torrent::TorrentFile {
        name: "fresh.bin".to_string(),
        length: 2,
    });
    data.handle_event(PollEvent::Details(Ok(fresh)));
    assert_eq!(data.details.as_ref().unwrap().id, id_b);
}