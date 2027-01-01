// TrguiNG - next gen remote GUI for transmission torrent daemon
// Copyright (C) 2023  qu1ck (mail at qu1ck.org)
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published
// by the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.

use std::{collections::HashMap, sync::Arc};

use serde::Deserialize;
use tauri::{
    async_runtime::{self, Mutex},
    AppHandle, Manager, State,
};
use tauri_plugin_notification::NotificationExt;

use crate::sound::play_ping;

#[derive(Deserialize, Debug, Clone)]
struct Torrent {
    id: i64,
    name: String,
    status: i64,
}

#[derive(Deserialize, Debug, Default)]
#[serde(default)]
struct Arguments {
    torrents: Vec<Torrent>,
    removed: Vec<i64>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(default)]
struct ServerResponse {
    result: String,
    arguments: Option<Arguments>,
}

#[derive(Deserialize)]
struct RequestArguments {
    ids: Option<serde_json::Value>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Request {
    arguments: Option<RequestArguments>,
}

/// How a torrent-get response relates to the torrent cache.
enum UpdateKind {
    /// Full list: the cache is replaced.
    Full,
    /// Diff request ("recently-active" ids): only changed torrents are
    /// present, plus the ids of removed ones. The cache is merged.
    Diff { removed: Vec<i64> },
    /// Details request (ids array): a single torrent, the rest of the
    /// cache is kept.
    Partial,
}

#[derive(Default)]
pub struct TorrentCache {
    server_data: HashMap<String, HashMap<i64, Torrent>>,
}

#[derive(Default)]
pub struct TorrentCacheHandle(Arc<Mutex<TorrentCache>>);

pub async fn process_response(
    app: &AppHandle,
    response: &[u8],
    request: &[u8],
    original_url: &str,
    toast: bool,
    sound: bool,
) -> Result<(), String> {
    // Inspect the request to classify the response. A diff request
    // ("recently-active") carries only changed torrents plus the ids of
    // removed ones, so the cache must be merged. A details request (ids array)
    // carries a single torrent, so the rest of the cache must be kept.
    let ids = serde_json::from_slice::<Request>(request)
        .unwrap_or_default()
        .arguments
        .and_then(|a| a.ids);

    match serde_json::from_slice::<ServerResponse>(response) {
        Ok(server_response) => {
            if server_response.result != "success" {
                println!("Server returned error {}", server_response.result);
            }
            match server_response.arguments {
                Some(Arguments { torrents, removed }) => {
                    let kind = match ids.as_ref() {
                        Some(v) if v.as_str() == Some("recently-active") => UpdateKind::Diff { removed },
                        Some(v) if v.is_array() => UpdateKind::Partial,
                        _ => UpdateKind::Full,
                    };
                    process_torrents(app, torrents, kind, original_url, toast, sound).await;
                }
                None => println!("Server returned success but no arguments!"),
            }
        }
        Err(e) => println!("Failed to parse server response {e:?}"),
    };

    Ok(())
}

async fn process_torrents(
    app: &AppHandle,
    mut torrents: Vec<Torrent>,
    kind: UpdateKind,
    original_url: &str,
    toast: bool,
    sound: bool,
) {
    let mut map = HashMap::<i64, Torrent>::new();

    torrents.drain(..).for_each(|t| {
        map.insert(t.id, t);
    });

    let cache_handle: State<TorrentCacheHandle> = app.state();
    let mut cache = cache_handle.0.lock().await;

    let mut play_sound = false;

    if let Some(old_map) = cache.server_data.get::<str>(original_url) {
        // If status switches from downloading (4) to seeding (6) or queued to
        // seed (5) then show a "download complete" notification. Torrent name
        // is checked too, in case a daemon restart reassigned torrent ids.
        map.iter().for_each(|(id, new_torrent)| {
            if let Some(old_torrent) = old_map.get(id) {
                if new_torrent.name == old_torrent.name
                    && new_torrent.status > 4
                    && old_torrent.status == 4
                {
                    play_sound = sound;
                    if toast {
                        show_notification(app, new_torrent.name.as_str());
                    }
                }
            }
        });
    }

    // Diff and Partial responses carry only a subset of the torrents, so they
    // are merged into the cached entries: the cached map is moved out of the
    // cache (no cloning) and the response entries folded into it. Removed ids
    // are applied after the merge, so a torrent reported both changed and
    // removed is treated as removed.
    match kind {
        UpdateKind::Diff { removed } => {
            let mut merged = cache.server_data.remove(original_url).unwrap_or_default();
            merged.extend(map);
            removed.into_iter().for_each(|id| {
                merged.remove(&id);
            });
            cache.server_data.insert(original_url.into(), merged);
        }
        UpdateKind::Partial => {
            let mut merged = cache.server_data.remove(original_url).unwrap_or_default();
            merged.extend(map);
            cache.server_data.insert(original_url.into(), merged);
        }
        UpdateKind::Full => {
            cache.server_data.insert(original_url.into(), map);
        }
    }

    drop(cache);

    if play_sound {
        async_runtime::spawn_blocking(play_ping);
    }
}

fn show_notification(app: &AppHandle, name: &str) {
    if let Err(e) = app
        .notification()
        .builder()
        .title(crate::i18n::text(app, "native.downloadComplete"))
        .body(name)
        .show()
    {
        println!("Cannot show notification: {e:?}");
    }
}
