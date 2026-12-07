#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Native TrguiNG: eframe window sharing the UI from trguing-core.
//!
//! Usage: `trguing-native [RPC_URL] [USER] [PASSWORD]`
//! Environment fallbacks: TRANSMISSION_URL / TRANSMISSION_USER / TRANSMISSION_PASS.
//!
//! Server tabs mirror the original's tab strip: `app.openTabs`, `app.lastTab`
//! and `app.showTabStrip` from the config document. Every open tab is an
//! independent session (connection plus app state); only the active tab polls.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui;

use trguing_core::app::{AppData, DetailsTab, PollShare};
use trguing_core::config;
use trguing_core::rpc::{self, Connection, PollEvent, PollRequest};
use trguing_core::tabs::{self, TabState};
use trguing_core::transport::rpc_call;

const POLL_INTERVAL: Duration = Duration::from_secs(2);
const DETAILS_INTERVAL: Duration = Duration::from_secs(5);

/// One server tab: its connection and independent app state.
struct Session {
    name: String,
    connection: Connection,
    data: AppData,
    last_title: String,
    share: Arc<Mutex<PollShare>>,
    poll: Option<PollHandle>,
}

/// The active tab's polling thread; cancelled when the tab stops being active.
struct PollHandle {
    cancel: Arc<AtomicBool>,
    handle: thread::JoinHandle<()>,
}

struct App {
    tabs: TabState,
    servers: Vec<(String, Connection)>,
    sessions: Vec<Session>,
    active: usize,
    /// Bumped on every tab switch; events tagged with an older generation are
    /// dropped so a cancelled thread cannot feed the wrong session.
    generation: u64,
    rx: Receiver<(u64, PollEvent)>,
    tx: Sender<(u64, PollEvent)>,
    config_path: PathBuf,
    config_text: String,
    last_size: [u32; 2],
}

impl App {
    fn make_session(name: &str, connection: Connection, config_text: &str) -> Session {
        let mut data = AppData::default();
        data.connection = connection.clone();
        data.set_hostname();
        config::load(&mut data, config_text);
        Session {
            name: name.to_string(),
            connection,
            data,
            last_title: String::new(),
            share: Arc::new(Mutex::new(PollShare::default())),
            poll: None,
        }
    }

    fn stop_poll(&mut self) {
        if let Some(session) = self.sessions.get_mut(self.active) {
            if let Some(handle) = session.poll.take() {
                handle.cancel.store(true, Ordering::Relaxed);
                let _ = handle.handle.join();
            }
        }
    }

    fn start_poll(&mut self) {
        let Some(session) = self.sessions.get_mut(self.active) else {
            return;
        };
        session.share.lock().unwrap().poll_fields = session.data.poll_fields();
        let connection = session.connection.clone();
        let share = session.share.clone();
        let tx = self.tx.clone();
        let gen = self.generation;
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_for_thread = cancel.clone();
        let handle = thread::spawn(move || poll_loop(connection, share, tx, gen, cancel_for_thread));
        session.poll = Some(PollHandle { cancel, handle });
    }

    /// `switchTab`: activate an open tab.
    fn switch_to(&mut self, index: usize) {
        if index >= self.sessions.len() || index == self.active {
            return;
        }
        self.stop_poll();
        self.active = index;
        self.tabs.last = index;
        self.generation += 1;
        self.start_poll();
    }

    /// `openTab`: open a configured server in a new tab and focus it.
    fn open_server(&mut self, name: &str) {
        let connection = match self.servers.iter().find(|(server, _)| server == name) {
            Some((_, connection)) => connection.clone(),
            None => return,
        };
        self.tabs.open_tab(name);
        self.stop_poll();
        self.sessions
            .push(Self::make_session(name, connection, &self.config_text));
        self.active = self.sessions.len() - 1;
        self.tabs.last = self.active;
        self.generation += 1;
        self.start_poll();
    }

    /// `closeTab`: remove a tab and refocus per the state machine's rules.
    fn close_tab(&mut self, index: usize) {
        if index >= self.sessions.len() {
            return;
        }
        if index == self.active {
            self.stop_poll();
        }
        self.sessions.remove(index);
        self.tabs.close_tab(index);
        if self.sessions.is_empty() {
            return;
        }
        self.active = self.tabs.last.min(self.sessions.len() - 1);
        self.generation += 1;
        self.start_poll();
    }

    fn draw_tab_strip(&mut self, ui: &mut egui::Ui) {
        let unopened: Vec<String> = self
            .servers
            .iter()
            .map(|(name, _)| name.clone())
            .filter(|name| !self.tabs.open.contains(name))
            .collect();
        let mut switch_to = None;
        let mut close = None;
        let mut open = None;
        ui.horizontal(|ui| {
            for (index, session) in self.sessions.iter().enumerate() {
                let selected = index == self.active;
                if ui.selectable_label(selected, session.name.clone()).clicked() {
                    switch_to = Some(index);
                }
                if ui.small_button("x").clicked() {
                    close = Some(index);
                }
            }
            if !unopened.is_empty() {
                ui.menu_button("+", |ui| {
                    ui.label("Connect");
                    for name in &unopened {
                        if ui.button(name.clone()).clicked() {
                            open = Some(name.clone());
                            ui.close();
                        }
                    }
                });
            }
        });
        if let Some(index) = switch_to {
            self.switch_to(index);
        }
        if let Some(index) = close {
            self.close_tab(index);
        }
        if let Some(name) = open {
            self.open_server(&name);
        }
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let mut got_event = false;
        while let Ok((gen, event)) = self.rx.try_recv() {
            if gen == self.generation {
                self.sessions[self.active].data.handle_event(event);
                got_event = true;
            }
        }
        if got_event {
            ctx.request_repaint();
        }

        // mod+TAB / mod+shift+TAB cycle through tabs, like the original.
        if !self.sessions.is_empty()
            && ctx.input(|i| i.modifiers.ctrl)
            && ctx.input(|i| i.key_pressed(egui::Key::Tab))
        {
            let shift = ctx.input(|i| i.modifiers.shift);
            let next = if shift {
                (self.active + self.sessions.len() - 1) % self.sessions.len()
            } else {
                (self.active + 1) % self.sessions.len()
            };
            self.switch_to(next);
        }

        if !self.sessions.is_empty() {
            {
                let session = &self.sessions[self.active];
                let mut share = session.share.lock().unwrap();
                share.details_target = if session.data.show_details_panel {
                    session.data.current_details_id()
                } else {
                    None
                };
                share.stats_needed = session.data.details_tab == DetailsTab::ServerStats;
                share.poll_fields = session.data.poll_fields();
            }

            // Persist changed port fields back into the config document.
            if let Some(new) =
                config::update_text(&self.sessions[self.active].data, &self.config_text)
            {
                self.config_text = new.clone();
                let _ = std::fs::write(&self.config_path, new);
            }
            if let Some(new) = tabs::update_tabs(&self.config_text, &self.tabs) {
                self.config_text = new.clone();
                let _ = std::fs::write(&self.config_path, new);
            }
        }

        // Wayland may not report the window rect; keep the last known size then.
        if let Some(rect) = ctx.input(|i| i.viewport().inner_rect) {
            self.last_size = [rect.width() as u32, rect.height() as u32];
        }

        ctx.request_repaint_after(Duration::from_secs(1));
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.sessions.is_empty() {
            // No open tabs: a button per configured server, like the
            // original's empty state.
            let names: Vec<String> = self.servers.iter().map(|(name, _)| name.clone()).collect();
            let mut open = None;
            egui::CentralPanel::default().show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(40.0);
                    for name in &names {
                        if ui.button(name.clone()).clicked() {
                            open = Some(name.clone());
                        }
                    }
                });
            });
            if let Some(name) = open {
                self.open_server(&name);
            }
            return;
        }
        if self.tabs.show_strip {
            egui::Panel::top("server_tabs").show(ui, |ui| self.draw_tab_strip(ui));
        }
        let session = &mut self.sessions[self.active];
        trguing_core::ui::draw(&mut session.data, ui);

        let title = trguing_core::ui::window_title(&session.data);
        if title != session.last_title {
            session.last_title = title.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
        }
    }

    fn save(&mut self, _storage: &mut dyn eframe::Storage) {
        if let Some(new) = config::update_window_size(&self.config_text, self.last_size) {
            let _ = std::fs::create_dir_all(self.config_path.parent().expect("config dir"));
            let _ = std::fs::write(&self.config_path, new);
        }
    }
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    let config_path = config_path();
    let _ = std::fs::create_dir_all(config_path.parent().expect("config dir"));
    let config_text = load_config(&config_path);
    let servers = tabs::servers(&config_text);
    let server_names: Vec<String> = servers.iter().map(|(name, _)| name.clone()).collect();
    let mut tabs = tabs::load_tabs(&config_text, &server_names);

    let mut sessions: Vec<Session> = Vec::new();
    if servers.is_empty() {
        // No configured servers: a single implicit tab from CLI args, env or
        // the localhost default.
        let connection = fallback_connection(&args);
        let name = host_of(&connection.url);
        tabs.open_tab(&name);
        sessions.push(App::make_session(&name, connection, &config_text));
    } else {
        for name in &tabs.open {
            if let Some((_, connection)) = servers.iter().find(|(server, _)| server == name) {
                sessions.push(App::make_session(name, connection.clone(), &config_text));
            }
        }
    }
    let active = tabs.last.min(sessions.len().saturating_sub(1));

    let size = config::window_size(&config_text).unwrap_or([1280, 800]);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([size[0] as f32, size[1] as f32])
            .with_title("Transmission GUI"),
        ..Default::default()
    };

    let (tx, rx) = channel::<(u64, PollEvent)>();
    let mut app = App {
        tabs,
        servers,
        sessions,
        active,
        generation: 0,
        rx,
        tx: tx.clone(),
        config_path,
        config_text,
        last_size: size,
    };
    app.start_poll();

    eframe::run_native(
        "TrguiNG",
        options,
        Box::new(move |_cc| Ok(Box::new(app))),
    )
    .map(|_| ())
}

/// CLI args > env > localhost default, for the implicit tab.
fn fallback_connection(args: &[String]) -> Connection {
    let pick = |index: usize, env: &str| -> Option<String> {
        args.get(index).cloned().or_else(|| std::env::var(env).ok())
    };
    Connection {
        url: pick(1, "TRANSMISSION_URL")
            .unwrap_or_else(|| "http://localhost:9091/transmission/rpc".to_string()),
        username: pick(2, "TRANSMISSION_USER").unwrap_or_default(),
        password: pick(3, "TRANSMISSION_PASS").unwrap_or_default(),
    }
}

/// Host part of an RPC url, used as the implicit tab's name.
fn host_of(url: &str) -> String {
    let after_scheme = url.find("://").map(|i| &url[i + 3..]).unwrap_or(url);
    after_scheme
        .split(['/', ':'])
        .next()
        .unwrap_or(after_scheme)
        .to_string()
}

fn poll_loop(
    connection: Connection,
    share: Arc<Mutex<PollShare>>,
    tx: Sender<(u64, PollEvent)>,
    gen: u64,
    cancel: Arc<AtomicBool>,
) {
    let mut session_id: Option<String> = None;
    let mut once_done = false;
    let mut last_details: Option<u32> = None;
    let mut details_sent_at: Option<Instant> = None;

    loop {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        thread::sleep(POLL_INTERVAL);

        // Session info.
        let body = rpc::request_body(&PollRequest::Session { all: !once_done });
        match rpc_call(&connection, &mut session_id, &body) {
            Ok((status, _sid, text)) if (200..300).contains(&status) => {
                match rpc::parse_response(&text).and_then(rpc::parse_session) {
                    Ok(map) => {
                        once_done = true;
                        let _ = tx.send((gen, PollEvent::Session(Ok(map))));
                    }
                    Err(e) => {
                        let _ = tx.send((gen, PollEvent::Session(Err(e))));
                    }
                }
            }
            Ok((status, _, _)) => {
                let _ = tx.send((gen, PollEvent::Session(Err(format!("HTTP error: {status}")))));
            }
            Err(e) => {
                let _ = tx.send((gen, PollEvent::Session(Err(e))));
            }
        }

        // Torrent list.
        let fields = share.lock().unwrap().poll_fields.clone();
        if !fields.is_empty() {
            let body = rpc::request_body(&PollRequest::Torrents { fields });
            match rpc_call(&connection, &mut session_id, &body) {
                Ok((status, _sid, text)) if (200..300).contains(&status) => {
                    match rpc::parse_response(&text).and_then(rpc::parse_torrents) {
                        Ok(list) => {
                            let _ = tx.send((gen, PollEvent::Torrents(Ok(list))));
                        }
                        Err(e) => {
                            let _ = tx.send((gen, PollEvent::Torrents(Err(e))));
                        }
                    }
                }
                Ok((status, _, _)) => {
                    let _ = tx.send((gen, PollEvent::Torrents(Err(format!("HTTP error: {status}")))));
                }
                Err(e) => {
                    let _ = tx.send((gen, PollEvent::Torrents(Err(e))));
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
                        .map(|t| t.elapsed() >= DETAILS_INTERVAL)
                        .unwrap_or(true)
            }
            None => false,
        };
        if let Some(id) = target {
            if details_due {
                last_details = Some(id);
                details_sent_at = Some(Instant::now());
                let body = rpc::request_body(&PollRequest::Details(id));
                match rpc_call(&connection, &mut session_id, &body) {
                    Ok((status, _sid, text)) if (200..300).contains(&status) => {
                        match rpc::parse_response(&text).and_then(|a| rpc::parse_torrent_details(a, id)) {
                            Ok(t) => {
                                let _ = tx.send((gen, PollEvent::Details(Ok(t))));
                            }
                            Err(e) => {
                                let _ = tx.send((gen, PollEvent::Details(Err(e))));
                            }
                        }
                    }
                    Ok((status, _, _)) => {
                        let _ = tx
                            .send((gen, PollEvent::Details(Err(format!("HTTP error: {status}")))));
                    }
                    Err(e) => {
                        let _ = tx.send((gen, PollEvent::Details(Err(e))));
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
            match rpc_call(&connection, &mut session_id, &body) {
                Ok((status, _sid, text)) if (200..300).contains(&status) => {
                    match rpc::parse_response(&text).and_then(rpc::parse_stats) {
                        Ok(stats) => {
                            let _ = tx.send((gen, PollEvent::Stats(Ok(stats))));
                        }
                        Err(e) => {
                            let _ = tx.send((gen, PollEvent::Stats(Err(e))));
                        }
                    }
                }
                Ok((status, _, _)) => {
                    let _ = tx.send((gen, PollEvent::Stats(Err(format!("HTTP error: {status}")))));
                }
                Err(e) => {
                    let _ = tx.send((gen, PollEvent::Stats(Err(e))));
                }
            }
        }
    }
}

/// The port's own config file: the platform config directory straight up
/// (no app identifier), named `trguing-rs.json` so the React app's
/// `trguing.json` is never touched.
fn config_path() -> PathBuf {
    config_base().join("trguing-rs.json")
}

fn config_base() -> PathBuf {
    if cfg!(target_os = "macos") {
        std::env::var("HOME")
            .map(PathBuf::from)
            .unwrap_or_default()
            .join("Library/Application Support")
    } else if cfg!(windows) {
        std::env::var("APPDATA").map(PathBuf::from).unwrap_or_default()
    } else {
        std::env::var("XDG_CONFIG_HOME")
            .ok()
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                std::env::var("HOME")
                    .map(|home| PathBuf::from(home).join(".config"))
                    .unwrap_or_default()
            })
    }
}

/// Read the port's config, seeding it once from the React app's
/// `trguing.json` when the port's file does not exist yet. The original file
/// is only ever read, never written.
fn load_config(path: &Path) -> String {
    if let Ok(text) = std::fs::read_to_string(path) {
        return text;
    }
    let legacy = path.with_file_name("trguing.json");
    if let Ok(seed) = std::fs::read_to_string(&legacy) {
        let _ = std::fs::write(path, &seed);
        return seed;
    }
    String::new()
}