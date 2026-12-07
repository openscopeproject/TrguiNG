//! Transmission JSON-RPC request building and response parsing.

use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::fields::{SESSION_FIELDS, SESSION_ONCE_FIELDS, TORRENT_ALL_FIELDS};
use crate::torrent::Torrent;

#[derive(Clone, Debug)]
pub struct Connection {
    pub url: String,
    pub username: String,
    pub password: String,
}

#[derive(Clone, Debug)]
pub enum PollRequest {
    /// `all` selects the one-time full field set on the first session poll.
    Session { all: bool },
    Torrents { fields: Vec<String> },
    Details(u32),
    Stats,
}

pub enum PollEvent {
    Session(Result<Map<String, Value>, String>),
    Torrents(Result<Vec<Torrent>, String>),
    Details(Result<Torrent, String>),
    Stats(Result<SessionStatistics, String>),
}

pub fn request_body(req: &PollRequest) -> String {
    match req {
        PollRequest::Session { all } => {
            let mut fields: Vec<&str> = SESSION_FIELDS.to_vec();
            if *all {
                fields.extend_from_slice(SESSION_ONCE_FIELDS);
            }
            json!({ "method": "session-get", "arguments": { "fields": fields } }).to_string()
        }
        PollRequest::Torrents { fields } => {
            json!({ "method": "torrent-get", "arguments": { "fields": fields } }).to_string()
        }
        PollRequest::Details(id) => {
            json!({
                "method": "torrent-get",
                "arguments": { "fields": TORRENT_ALL_FIELDS, "ids": [id] },
            })
            .to_string()
        }
        PollRequest::Stats => json!({ "method": "session-stats" }).to_string(),
    }
}

/// Parse a JSON-RPC response envelope, returning `arguments`.
pub fn parse_response(text: &str) -> Result<Value, String> {
    let value: Value =
        serde_json::from_str(text).map_err(|e| format!("Invalid server response: {e}"))?;
    let result = value.get("result").and_then(|v| v.as_str()).unwrap_or("");
    if result != "success" {
        return Err(if result.is_empty() {
            "Server does not appear to be transmission daemon".to_string()
        } else {
            result.to_string()
        });
    }
    Ok(value.get("arguments").cloned().unwrap_or(Value::Null))
}

pub fn parse_session(args: Value) -> Result<Map<String, Value>, String> {
    args.as_object().cloned().ok_or_else(|| {
        "Server does not appear to be transmission daemon".to_string()
    })
}

fn torrents_array(args: &Value) -> Result<&Vec<Value>, String> {
    args.get("torrents")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "Invalid torrents response".to_string())
}

pub fn parse_torrents(args: Value) -> Result<Vec<Torrent>, String> {
    let arr = torrents_array(&args)?;
    arr.iter()
        .map(|t| {
            serde_json::from_value(t.clone())
                .map_err(|e| format!("Invalid torrent data: {e}"))
        })
        .collect()
}

pub fn parse_torrent_details(args: Value, id: u32) -> Result<Torrent, String> {
    let arr = torrents_array(&args)?;
    arr.iter()
        .find(|t| t.get("id").and_then(|v| v.as_u64()) == Some(u64::from(id)))
        .ok_or_else(|| format!("Torrent not found: {id}"))
        .and_then(|t| {
            serde_json::from_value(t.clone()).map_err(|e| format!("Invalid torrent data: {e}"))
        })
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct StatEntry {
    pub uploaded_bytes: u64,
    pub downloaded_bytes: u64,
    pub files_added: u64,
    pub session_count: u64,
    pub seconds_active: u64,
}

#[derive(Clone, Debug, Default)]
pub struct SessionStatistics {
    pub current: StatEntry,
    pub cumulative: StatEntry,
}

pub fn parse_stats(args: Value) -> Result<SessionStatistics, String> {
    let entry = |key: &str| -> Result<StatEntry, String> {
        args.get(key)
            .ok_or_else(|| "Invalid session stats response".to_string())
            .and_then(|v| {
                serde_json::from_value(v.clone())
                    .map_err(|e| format!("Invalid session stats: {e}"))
            })
    };
    Ok(SessionStatistics {
        current: entry("current-stats")?,
        cumulative: entry("cumulative-stats")?,
    })
}