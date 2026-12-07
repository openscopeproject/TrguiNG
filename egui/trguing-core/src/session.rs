//! Session info: a raw JSON map that is merged across polls, with typed
//! accessors for the fields the UI uses.

#[derive(Clone, Debug, Default)]
pub struct SessionRaw(pub serde_json::Map<String, serde_json::Value>);

impl SessionRaw {
    /// Merge a newer poll result over the accumulated session info.
    pub fn merge(&mut self, other: serde_json::Map<String, serde_json::Value>) {
        self.0.extend(other);
    }

    fn f64(&self, key: &str) -> Option<f64> {
        self.0.get(key).and_then(|v| v.as_f64())
    }

    /// `seedRatioLimit` with the React app's fallback: unset or <= 0 means 2.
    pub fn ratio_limit(&self) -> f64 {
        match self.f64("seedRatioLimit") {
            Some(v) if v > 0.0 => v,
            _ => 2.0,
        }
    }

    fn boolean(&self, key: &str) -> bool {
        self.0.get(key).and_then(|v| v.as_bool()).unwrap_or(false)
    }

    pub fn rpc_version(&self) -> Option<u32> {
        self.f64("rpc-version").map(|v| v as u32)
    }

    pub fn version(&self) -> Option<&str> {
        self.0.get("version").and_then(|v| v.as_str())
    }

    pub fn free_space(&self) -> f64 {
        self.f64("download-dir-free-space").unwrap_or(0.0)
    }

    fn alt_speed_enabled(&self) -> bool {
        self.boolean("alt-speed-enabled")
    }

    /// Current download limit in KBps, or -1 when unlimited.
    pub fn down_limit_kbps(&self) -> i64 {
        if self.alt_speed_enabled() {
            self.f64("alt-speed-down").unwrap_or(0.0) as i64
        } else if self.boolean("speed-limit-down-enabled") {
            self.f64("speed-limit-down").unwrap_or(0.0) as i64
        } else {
            -1
        }
    }

    /// Current upload limit in KBps, or -1 when unlimited.
    pub fn up_limit_kbps(&self) -> i64 {
        if self.alt_speed_enabled() {
            self.f64("alt-speed-up").unwrap_or(0.0) as i64
        } else if self.boolean("speed-limit-up-enabled") {
            self.f64("speed-limit-up").unwrap_or(0.0) as i64
        } else {
            -1
        }
    }
}