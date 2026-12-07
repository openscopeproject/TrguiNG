//! Web build of TrguiNG: the same egui UI compiled to WASM, served as
//! static assets by the transmission daemon (`TRANSMISSION_WEB_HOME`).
//!
//! The RPC endpoint is always the relative `../rpc` path against the serving
//! origin, like the React web build's same-origin connection; server entries
//! in the config are ignored.

// The web crate only makes sense compiled for the browser.
#![cfg(target_arch = "wasm32")]
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use wasm_bindgen::prelude::*;

use trguing_core::app::{AppData, DetailsTab, PollShare};
use trguing_core::config;
use trguing_core::rpc::{self, Connection, PollEvent, PollRequest};
use trguing_core::transport::rpc_call;

const POLL_INTERVAL: Duration = Duration::from_secs(2);
const DETAILS_INTERVAL: Duration = Duration::from_secs(5);

/// Wall-clock milliseconds. `std::time::Instant::now()` panics on
/// wasm32-unknown-unknown ("time not implemented on this platform").
fn now_ms() -> u64 {
    js_sys::Date::now() as u64
}

struct App {
    data: AppData,
    rx: Receiver<PollEvent>,
    share: Arc<Mutex<PollShare>>,
    last_title: String,
    config_text: String,
}

/// The port's own localStorage key; the React web build's `trguing-config`
/// is only ever read, never written.
const CONFIG_KEY: &str = "trguing-config-rs";
const LEGACY_KEY: &str = "trguing-config";

fn read_config_text() -> String {
    let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) else {
        return String::new();
    };
    if let Some(text) = storage.get_item(CONFIG_KEY).ok().flatten() {
        return text;
    }
    // Seed once from the React app's key when the port's key is absent.
    if let Some(seed) = storage.get_item(LEGACY_KEY).ok().flatten() {
        let _ = storage.set_item(CONFIG_KEY, &seed);
        return seed;
    }
    String::new()
}

fn write_config_text(text: &str) {
    if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = storage.set_item(CONFIG_KEY, text);
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let mut got_event = false;
        while let Ok(event) = self.rx.try_recv() {
            self.data.handle_event(event);
            got_event = true;
        }
        if got_event {
            ctx.request_repaint();
        }

        {
            let mut share = self.share.lock().unwrap();
            share.details_target = if self.data.show_details_panel {
                self.data.current_details_id()
            } else {
                None
            };
            share.stats_needed = self.data.details_tab == DetailsTab::ServerStats;
            share.poll_fields = self.data.poll_fields();
        }

        // Persist changed port fields back into localStorage.
        if let Some(new) = config::update_text(&self.data, &self.config_text) {
            self.config_text = new.clone();
            write_config_text(&new);
        }

        ctx.request_repaint_after(Duration::from_secs(1));
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        trguing_core::ui::draw(&mut self.data, ui);

        let title = trguing_core::ui::window_title(&self.data);
        if title != self.last_title {
            self.last_title = title.clone();
            if let Some(window) = web_sys::window() {
                if let Some(document) = window.document() {
                    let _ = document.set_title(&title);
                }
            }
        }
    }
}

/// The web build always talks to the daemon serving the page: the relative
/// `../rpc` endpoint the React web app uses for same-origin connections.
/// Server entries in the config are ignored.
fn connection() -> Connection {
    Connection {
        url: "../rpc".to_string(),
        username: String::new(),
        password: String::new(),
    }
}

#[wasm_bindgen(start)]
pub async fn start() -> Result<(), JsValue> {
    let config_text = read_config_text();
    let connection = connection();
    let mut data = AppData::default();
    config::load(&mut data, &config_text);
    data.connection = connection.clone();
    data.set_hostname();
    // The relative url has no host part; show the serving origin instead.
    if let Some(host) = web_sys::window().and_then(|w| w.location().host().ok()) {
        data.hostname = host;
    }

    let (tx, rx) = channel::<PollEvent>();
    let share = Arc::new(Mutex::new(PollShare::default()));

    let document = web_sys::window()
        .and_then(|w| w.document())
        .ok_or_else(|| JsValue::from_str("no document"))?;
    let canvas = document
        .get_element_by_id("the_canvas_id")
        .ok_or_else(|| JsValue::from_str("no canvas element"))?
        .dyn_into::<web_sys::HtmlCanvasElement>()?;

    let runner = eframe::WebRunner::new();
    runner
        .start(
            canvas,
            eframe::WebOptions::default(),
            Box::new(move |cc| {
                // Polling must repaint through the runner's context.
                spawn_polling(connection, share.clone(), tx.clone(), cc.egui_ctx.clone());
                Ok(Box::new(App {
                    data,
                    rx,
                    share,
                    last_title: String::new(),
                    config_text,
                }))
            }),
        )
        .await?;
    // The runner owns the JS callbacks driving the app; keep it alive for the page lifetime.
    std::mem::forget(runner);
    Ok(())
}

fn spawn_polling(
    connection: Connection,
    share: Arc<Mutex<PollShare>>,
    tx: Sender<PollEvent>,
    ctx: egui::Context,
) {
    wasm_bindgen_futures::spawn_local(async move {
        let mut session_id: Option<String> = None;
        let mut once_done = false;
        let mut last_details: Option<u32> = None;
        let mut details_sent_at: Option<u64> = None;

        loop {
            // Session info.
            let body = rpc::request_body(&PollRequest::Session { all: !once_done });
            match rpc_call(&connection, &mut session_id, &body).await {
                Ok((status, _sid, text)) if (200..300).contains(&status) => {
                    match rpc::parse_response(&text).and_then(rpc::parse_session) {
                        Ok(map) => {
                            once_done = true;
                            let _ = tx.send(PollEvent::Session(Ok(map)));
                        }
                        Err(e) => {
                            let _ = tx.send(PollEvent::Session(Err(e)));
                        }
                    }
                }
                Ok((status, _, _)) => {
                    let _ = tx.send(PollEvent::Session(Err(format!("HTTP error: {status}"))));
                }
                Err(e) => {
                    let _ = tx.send(PollEvent::Session(Err(e)));
                }
            }

            // Torrent list.
            let fields = share.lock().unwrap().poll_fields.clone();
            if !fields.is_empty() {
                let body = rpc::request_body(&PollRequest::Torrents { fields });
                match rpc_call(&connection, &mut session_id, &body).await {
                    Ok((status, _sid, text)) if (200..300).contains(&status) => {
                        match rpc::parse_response(&text).and_then(rpc::parse_torrents) {
                            Ok(list) => {
                                let _ = tx.send(PollEvent::Torrents(Ok(list)));
                            }
                            Err(e) => {
                                let _ = tx.send(PollEvent::Torrents(Err(e)));
                            }
                        }
                    }
                    Ok((status, _, _)) => {
                        let _ = tx.send(PollEvent::Torrents(Err(format!("HTTP error: {status}"))));
                    }
                    Err(e) => {
                        let _ = tx.send(PollEvent::Torrents(Err(e)));
                    }
                }
            }

            // Details of the selected torrent.
            let (target, stats_needed) = {
                let share = share.lock().unwrap();
                (share.details_target, share.stats_needed)
            };
            let details_due = match target {
                Some(id) => {
                    last_details != Some(id)
                        || details_sent_at
                            .map(|t| now_ms() - t >= DETAILS_INTERVAL.as_millis() as u64)
                            .unwrap_or(true)
                }
                None => false,
            };
            if let Some(id) = target {
                if details_due {
                    last_details = Some(id);
                    details_sent_at = Some(now_ms());
                    let body = rpc::request_body(&PollRequest::Details(id));
                    match rpc_call(&connection, &mut session_id, &body).await {
                        Ok((status, _sid, text)) if (200..300).contains(&status) => {
                            match rpc::parse_response(&text).and_then(|a| rpc::parse_torrent_details(a, id)) {
                                Ok(t) => {
                                    let _ = tx.send(PollEvent::Details(Ok(t)));
                                }
                                Err(e) => {
                                    let _ = tx.send(PollEvent::Details(Err(e)));
                                }
                            }
                        }
                        Ok((status, _, _)) => {
                            let _ = tx.send(PollEvent::Details(Err(format!("HTTP error: {status}"))));
                        }
                        Err(e) => {
                            let _ = tx.send(PollEvent::Details(Err(e)));
                        }
                    }
                }
            } else {
                last_details = None;
                details_sent_at = None;
            }

            // Session statistics, only while the Server statistics tab is open.
            if stats_needed {
                let body = rpc::request_body(&PollRequest::Stats);
                match rpc_call(&connection, &mut session_id, &body).await {
                    Ok((status, _sid, text)) if (200..300).contains(&status) => {
                        match rpc::parse_response(&text).and_then(rpc::parse_stats) {
                            Ok(stats) => {
                                let _ = tx.send(PollEvent::Stats(Ok(stats)));
                            }
                            Err(e) => {
                                let _ = tx.send(PollEvent::Stats(Err(e)));
                            }
                        }
                    }
                    Ok((status, _, _)) => {
                        let _ = tx.send(PollEvent::Stats(Err(format!("HTTP error: {status}"))));
                    }
                    Err(e) => {
                        let _ = tx.send(PollEvent::Stats(Err(e)));
                    }
                }
            }

            ctx.request_repaint();
            gloo_timers::future::sleep(POLL_INTERVAL).await;
        }
    });
}