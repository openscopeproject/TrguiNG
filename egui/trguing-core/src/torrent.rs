//! Torrent / tracker / file / peer models and the cached-field processing
//! that mirrors `src/rpc/torrent.ts`.

use serde::Deserialize;

pub const STATUS_STOPPED: u8 = 0;
pub const STATUS_QUEUED_TO_VERIFY: u8 = 1;
pub const STATUS_VERIFYING: u8 = 2;
pub const STATUS_QUEUED_TO_DOWNLOAD: u8 = 3;
pub const STATUS_DOWNLOADING: u8 = 4;
pub const STATUS_QUEUED_TO_SEED: u8 = 5;
pub const STATUS_SEEDING: u8 = 6;

/// `wanted` may arrive as a bool (new daemons) or 0/1/2 (older ones).
#[derive(Clone, Debug)]
pub enum Wanted {
    Bool(bool),
    Num(u8),
}

impl Wanted {
    pub fn is_set(&self) -> bool {
        match self {
            Wanted::Bool(b) => *b,
            Wanted::Num(n) => *n != 0,
        }
    }
}

impl Default for Wanted {
    fn default() -> Self {
        Wanted::Bool(false)
    }
}

impl<'de> Deserialize<'de> for Wanted {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(deserializer)?;
        Ok(match value {
            serde_json::Value::Bool(b) => Wanted::Bool(b),
            serde_json::Value::Number(n) => Wanted::Num(n.as_u64().unwrap_or(0) as u8),
            _ => Wanted::Bool(false),
        })
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TrackerStat {
    pub announce: String,
    pub announce_state: u8,
    pub has_announced: bool,
    pub is_backup: bool,
    pub last_announce_result: String,
    pub last_announce_succeeded: bool,
    pub last_announce_time: i64,
    pub next_announce_time: i64,
    pub download_count: i64,
    pub host: String,
    pub leecher_count: i64,
    pub seeder_count: i64,
    pub id: u32,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct TorrentFile {
    pub name: String,
    pub length: u64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TorrentFileStat {
    pub bytes_completed: u64,
    pub wanted: Wanted,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PeerStat {
    pub address: String,
    pub port: u16,
    pub client_name: String,
    pub flag_str: String,
    pub progress: f64,
    pub rate_to_peer: u64,
    pub rate_to_client: u64,
}

/// Derived peer display fields, mirroring `processPeerStats` in rpc/torrent.ts.
pub struct PeerFlags {
    pub encrypted: &'static str,
    pub from: &'static str,
    pub connection: &'static str,
    pub protocol: &'static str,
    pub status: String,
}

pub fn peer_flags(peer: &PeerStat) -> PeerFlags {
    const STATUS_FLAG_STRINGS: [(char, &str); 7] = [
        ('O', "optimistic"),
        ('D', "downloading"),
        ('d', "can download from"),
        ('U', "uploading"),
        ('u', "can upload to"),
        ('K', "not interested"),
        ('?', "peer not interested"),
    ];
    let flags = peer.flag_str.as_str();
    let status: Vec<&str> = flags
        .chars()
        .filter_map(|c| STATUS_FLAG_STRINGS.iter().find(|(f, _)| *f == c).map(|(_, s)| *s))
        .collect();
    PeerFlags {
        encrypted: if flags.contains('E') { "yes" } else { "no" },
        from: if flags.contains('X') {
            "PEX"
        } else if flags.contains('H') {
            "DHT"
        } else {
            "Tracker"
        },
        connection: if flags.contains('I') { "incoming" } else { "outgoing" },
        protocol: if flags.contains('T') { "\u{b5}TP" } else { "TCP" },
        status: status.join(", "),
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Torrent {
    pub id: u32,
    pub name: String,
    pub status: u8,
    pub total_size: u64,
    pub size_when_done: u64,
    pub left_until_done: u64,
    pub have_valid: u64,
    pub downloaded_ever: u64,
    pub uploaded_ever: u64,
    pub percent_done: f64,
    pub rate_download: u64,
    pub rate_upload: u64,
    pub eta: i64,
    pub upload_ratio: f64,
    pub added_date: i64,
    pub done_date: i64,
    pub activity_date: i64,
    pub peers_sending_to_us: u32,
    pub peers_getting_from_us: u32,
    pub download_dir: String,
    pub labels: Vec<String>,
    pub error: u32,
    pub error_string: String,
    pub bandwidth_priority: i32,
    pub queue_position: i64,
    pub seconds_seeding: u64,
    pub is_private: bool,
    pub group: String,
    #[serde(rename = "file-count")]
    pub file_count: u64,
    pub piece_count: u64,
    pub metadata_percent_complete: f64,
    pub hash_string: String,
    pub magnet_link: String,
    pub comment: String,
    pub creator: String,
    pub date_created: i64,
    pub piece_size: u64,
    pub corrupt_ever: u64,
    pub seconds_downloading: u64,
    pub download_limited: bool,
    pub download_limit: i64,
    pub upload_limited: bool,
    pub upload_limit: i64,
    pub max_connected_peers: u32,
    pub recheck_progress: f64,
    pub sequential_download: bool,
    pub tracker_stats: Vec<TrackerStat>,
    pub files: Vec<TorrentFile>,
    pub file_stats: Vec<TorrentFileStat>,
    pub peers: Vec<PeerStat>,
    /// Base64 bit map, one bit per piece.
    pub pieces: String,
    /// Per-file priorities (Low/Normal/High), parallel to `files`.
    pub priorities: Vec<u8>,

    // cached fields, filled by process_torrent()
    #[serde(skip)]
    pub cached_error: String,
    #[serde(skip)]
    pub cached_tracker_status: String,
    #[serde(skip)]
    pub cached_tracker_dl_count: i64,
    #[serde(skip)]
    pub cached_main_tracker: String,
    #[serde(skip)]
    pub cached_seeds_total: i64,
    #[serde(skip)]
    pub cached_peers_total: i64,
}

/// Default interface config `ignoredTrackerPrefixes`.
const IGNORED_TRACKER_PREFIXES: [&str; 7] = ["t", "tr", "tk", "tracker", "bt", "open", "opentracker"];

fn torrent_error(t: &Torrent) -> String {
    let mut torrent_error = t.error_string.clone();
    let mut tracker_error = String::new();
    let mut no_tracker_error = false;

    for tracker_stat in &t.tracker_stats {
        if tracker_stat.is_backup {
            continue;
        }
        let mut err = String::new();
        if tracker_stat.has_announced && !tracker_stat.last_announce_succeeded {
            err = tracker_stat.last_announce_result.clone();
        }
        if err.is_empty() || err == "Success" {
            no_tracker_error = true;
        } else if tracker_error.is_empty() {
            if err == torrent_error {
                torrent_error = String::new();
            }
            tracker_error = format!("Tracker: {err}");
        }
    }

    if no_tracker_error || t.status == STATUS_STOPPED {
        torrent_error
    } else {
        tracker_error
    }
}

/// Mirrors `getTrackerAnnounceState` in rpc/torrent.ts.
pub fn tracker_announce_state(tracker: &TrackerStat) -> String {
    if tracker.announce_state == 3 {
        return "Updating".to_string();
    }
    if tracker.has_announced {
        if tracker.last_announce_succeeded || tracker.last_announce_result == "Success" {
            return "Working".to_string();
        }
        return tracker.last_announce_result.clone();
    }
    String::new()
}

fn tracker_status(t: &Torrent) -> String {
    if t.status == STATUS_STOPPED || t.tracker_stats.is_empty() {
        return String::new();
    }
    tracker_announce_state(&t.tracker_stats[0])
}

fn tracker_dl_count(t: &Torrent) -> i64 {
    if t.status == STATUS_STOPPED || t.tracker_stats.is_empty() {
        return -1;
    }
    let mut total = 0i64;
    let mut max = -1i64;
    for tracker in &t.tracker_stats {
        max = max.max(tracker.download_count);
        total += tracker.download_count.max(0);
    }
    if max == -1 {
        -1
    } else {
        total
    }
}

/// Strip port, ignored prefixes and http(s) scheme from a tracker host,
/// mirroring `getTorrentMainTracker` in rpc/torrent.ts.
fn main_tracker(t: &Torrent) -> String {
    if t.tracker_stats.is_empty() {
        return "<No trackers>".to_string();
    }
    let mut host = t.tracker_stats[0].host.clone();

    // portRe = /:\d+$/
    if let Some(idx) = host.rfind(':') {
        let tail = &host[idx + 1..];
        if !tail.is_empty() && tail.chars().all(|c| c.is_ascii_digit()) {
            host.truncate(idx);
        }
    }

    // ^(prefix)\d*\.[^.]+\.[^.]+$ with the default ignored prefixes
    'prefix: for prefix in IGNORED_TRACKER_PREFIXES {
        if let Some(rest) = host.strip_prefix(prefix) {
            let digits = rest.chars().take_while(|c| c.is_ascii_digit()).count();
            if let Some(after) = rest[digits..].strip_prefix('.') {
                let mut parts = after.split('.');
                if let (Some(first), Some(second), None) = (parts.next(), parts.next(), parts.next())
                {
                    if !first.is_empty() && !second.is_empty() {
                        host = after.to_string();
                        break 'prefix;
                    }
                }
            }
        }
    }

    // httpRe = /^https?:\/\//
    for scheme in ["https://", "http://"] {
        if let Some(stripped) = host.strip_prefix(scheme) {
            host = stripped.to_string();
            break;
        }
    }

    host
}

fn seeds_total(t: &Torrent) -> i64 {
    let mut seeds = if t.tracker_stats.is_empty() { -1 } else { 0 };
    for tracker in &t.tracker_stats {
        seeds = seeds.max(tracker.seeder_count);
    }
    seeds
}

fn peers_total(t: &Torrent) -> i64 {
    let mut peers = if t.tracker_stats.is_empty() { -1 } else { 0 };
    for tracker in &t.tracker_stats {
        peers = peers.max(tracker.leecher_count);
    }
    peers
}

/// Compute the cached display fields, mirroring `processTorrent`.
pub fn process_torrent(mut t: Torrent) -> Torrent {
    t.download_dir = t.download_dir.replace('\\', "/");
    t.cached_error = torrent_error(&t);
    t.cached_tracker_status = tracker_status(&t);
    t.cached_tracker_dl_count = tracker_dl_count(&t);
    t.cached_main_tracker = main_tracker(&t);
    t.cached_seeds_total = seeds_total(&t);
    t.cached_peers_total = peers_total(&t);
    t
}

/// Table status string: StatusStrings plus the Magnetizing / sequential variants.
pub fn status_string(t: &Torrent) -> String {
    const STATUS_STRINGS: [&str; 7] = [
        "Stopped",
        "Waiting",
        "Verifying",
        "Waiting",
        "Downloading",
        "Waiting",
        "Seeding",
    ];
    let mut status = STATUS_STRINGS
        .get(t.status as usize)
        .copied()
        .unwrap_or("Unknown")
        .to_string();
    if t.status == STATUS_DOWNLOADING && t.piece_count == 0 {
        status = "Magnetizing".to_string();
    }
    if t.status == STATUS_DOWNLOADING && t.sequential_download {
        status = format!("{status} sequentially");
    }
    status
}

pub fn decode_pieces(t: &Torrent) -> Vec<u8> {
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    STANDARD.decode(t.pieces.as_bytes()).unwrap_or_default()
}

/// Bit `index` of the piece bitmap: set means the piece is downloaded.
pub fn piece_have(pieces: &[u8], index: usize) -> bool {
    index / 8 < pieces.len() && (pieces[index / 8] & (0x80 >> (index % 8))) != 0
}

/// Which pieces belong to wanted files, mirroring `wantedPieces` in piecescanvas.tsx.
pub fn wanted_pieces(t: &Torrent) -> Vec<bool> {
    let mut result = vec![false; t.piece_count as usize];
    let mut file_index = 0usize;
    let mut piece_index = 0usize;
    let mut total_length = 0u64;

    while total_length < t.total_size {
        let (Some(file), Some(file_stat)) = (
            t.files.get(file_index),
            t.file_stats.get(file_index),
        ) else {
            break;
        };
        total_length += file.length;
        while t.piece_size > 0 && (piece_index as u64 + 1) * t.piece_size < total_length {
            if let Some(slot) = result.get_mut(piece_index) {
                *slot |= file_stat.wanted.is_set();
            }
            piece_index += 1;
        }
        if let Some(slot) = result.get_mut(piece_index) {
            *slot |= file_stat.wanted.is_set();
        }
        if t.piece_size > 0 && (piece_index as u64 + 1) * t.piece_size == total_length {
            piece_index += 1;
        }
        file_index += 1;
    }

    result
}