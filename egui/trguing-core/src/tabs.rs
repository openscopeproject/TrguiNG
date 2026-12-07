//! Server tabs: the `app` section of the config document (`openTabs`,
//! `lastTab`, `showTabStrip`) and the tab state machine of the original's
//! `ServerTabs` component. Only the native build shows the tab strip; the
//! web build has a single session and ignores these fields.

use serde_json::{Map, Value};

use crate::rpc::Connection;

/// Open server tabs, mirroring the `ServerTabs` component state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabState {
    /// `app.showTabStrip`: whether the tab strip is visible.
    pub show_strip: bool,
    /// `app.openTabs`: server names in display order.
    pub open: Vec<String>,
    /// `app.lastTab`: index of the active tab into `open`.
    pub last: usize,
}

impl Default for TabState {
    fn default() -> Self {
        // `app.showTabStrip` defaults to true in config.ts.
        Self {
            show_strip: true,
            open: Vec::new(),
            last: 0,
        }
    }
}

impl TabState {
    /// The React app's sanitize step: drop open tabs whose server no longer
    /// exists and clamp the active index.
    pub fn sanitize(&mut self, servers: &[String]) {
        self.open.retain(|name| servers.iter().any(|server| server == name));
        if self.last >= self.open.len() {
            self.last = self.open.len().saturating_sub(1);
        }
    }

    /// `switchTab`: activate an open tab.
    pub fn switch(&mut self, index: usize) {
        if index < self.open.len() {
            self.last = index;
        }
    }

    /// `openTab`: add a server name if not already open, and focus it.
    pub fn open_tab(&mut self, name: &str) {
        if self.open.iter().any(|open| open == name) {
            return;
        }
        self.open.push(name.to_string());
        self.last = self.open.len() - 1;
    }

    /// `closeTab`: remove a tab; the index rules are the ones from
    /// `servertabs.tsx`.
    pub fn close_tab(&mut self, index: usize) {
        if index >= self.open.len() {
            return;
        }
        self.open.remove(index);
        if self.open.is_empty() {
            self.last = 0;
            return;
        }
        if self.last > index || (self.last == index && self.last == self.open.len()) {
            self.last -= 1;
        }
    }
}

/// Configured servers with credentials deobfuscated, in document order.
pub fn servers(text: &str) -> Vec<(String, Connection)> {
    let Ok(root) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    let Some(items) = root.get("servers").and_then(Value::as_array) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|server| {
            let name = server.get("name")?.as_str()?.to_string();
            let conn = server.get("connection")?;
            let url = conn.get("url")?.as_str()?.to_string();
            let username = conn
                .get("username")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let password =
                crate::config::deobfuscate(conn.get("password").and_then(Value::as_str).unwrap_or_default());
            Some((
                name,
                Connection {
                    url,
                    username,
                    password,
                },
            ))
        })
        .collect()
}

/// Load the tab state from the config document.
pub fn load_tabs(text: &str, servers: &[String]) -> TabState {
    let mut tabs = TabState::default();
    let Ok(root) = serde_json::from_str::<Value>(text) else {
        return tabs;
    };
    let Some(app) = root.get("app").and_then(Value::as_object) else {
        return tabs;
    };
    if let Some(show) = app.get("showTabStrip").and_then(Value::as_bool) {
        tabs.show_strip = show;
    }
    if let Some(open) = app.get("openTabs").and_then(Value::as_array) {
        tabs.open = open
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect();
    }
    if let Some(last) = app.get("lastTab").and_then(Value::as_u64) {
        tabs.last = last as usize;
    }
    tabs.sanitize(servers);
    tabs
}

/// Write the tab state back into the config document. Only fields that differ
/// from the document (or from their defaults when absent) are touched, so an
/// untouched document round-trips unchanged and returns `None`.
pub fn update_tabs(text: &str, tabs: &TabState) -> Option<String> {
    let original: Value = serde_json::from_str(text).unwrap_or(Value::Object(Map::new()));
    let mut root = original.clone();
    let root = root.as_object_mut()?;
    let app = crate::config::object_entry(root, "app");
    let mut changed = false;
    set_if_changed(
        app,
        "openTabs",
        &Value::Array(tabs.open.iter().map(|name| Value::String(name.clone())).collect()),
        &Value::Array(Vec::new()),
        &mut changed,
    );
    set_if_changed(
        app,
        "lastTab",
        &serde_json::json!(tabs.last),
        &serde_json::json!(0),
        &mut changed,
    );
    set_if_changed(app, "showTabStrip", &serde_json::json!(tabs.show_strip), &serde_json::json!(true), &mut changed);
    if !changed {
        return None;
    }
    let new = crate::config::pretty(&Value::Object(root.clone()));
    if serde_json::from_str::<Value>(&new).ok().as_ref() == Some(&original) {
        None
    } else {
        Some(new)
    }
}

fn set_if_changed(obj: &mut Map<String, Value>, key: &str, want: &Value, default: &Value, changed: &mut bool) {
    match obj.get(key) {
        Some(have) if have == want => {}
        None if want == default => {}
        _ => {
            obj.insert(key.to_string(), want.clone());
            *changed = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(tabs: &TabState) -> Vec<&str> {
        tabs.open.iter().map(String::as_str).collect()
    }

    #[test]
    fn sanitize_drops_unknown_and_clamps() {
        let mut tabs = TabState {
            show_strip: true,
            open: vec!["a".into(), "gone".into(), "b".into()],
            last: 5,
        };
        tabs.sanitize(&["a".to_string(), "b".to_string()]);
        assert_eq!(names(&tabs), ["a", "b"]);
        assert_eq!(tabs.last, 1);
    }

    #[test]
    fn open_and_switch() {
        let mut tabs = TabState::default();
        tabs.open_tab("a");
        tabs.open_tab("a");
        assert_eq!(names(&tabs), ["a"]);
        tabs.open_tab("b");
        assert_eq!(names(&tabs), ["a", "b"]);
        assert_eq!(tabs.last, 1);
        tabs.switch(0);
        assert_eq!(tabs.last, 0);
        tabs.switch(7);
        assert_eq!(tabs.last, 0);
    }

    #[test]
    fn close_rules_mirror_servertabs() {
        // Closing a tab before the active one keeps the active tab.
        let mut tabs = TabState {
            show_strip: true,
            open: vec!["a".into(), "b".into(), "c".into()],
            last: 2,
        };
        tabs.close_tab(0);
        assert_eq!(names(&tabs), ["b", "c"]);
        assert_eq!(tabs.last, 1);
        // Closing the active tab when it is the last one moves back.
        tabs.close_tab(1);
        assert_eq!(names(&tabs), ["b"]);
        assert_eq!(tabs.last, 0);
        // Closing the last remaining tab leaves an empty strip.
        tabs.close_tab(0);
        assert_eq!(names(&tabs), [] as [&str; 0]);
        assert_eq!(tabs.last, 0);
        // Closing a tab after the active one keeps the index.
        let mut tabs = TabState {
            show_strip: true,
            open: vec!["a".into(), "b".into(), "c".into()],
            last: 0,
        };
        tabs.close_tab(2);
        assert_eq!(tabs.last, 0);
    }

    #[test]
    fn load_and_update_round_trip() {
        let text = r#"{
    "servers": [
        {
            "name": "one",
            "connection": { "url": "u1", "username": "", "password": "" }
        }
    ],
    "app": {
        "openTabs": ["one"],
        "lastTab": 0
    },
    "configVersion": 1
}"#;
        let servers = servers(text);
        assert_eq!(servers.len(), 1);
        assert_eq!(servers[0].0, "one");
        let mut tabs = load_tabs(text, &["one".to_string()]);
        assert_eq!(tabs.show_strip, true);
        assert_eq!(names(&tabs), ["one"]);
        assert!(update_tabs(text, &tabs).is_none());

        tabs.open_tab("one");
        tabs.open.push("two".to_string());
        tabs.last = 1;
        let updated = update_tabs(text, &tabs).expect("changed");
        let parsed: Value = serde_json::from_str(&updated).unwrap();
        assert_eq!(parsed["app"]["openTabs"], serde_json::json!(["one", "two"]));
        assert_eq!(parsed["app"]["lastTab"], 1);
        assert_eq!(parsed["configVersion"], 1);
        assert_eq!(parsed["servers"][0]["name"], "one");
    }

    #[test]
    fn update_tabs_skips_defaults_when_absent() {
        let text = "{}";
        let tabs = TabState::default();
        assert!(update_tabs(text, &tabs).is_none());
        let mut tabs = TabState::default();
        tabs.open_tab("x");
        let updated = update_tabs(text, &tabs).expect("changed");
        let parsed: Value = serde_json::from_str(&updated).unwrap();
        assert_eq!(parsed["app"]["openTabs"], serde_json::json!(["x"]));
        assert!(parsed["app"].get("showTabStrip").is_none());
    }
}