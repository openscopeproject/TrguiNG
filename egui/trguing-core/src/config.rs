//! TrguiNG config compatibility layer.
//!
//! The React app persists its settings as a JSON document: natively in
//! `trguing.json` inside the platform config directory, on the web under the
//! `trguing-config` localStorage key. This module reads that document,
//! applies the subset of fields the egui port renders, and writes changed
//! fields back into the same document so foreign sections (servers, app,
//! style overrides, ...) survive untouched.

use serde_json::{Map, Value};

use crate::app::{AppData, SortBy, SortDir, SortKey};

/// Base64 alphabet and character rotation used by the React app to obfuscate
/// server passwords (`obfuscate`/`deobfuscate` in config.ts).
const B64: &[u8; 65] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/=";
const ROTATION: &str = "HfxgnvteJy86p0ZPDdIYmc5r[kOj9EowACSWG7is%VNBXMhKFa2UlL31bzu4RQTq:";

/// Status filter names, in `StatusFilters` order from config.ts.
const STATUS_FILTER_NAMES: [&str; 10] = [
    "All Torrents",
    "Downloading",
    "Completed",
    "Active",
    "Inactive",
    "Running",
    "Stopped",
    "Error",
    "Waiting",
    "Magnetizing",
];

/// Reverse of the React app's password obfuscation. Returns the input
/// unchanged when it is not obfuscated.
pub fn deobfuscate(s: &str) -> String {
    let mut b64 = String::with_capacity(s.len());
    for c in s.chars() {
        match ROTATION.find(c) {
            Some(i) => b64.push(B64[i] as char),
            None => return s.to_string(),
        }
    }
    let bytes = match base64::Engine::decode(
        &base64::engine::general_purpose::STANDARD,
        b64.as_bytes(),
    ) {
        Ok(b) => b,
        Err(_) => return s.to_string(),
    };
    let decoded = match String::from_utf8(bytes) {
        Ok(d) => d,
        Err(_) => return s.to_string(),
    };
    decoded
        .strip_prefix("TrguiNG:")
        .map(str::to_string)
        .unwrap_or_else(|| s.to_string())
}

/// First configured server's connection, credentials deobfuscated.
pub fn server_fallback(text: &str) -> Option<(String, String, String)> {
    let root: Value = serde_json::from_str(text).ok()?;
    let conn = root.get("servers")?.as_array()?.first()?.get("connection")?;
    let url = conn.get("url")?.as_str()?.to_string();
    let username = conn
        .get("username")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let password = deobfuscate(conn.get("password").and_then(Value::as_str).unwrap_or_default());
    Some((url, username, password))
}

/// Window size from `app.window.size`, if present.
pub fn window_size(text: &str) -> Option<[u32; 2]> {
    let root: Value = serde_json::from_str(text).ok()?;
    let size = root
        .get("app")?
        .get("window")?
        .get("size")?
        .as_array()?;
    if size.len() < 2 {
        return None;
    }
    Some([size[0].as_u64()? as u32, size[1].as_u64()? as u32])
}

/// Apply the config fields the port renders. Missing or unknown entries keep
/// their defaults, matching the React app's sanitize step.
pub fn load(data: &mut AppData, text: &str) {
    let Ok(root) = serde_json::from_str::<Value>(text) else {
        return;
    };
    let Some(interface) = root.get("interface").and_then(Value::as_object) else {
        return;
    };
    if let Some(t) = interface
        .get("tables")
        .and_then(Value::as_object)
        .and_then(|t| t.get("torrents"))
        .and_then(Value::as_object)
    {
        if let Some(vis) = t.get("columnVisibility").and_then(Value::as_object) {
            for (id, v) in vis {
                if let (Some(key), Some(v)) = (SortKey::from_id(id), v.as_bool()) {
                    data.column_visibility.insert(key, v);
                }
            }
        }
        if let Some(order) = t.get("columnOrder").and_then(Value::as_array) {
            let mut mapped: Vec<SortKey> = order
                .iter()
                .filter_map(Value::as_str)
                .filter_map(SortKey::from_id)
                .collect();
            // Unknown or missing columns are appended, like common.tsx.
            for key in SortKey::ALL {
                if !mapped.contains(&key) {
                    mapped.push(key);
                }
            }
            data.column_order = mapped;
        }
        if let Some(sizes) = t.get("columnSizes").and_then(Value::as_object) {
            for (id, v) in sizes {
                if let (Some(key), Some(v)) = (SortKey::from_id(id), v.as_f64()) {
                    data.column_sizes.insert(key, v);
                }
            }
        }
        if let Some(entry) = t
            .get("sortBy")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
        {
            if let (Some(id), Some(desc)) = (
                entry.get("id").and_then(Value::as_str),
                entry.get("desc").and_then(Value::as_bool),
            ) {
                if let Some(key) = SortKey::from_id(id) {
                    data.sort_by = SortBy {
                        column: key,
                        direction: if desc { SortDir::Desc } else { SortDir::Asc },
                    };
                }
            }
        }
    }
    if let Some(sections) = interface.get("filterSections").and_then(Value::as_array) {
        for item in sections {
            let Some(name) = item.get("section").and_then(Value::as_str) else {
                continue;
            };
            let Some(vis) = item.get("visible").and_then(Value::as_bool) else {
                continue;
            };
            match name {
                "Status" => data.filter_sections.status = vis,
                "Directories" => data.filter_sections.directories = vis,
                "Labels" => data.filter_sections.labels = vis,
                "Trackers" => data.filter_sections.trackers = vis,
                _ => {}
            }
        }
    }
    if let Some(sf) = interface.get("statusFiltersVisibility").and_then(Value::as_object) {
        for name in STATUS_FILTER_NAMES {
            if let Some(v) = sf.get(name).and_then(Value::as_bool) {
                data.status_filters_visibility.insert(name, v);
            }
        }
    }
    if let Some(v) = interface.get("compactDirectories").and_then(Value::as_bool) {
        data.compact_dirs = v;
    }
    if let Some(v) = interface.get("recursiveDirectories").and_then(Value::as_bool) {
        data.recursive_dirs = v;
    }
    if let Some(v) = interface.get("showSizesInFilters").and_then(Value::as_bool) {
        data.show_sizes_in_filters = v;
    }
    if let Some(v) = interface.get("showFiltersPanel").and_then(Value::as_bool) {
        data.show_filters_panel = v;
    }
    if let Some(v) = interface.get("showDetailsPanel").and_then(Value::as_bool) {
        data.show_details_panel = v;
    }
    if let Some(v) = interface.get("animatedProgressbars").and_then(Value::as_bool) {
        data.animated_progressbars = v;
    }
    if let Some(v) = interface.get("colorfulProgressbars").and_then(Value::as_bool) {
        data.colorful_progressbars = v;
    }
    // Legacy migration field: when present it wins, like config.ts.
    if let Some(style) = interface.get("progressbarStyle").and_then(Value::as_str) {
        data.animated_progressbars = style == "animated";
        data.colorful_progressbars = style == "colorful";
    }
}

/// Writes `app.window.size` back when it differs, for native shutdown.
pub fn update_window_size(text: &str, size: [u32; 2]) -> Option<String> {
    let original: Value = serde_json::from_str(text).unwrap_or(Value::Object(Map::new()));
    let mut root = original.clone();
    let root = root.as_object_mut()?;
    let app = object_entry(root, "app");
    let window = object_entry(app, "window");
    let want = serde_json::json!([size[0], size[1]]);
    if window.get("size") != Some(&want) {
        window.insert("size".to_string(), want);
    }
    let new = pretty(&Value::Object(root.clone()));
    if serde_json::from_str::<Value>(&new).ok().as_ref() == Some(&original) {
        None
    } else {
        Some(new)
    }
}

/// Write the port's state back into the config document. Only fields that
/// differ from what the document already holds are touched, so an untouched
/// document round-trips unchanged and returns `None`.
pub fn update_text(data: &AppData, text: &str) -> Option<String> {
    let original: Value = serde_json::from_str(text).unwrap_or(Value::Object(Map::new()));
    let mut root = original.clone();
    let root = root.as_object_mut()?;
    let interface = object_entry(root, "interface");
    let tables = object_entry(interface, "tables");
    let torrents = object_entry(tables, "torrents");

    // Column visibility: record only ids whose value differs from the
    // document (or from the port's default when absent).
    let vis = torrents
        .entry("columnVisibility")
        .or_insert_with(|| Value::Object(Map::new()));
    if let Some(vis) = vis.as_object_mut() {
        for key in SortKey::ALL {
            let want = data.column_visibility[&key];
            let have = vis
                .get(key.id())
                .and_then(Value::as_bool)
                .unwrap_or(key.default_visible());
            if have != want {
                vis.insert(key.id().to_string(), Value::Bool(want));
            }
        }
        if vis.is_empty() {
            let _ = torrents.remove("columnVisibility");
        }
    }

    // Column order.
    let order: Vec<Value> = data
        .column_order
        .iter()
        .map(|key| Value::String(key.id().to_string()))
        .collect();
    let order_changed = torrents
        .get("columnOrder")
        .and_then(Value::as_array)
        .map(|old| {
            old.iter()
                .map(Value::as_str)
                .ne(order.iter().map(Value::as_str))
        })
        .unwrap_or(true);
    if order_changed {
        torrents.insert("columnOrder".to_string(), Value::Array(order));
    }

    // Column widths: only record resized columns that differ from the
    // document; entries the port never touched are left alone.
    if !data.column_sizes.is_empty() {
        let sizes = torrents
            .entry("columnSizes")
            .or_insert_with(|| Value::Object(Map::new()));
        if let Some(sizes) = sizes.as_object_mut() {
            for key in SortKey::ALL {
                if let Some(want) = data.column_sizes.get(&key) {
                    match sizes.get(key.id()).and_then(Value::as_f64) {
                        Some(have) if have == *want => {}
                        _ => {
                            sizes.insert(key.id().to_string(), serde_json::json!(*want));
                        }
                    }
                }
            }
        }
    }

    // Sort state.
    let sort_by = Value::Array(vec![serde_json::json!({
        "id": data.sort_by.column.id(),
        "desc": data.sort_by.direction == SortDir::Desc,
    })]);
    if torrents.get("sortBy") != Some(&sort_by) {
        torrents.insert("sortBy".to_string(), sort_by);
    }

    for (key, want, default) in [
        ("compactDirectories", data.compact_dirs, false),
        ("recursiveDirectories", data.recursive_dirs, true),
        ("showSizesInFilters", data.show_sizes_in_filters, true),
        ("showFiltersPanel", data.show_filters_panel, true),
        ("showDetailsPanel", data.show_details_panel, true),
    ] {
        set_bool(interface, key, want, default);
    }

    // Filter section visibility, in StatusFilters order. Only rewritten when
    // some entry differs from the document (or from all-visible when absent).
    let sections = [
        ("Status", data.filter_sections.status),
        ("Directories", data.filter_sections.directories),
        ("Labels", data.filter_sections.labels),
        ("Trackers", data.filter_sections.trackers),
    ];
    let old_sections = interface.get("filterSections").and_then(Value::as_array);
    let sections_changed = sections.iter().enumerate().any(|(i, (name, vis))| {
        match old_sections.and_then(|old| old.get(i)) {
            Some(item) => {
                item.get("section").and_then(Value::as_str) != Some(name)
                    || item.get("visible").and_then(Value::as_bool).unwrap_or(*vis) != *vis
            }
            None => *vis != true,
        }
    });
    if sections_changed {
        interface.insert(
            "filterSections".to_string(),
            Value::Array(
                sections
                    .iter()
                    .map(|(name, vis)| serde_json::json!({ "section": name, "visible": vis }))
                    .collect::<Vec<_>>(),
            ),
        );
    }

    // Status filter visibility.
    let sf = interface
        .entry("statusFiltersVisibility")
        .or_insert_with(|| Value::Object(Map::new()));
    if let Some(sf) = sf.as_object_mut() {
        for name in STATUS_FILTER_NAMES {
            let want = data.status_filters_visibility[name];
            let have = sf
                .get(name)
                .and_then(Value::as_bool)
                .unwrap_or(!matches!(name, "Running" | "Magnetizing"));
            if have != want {
                sf.insert(name.to_string(), Value::Bool(want));
            }
        }
        if sf.is_empty() {
            let _ = interface.remove("statusFiltersVisibility");
        }
    }

    let new = pretty(&Value::Object(root.clone()));
    if serde_json::from_str::<Value>(&new).ok().as_ref() == Some(&original) {
        None
    } else {
        Some(new)
    }
}

pub(crate) fn object_entry<'a>(parent: &'a mut Map<String, Value>, key: &str) -> &'a mut Map<String, Value> {
    let entry = parent
        .entry(key.to_string())
        .or_insert_with(|| Value::Object(Map::new()));
    if !entry.is_object() {
        *entry = Value::Object(Map::new());
    }
    entry.as_object_mut().expect("object entry")
}

fn set_bool(obj: &mut Map<String, Value>, key: &str, want: bool, default: bool) {
    match obj.get(key).and_then(Value::as_bool) {
        Some(have) if have == want => {}
        _ if want == default && obj.get(key).is_none() => {}
        _ => {
            obj.insert(key.to_string(), Value::Bool(want));
        }
    }
}

/// Serialize like `JSON.stringify(values, null, "    ")` in config.ts.
pub(crate) fn pretty(value: &Value) -> String {
    let mut out = String::new();
    write_value(value, &mut out, 0);
    out
}

fn write_value(value: &Value, out: &mut String, indent: usize) {
    match value {
        Value::Object(map) if map.is_empty() => out.push_str("{}"),
        Value::Array(items) if items.is_empty() => out.push_str("[]"),
        Value::Object(map) => {
            out.push_str("{\n");
            for (i, (key, item)) in map.iter().enumerate() {
                pad(out, indent + 1);
                out.push_str(&Value::String(key.clone()).to_string());
                out.push_str(": ");
                write_value(item, out, indent + 1);
                if i + 1 < map.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            pad(out, indent);
            out.push('}');
        }
        Value::Array(items) => {
            out.push_str("[\n");
            for (i, item) in items.iter().enumerate() {
                pad(out, indent + 1);
                write_value(item, out, indent + 1);
                if i + 1 < items.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            pad(out, indent);
            out.push(']');
        }
        other => out.push_str(&other.to_string()),
    }
}

fn pad(out: &mut String, indent: usize) {
    for _ in 0..indent {
        out.push_str("    ");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::SortKey;

    /// A document shaped like what the React app writes: partial visibility,
    /// full column order, single sort entry.
    fn fixture() -> String {
        let order = std::iter::once(SortKey::TotalSize)
            .chain(std::iter::once(SortKey::Name))
            .chain(
                SortKey::ALL
                    .iter()
                    .copied()
                    .filter(|key| *key != SortKey::TotalSize && *key != SortKey::Name),
            )
            .map(|key| format!("                    \"{}\"", key.id()))
            .collect::<Vec<_>>()
            .join(",\n");
        format!(
            r#"{{
    "servers": [
        {{
            "name": "x",
            "connection": {{
                "url": "http://host:9091/transmission/rpc",
                "username": "n",
                "password": "$"
            }}
        }}
    ],
    "app": {{
        "window": {{
            "size": [123, 456]
        }}
    }},
    "interface": {{
        "tables": {{
            "torrents": {{
                "columnVisibility": {{
                    "totalSize": false,
                    "group": true
                }},
                "columnOrder": [
{order}
                ],
                "columnSizes": {{
                    "totalSize": 150.5
                }},
                "sortBy": [
                    {{
                        "id": "totalSize",
                        "desc": true
                    }}
                ]
            }}
        }},
        "showDetailsPanel": false,
        "compactDirectories": true
    }},
    "configVersion": 1
}}"#
        )
    }

    #[test]
    fn load_applies_port_fields() {
        let text = fixture();
        let mut data = AppData::default();
        load(&mut data, &text);
        assert!(!data.column_visibility[&SortKey::TotalSize]);
        assert!(data.column_visibility[&SortKey::Group]);
        assert!(data.column_visibility[&SortKey::Name]);
        assert_eq!(data.column_order[0], SortKey::TotalSize);
        assert_eq!(data.column_order[1], SortKey::Name);
        assert_eq!(data.column_order.len(), SortKey::ALL.len());
        assert_eq!(data.sort_by.column, SortKey::TotalSize);
        assert_eq!(data.sort_by.direction, SortDir::Desc);
        assert!(!data.show_details_panel);
        assert!(data.compact_dirs);
        assert_eq!(data.column_sizes[&SortKey::TotalSize], 150.5);
        assert_eq!(window_size(&text), Some([123, 456]));
        let (url, user, pass) = server_fallback(&text).unwrap();
        assert_eq!(url, "http://host:9091/transmission/rpc");
        assert_eq!(user, "n");
        assert_eq!(pass, "$");
    }

    #[test]
    fn load_progressbar_style() {
        let mut data = AppData::default();
        load(
            &mut data,
            r#"{"interface": {"progressbarStyle": "colorful", "animatedProgressbars": true}}"#,
        );
        assert!(!data.animated_progressbars);
        assert!(data.colorful_progressbars);
        load(
            &mut data,
            r#"{"interface": {"colorfulProgressbars": true, "animatedProgressbars": false}}"#,
        );
        assert!(!data.animated_progressbars);
        assert!(data.colorful_progressbars);
        load(&mut data, r#"{"interface": {"progressbarStyle": "default"}}"#);
        assert!(!data.animated_progressbars);
        assert!(!data.colorful_progressbars);
    }

    #[test]
    fn untouched_document_round_trips() {
        let text = fixture();
        let mut data = AppData::default();
        load(&mut data, &text);
        assert!(update_text(&data, &text).is_none());
    }

    #[test]
    fn update_writes_changes_and_keeps_foreign_sections() {
        let text = fixture();
        let mut data = AppData::default();
        load(&mut data, &text);
        data.compact_dirs = false;
        let updated = update_text(&data, &text).expect("changed");
        let parsed: Value = serde_json::from_str(&updated).unwrap();
        assert_eq!(parsed["interface"]["compactDirectories"], false);
        assert_eq!(parsed["interface"]["showDetailsPanel"], false);
        assert_eq!(
            parsed["servers"][0]["connection"]["url"],
            "http://host:9091/transmission/rpc"
        );
        assert_eq!(parsed["configVersion"], 1);
        assert_eq!(
            parsed["app"]["window"]["size"],
            serde_json::json!([123, 456])
        );
        // 4-space indentation, like the React app.
        assert!(updated.contains("\n    \"interface\": {"));
    }

    #[test]
    fn update_writes_resized_columns() {
        let text = fixture();
        let mut data = AppData::default();
        load(&mut data, &text);
        data.column_sizes.insert(SortKey::Name, 200.0);
        let updated = update_text(&data, &text).expect("changed");
        let parsed: Value = serde_json::from_str(&updated).unwrap();
        let sizes = parsed["interface"]["tables"]["torrents"]["columnSizes"]
            .as_object()
            .expect("sizes");
        assert_eq!(sizes["name"], serde_json::json!(200.0));
        assert_eq!(sizes["totalSize"], serde_json::json!(150.5));
        // Unchanged state produces no diff.
        assert!(update_text(&data, &updated).is_none());
    }

    #[test]
    fn window_size_write_keeps_rest() {
        let text = fixture();
        assert!(update_window_size(&text, [123, 456]).is_none());
        let updated = update_window_size(&text, [800, 600]).expect("changed");
        let parsed: Value = serde_json::from_str(&updated).unwrap();
        assert_eq!(parsed["app"]["window"]["size"], serde_json::json!([800, 600]));
        assert_eq!(parsed["configVersion"], 1);
        assert_eq!(parsed["interface"]["showDetailsPanel"], false);
    }
}