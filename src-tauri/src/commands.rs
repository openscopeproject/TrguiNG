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

use std::fs;

use base64::{engine::general_purpose::STANDARD as b64engine, Engine as _};
use font_loader::system_fonts;
use lava_torrent::torrent::v1::Torrent;
use tauri::{Emitter, EventTarget, Manager, State};

use crate::{
    createtorrent::{CreateCheckResult, CreationRequestsHandle, TorrentCreateInfo},
    i18n,
    poller::PollerConfig,
    tray, PollerHandle,
};

#[derive(serde::Serialize)]
pub struct FileStats {
    files: i64,
    size: u64,
}

#[derive(serde::Serialize)]
pub struct TorrentFileEntry {
    name: String,
    length: i64,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TorrentReadResult {
    torrent_path: String,
    metadata: String,
    name: String,
    length: i64,
    hash: String,
    files: Option<Vec<TorrentFileEntry>>,
    trackers: Vec<String>,
}

#[tauri::command]
pub async fn read_file(app: tauri::AppHandle, path: String) -> Result<TorrentReadResult, String> {
    let metadata = std::fs::metadata(path.clone());
    match metadata {
        Err(_) => return Err(i18n::text(&app, "native.errors.readFile").replace("{{path}}", &path)),
        Ok(metadata) => {
            if metadata.len() > 10 * 1024 * 1024 {
                return Err(i18n::text(&app, "native.errors.fileTooLarge"));
            }
        }
    }

    let content = match tokio::fs::read(path.clone()).await {
        Ok(content) => content,
        Err(_) => {
            return Err(i18n::text(&app, "native.errors.readFile").replace("{{path}}", &path));
        }
    };

    match Torrent::read_from_bytes(&content[..]) {
        Err(e) => {
            println!("Failed to parse torrent {:?}", e.to_string());
            Err(i18n::text(&app, "native.errors.parseTorrent").replace("{{path}}", &path))
        }
        Ok(torrent) => {
            // the daemon's hashString is SHA1 of the raw info dict bytes
            let hash = Torrent::info_hash_from_bytes(&content).map_err(|_| {
                i18n::text(&app, "native.errors.parseTorrent").replace("{{path}}", &path)
            })?;

            let b64 = b64engine.encode(&content);
            let mut trackers = vec![];

            if let Some(announce_list) = torrent.announce_list.as_ref() {
                announce_list.iter().for_each(|urls| {
                    if !trackers.is_empty() {
                        trackers.push("".into());
                    }
                    urls.iter().for_each(|url| trackers.push(url.clone()));
                })
            } else if let Some(announce) = torrent.announce.as_ref() {
                trackers.push(announce.clone());
            }

            Ok(TorrentReadResult {
                torrent_path: path,
                metadata: b64,
                name: torrent.name.clone(),
                length: torrent.length,
                hash,
                files: torrent.files.map(|v| {
                    v.into_iter()
                        .map(|f| TorrentFileEntry {
                            name: f.path.to_string_lossy().into(),
                            length: f.length,
                        })
                        .collect()
                }),
                trackers,
            })
        }
    }
}

#[tauri::command]
pub async fn remove_file(path: String) {
    if path.to_lowercase().ends_with(".torrent") && std::fs::remove_file(path.clone()).is_err() {
        println!("Unable to remove file {path}");
    }
}

#[tauri::command]
pub async fn shell_open(path: String, reveal: bool) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    let path = path.replace('/', "\\");

    if reveal {
        if let Err(err) = opener::reveal(path.clone()) {
            // if reveal action failed it's possible file is not yet created or is
            // partially downloaded and has .part suffix, so try again to just
            // open the parent folder
            let path = std::path::Path::new(&path);
            if let Some(path) = path.parent() {
                return opener::open(path).map_err(|e| e.to_string());
            }
            return Err(err.to_string());
        }
    } else {
        opener::open(path).map_err(|e| e.to_string())?
    }
    Ok(())
}

#[tauri::command]
pub async fn set_poller_config(
    poller_handle: State<'_, PollerHandle>,
    configs: Vec<PollerConfig>,
    toast: bool,
    sound: bool,
) -> Result<(), ()> {
    let mut poller = poller_handle.0.lock().await;
    poller.set_configs(configs, toast, sound);
    Ok(())
}

#[tauri::command]
pub async fn app_integration(mode: String) -> bool {
    crate::integrations::app_integration_impl(mode)
}

#[tauri::command]
pub async fn get_file_stats(path: String) -> FileStats {
    if let Ok(metadata) = std::path::PathBuf::from(path.clone()).metadata() {
        if metadata.is_file() {
            return FileStats {
                files: 1,
                size: metadata.len(),
            };
        } else if let Ok(entries) = lava_torrent::list_dir(path) {
            return FileStats {
                files: entries.len() as i64,
                size: entries.iter().fold(0, |a, (_, s)| a + s),
            };
        }
    };
    FileStats { files: -1, size: 0 }
}

#[tauri::command]
pub async fn create_torrent(
    window: tauri::Window,
    creation_requests_handle: State<'_, CreationRequestsHandle>,
    info: TorrentCreateInfo,
) -> Result<(), String> {
    let label_split: Vec<&str> = window.label().split('-').collect();

    if label_split.len() != 2 {
        return Err(i18n::text(window.app_handle(), "native.errors.invalidWindow"));
    }

    let id = label_split[1]
        .parse::<i32>()
        .map_err(|_| i18n::text(window.app_handle(), "native.errors.invalidWindow"))?;

    let mut requests = creation_requests_handle.0.lock().await;
    requests.add(id, info).map_err(|e| e.to_string())?;

    Ok(())
}

#[tauri::command]
pub async fn check_create_torrent(
    window: tauri::Window,
    creation_requests_handle: State<'_, CreationRequestsHandle>,
) -> Result<CreateCheckResult, String> {
    let label_split: Vec<&str> = window.label().split('-').collect();

    if label_split.len() != 2 {
        return Err(i18n::text(window.app_handle(), "native.errors.invalidWindow"));
    }

    let id = label_split[1]
        .parse::<i32>()
        .map_err(|_| i18n::text(window.app_handle(), "native.errors.invalidWindow"))?;

    let mut requests = creation_requests_handle.0.lock().await;

    Ok(requests.check(id))
}

#[tauri::command]
pub async fn cancel_create_torrent(
    window: tauri::Window,
    creation_requests_handle: State<'_, CreationRequestsHandle>,
) -> Result<(), String> {
    let label_split: Vec<&str> = window.label().split('-').collect();

    if label_split.len() != 2 {
        return Err(i18n::text(window.app_handle(), "native.errors.invalidWindow"));
    }

    let id = label_split[1]
        .parse::<i32>()
        .map_err(|_| i18n::text(window.app_handle(), "native.errors.invalidWindow"))?;

    let mut requests = creation_requests_handle.0.lock().await;

    requests.cancel(id)
        .map_err(|error| localize_creation_error(window.app_handle(), error))
}

#[tauri::command]
pub async fn save_create_torrent(
    window: tauri::Window,
    creation_requests_handle: State<'_, CreationRequestsHandle>,
    path: String,
    source_path: String,
) -> Result<(), String> {
    let label_split: Vec<&str> = window.label().split('-').collect();

    if label_split.len() != 2 {
        return Err(i18n::text(window.app_handle(), "native.errors.invalidWindow"));
    }

    let id = label_split[1]
        .parse::<i32>()
        .map_err(|_| i18n::text(window.app_handle(), "native.errors.invalidWindow"))?;

    let path = torrent_save_path(path, &source_path).map_err(|e| e.to_string())?;
    let mut requests = creation_requests_handle.0.lock().await;
    requests.save(id, &path)
        .map_err(|error| localize_creation_error(window.app_handle(), error))
}

fn torrent_save_path(path: String, source_path: &str) -> std::io::Result<String> {
    let canonicalize = |p: &str| match fs::canonicalize(p) {
        Ok(path) => Ok(Some(path)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    };
    let Some(target) = canonicalize(&path)? else {
        return Ok(path);
    };
    if canonicalize(source_path)? == Some(target) {
        let path = path.trim_end_matches(std::path::is_separator);
        Ok(format!("{path}.torrent"))
    } else {
        Ok(path)
    }
}

#[derive(serde::Serialize, Clone)]
struct PassEventData {
    from: String,
    payload: String,
}

#[tauri::command]
pub async fn pass_to_window(
    app_handle: tauri::AppHandle,
    window: tauri::Window,
    to: String,
    payload: String,
) {
    let _ = app_handle.emit_to(
        EventTarget::window(to.as_str()),
        "pass-from-window",
        PassEventData {
            from: window.label().to_string(),
            payload,
        },
    );
}

#[tauri::command]
pub async fn list_system_fonts() -> Vec<String> {
    system_fonts::query_all()
}

#[tauri::command]
pub fn create_tray(app_handle: tauri::AppHandle) {
    if app_handle.tray_by_id(tray::TRAY_ID).is_none() {
        tray::create_tray(app_handle);
    }
}

#[tauri::command]
pub async fn save_text_file(app: tauri::AppHandle, contents: String, path: String) -> Result<(), String> {
    fs::write(path, contents).map_err(|e| {
        i18n::text(&app, "native.errors.writeFile").replace("{{error}}", &e.to_string())
    })
}

#[tauri::command]
pub async fn load_text_file(app: tauri::AppHandle, path: String) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| {
        i18n::text(&app, "native.errors.loadFile").replace("{{error}}", &e.to_string())
    })
}

fn localize_creation_error(app: &tauri::AppHandle, error: String) -> String {
    if error == "Torrent build request not found" {
        i18n::text(app, "createTorrent.errors.notFound")
    } else {
        error
    }
}

#[tauri::command]
pub fn set_language(app: tauri::AppHandle, language: String) -> Result<(), String> {
    *app.state::<i18n::Language>().0.write().unwrap() = language
        .parse::<i18n::SupportedLanguage>()
        .unwrap_or_default();
    tray::refresh_menu(&app);
    #[cfg(target_os = "macos")]
    app.set_menu(crate::macos::make_menu(&app).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    Ok(())
}
