//! Application state: connection, polling, filters, selection, details.

use std::collections::{HashMap, HashSet};

use crate::filters::{Filter, STATUS_FILTERS};
use crate::rpc::Connection;
use crate::torrent::{process_torrent, status_string, Torrent};

/// Column ids, in `AllFields` order from torrenttable.tsx.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SortKey {
    Name,
    TotalSize,
    SizeWhenDone,
    LeftUntilDone,
    HaveValid,
    DownloadedEver,
    UploadedEver,
    SimpleRatio,
    PercentDone,
    RateDownload,
    RateUpload,
    Status,
    AddedDate,
    PeersSendingToUs,
    PeersGettingFromUs,
    Eta,
    UploadRatio,
    UploadRatioProgress,
    Tracker,
    TrackerStatus,
    TrackerDownloads,
    Error,
    DoneDate,
    ActivityDate,
    DownloadDir,
    BandwidthPriority,
    Id,
    QueuePosition,
    SecondsSeeding,
    IsPrivate,
    Labels,
    Group,
    FileCount,
    PieceCount,
    MetadataPercentComplete,
}

impl SortKey {
    /// All column ids in AllFields order.
    pub const ALL: [SortKey; 35] = [
        SortKey::Name,
        SortKey::TotalSize,
        SortKey::SizeWhenDone,
        SortKey::LeftUntilDone,
        SortKey::HaveValid,
        SortKey::DownloadedEver,
        SortKey::UploadedEver,
        SortKey::SimpleRatio,
        SortKey::PercentDone,
        SortKey::RateDownload,
        SortKey::RateUpload,
        SortKey::Status,
        SortKey::AddedDate,
        SortKey::PeersSendingToUs,
        SortKey::PeersGettingFromUs,
        SortKey::Eta,
        SortKey::UploadRatio,
        SortKey::UploadRatioProgress,
        SortKey::Tracker,
        SortKey::TrackerStatus,
        SortKey::TrackerDownloads,
        SortKey::Error,
        SortKey::DoneDate,
        SortKey::ActivityDate,
        SortKey::DownloadDir,
        SortKey::BandwidthPriority,
        SortKey::Id,
        SortKey::QueuePosition,
        SortKey::SecondsSeeding,
        SortKey::IsPrivate,
        SortKey::Labels,
        SortKey::Group,
        SortKey::FileCount,
        SortKey::PieceCount,
        SortKey::MetadataPercentComplete,
    ];

    /// Header label, from `torrents.columns.*`.
    pub fn label(self) -> &'static str {
        match self {
            SortKey::Name => "Name",
            SortKey::TotalSize => "Size",
            SortKey::SizeWhenDone => "Size to download",
            SortKey::LeftUntilDone => "Size left",
            SortKey::HaveValid => "Have",
            SortKey::DownloadedEver => "Downloaded",
            SortKey::UploadedEver => "Uploaded",
            SortKey::SimpleRatio => "U/D",
            SortKey::PercentDone => "Done",
            SortKey::RateDownload => "Down speed",
            SortKey::RateUpload => "Up speed",
            SortKey::Status => "Status",
            SortKey::AddedDate => "Added on",
            SortKey::PeersSendingToUs => "Seeds",
            SortKey::PeersGettingFromUs => "Peers",
            SortKey::Eta => "ETA",
            SortKey::UploadRatio => "Ratio",
            SortKey::UploadRatioProgress => "Ratio progress",
            SortKey::Tracker => "Tracker",
            SortKey::TrackerStatus => "Tracker status",
            SortKey::TrackerDownloads => "Tracker downloads",
            SortKey::Error => "Error",
            SortKey::DoneDate => "Completed on",
            SortKey::ActivityDate => "Last active",
            SortKey::DownloadDir => "Path",
            SortKey::BandwidthPriority => "Priority",
            SortKey::Id => "ID",
            SortKey::QueuePosition => "Queue position",
            SortKey::SecondsSeeding => "Seeding time",
            SortKey::IsPrivate => "Private",
            SortKey::Labels => "Labels",
            SortKey::Group => "Bandwidth group",
            SortKey::FileCount => "File count",
            SortKey::PieceCount => "Piece count",
            SortKey::MetadataPercentComplete => "Metadata",
        }
    }

    /// Config column id: `columnId ?? name` from torrenttable.tsx `AllFields`.
    pub fn id(self) -> &'static str {
        match self {
            SortKey::Name => "name",
            SortKey::TotalSize => "totalSize",
            SortKey::SizeWhenDone => "sizeWhenDone",
            SortKey::LeftUntilDone => "leftUntilDone",
            SortKey::HaveValid => "haveValid",
            SortKey::DownloadedEver => "downloadedEver",
            SortKey::UploadedEver => "uploadedEver",
            SortKey::SimpleRatio => "simpleRatio",
            SortKey::PercentDone => "percentDone",
            SortKey::RateDownload => "rateDownload",
            SortKey::RateUpload => "rateUpload",
            SortKey::Status => "status",
            SortKey::AddedDate => "addedDate",
            SortKey::PeersSendingToUs => "peersSendingToUs",
            SortKey::PeersGettingFromUs => "peersGettingFromUs",
            SortKey::Eta => "eta",
            SortKey::UploadRatio => "uploadRatio",
            SortKey::UploadRatioProgress => "uploadRatioProgress",
            SortKey::Tracker => "tracker",
            SortKey::TrackerStatus => "trackerStatus",
            SortKey::TrackerDownloads => "trackerDownloads",
            SortKey::Error => "error",
            SortKey::DoneDate => "doneDate",
            SortKey::ActivityDate => "activityDate",
            SortKey::DownloadDir => "downloadDir",
            SortKey::BandwidthPriority => "bandwidthPriority",
            SortKey::Id => "id",
            SortKey::QueuePosition => "queuePosition",
            SortKey::SecondsSeeding => "secondsSeeding",
            SortKey::IsPrivate => "isPrivate",
            SortKey::Labels => "labels",
            SortKey::Group => "group",
            SortKey::FileCount => "file-count",
            SortKey::PieceCount => "pieceCount",
            SortKey::MetadataPercentComplete => "metadataPercentComplete",
        }
    }

    pub fn from_id(id: &str) -> Option<SortKey> {
        SortKey::ALL.into_iter().find(|key| key.id() == id)
    }

    /// Whether the column is visible by default
    /// (DefaultColumnVisibility.torrents in config.ts).
    pub fn default_visible(self) -> bool {
        !matches!(
            self,
            SortKey::SizeWhenDone
                | SortKey::LeftUntilDone
                | SortKey::DownloadedEver
                | SortKey::UploadedEver
                | SortKey::SimpleRatio
                | SortKey::UploadRatioProgress
                | SortKey::Eta
                | SortKey::Tracker
                | SortKey::TrackerStatus
                | SortKey::DoneDate
                | SortKey::ActivityDate
                | SortKey::DownloadDir
                | SortKey::Id
                | SortKey::QueuePosition
                | SortKey::IsPrivate
                | SortKey::Group
                | SortKey::FileCount
                | SortKey::PieceCount
                | SortKey::MetadataPercentComplete
                | SortKey::Error
        )
    }

    /// Extra RPC fields this column needs beyond TORRENT_MINIMUM_FIELDS.
    pub fn extra_fields(self) -> &'static [&'static str] {
        match self {
            SortKey::TotalSize => &["totalSize"],
            SortKey::SizeWhenDone => &["sizeWhenDone"],
            SortKey::LeftUntilDone => &["leftUntilDone"],
            SortKey::DownloadedEver => &["downloadedEver"],
            SortKey::UploadedEver => &["uploadedEver"],
            SortKey::Status => &["sequential_download"],
            SortKey::AddedDate => &["addedDate"],
            SortKey::Eta => &["eta"],
            SortKey::UploadRatio | SortKey::UploadRatioProgress => &["uploadRatio"],
            SortKey::DoneDate => &["doneDate"],
            SortKey::ActivityDate => &["activityDate"],
            SortKey::BandwidthPriority => &["bandwidthPriority"],
            SortKey::QueuePosition => &["queuePosition"],
            SortKey::SecondsSeeding => &["secondsSeeding"],
            SortKey::IsPrivate => &["isPrivate"],
            SortKey::Group => &["group"],
            SortKey::FileCount => &["file-count"],
            SortKey::MetadataPercentComplete => &["metadataPercentComplete"],
            _ => &[],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortDir {
    Asc,
    Desc,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SortBy {
    pub column: SortKey,
    pub direction: SortDir,
}

impl Default for SortBy {
    fn default() -> Self {
        SortBy {
            column: SortKey::Name,
            direction: SortDir::Asc,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DetailsTab {
    General,
    Files,
    Pieces,
    Peers,
    Trackers,
    ServerStats,
}

#[derive(Clone, Debug, Default)]
pub struct FilterSections {
    pub status: bool,
    pub directories: bool,
    pub labels: bool,
    pub trackers: bool,
}

/// State shared with the polling driver thread/task.
#[derive(Clone, Debug)]
pub struct PollShare {
    pub details_target: Option<u32>,
    pub stats_needed: bool,
    pub poll_fields: Vec<String>,
}

impl Default for PollShare {
    fn default() -> Self {
        PollShare {
            details_target: None,
            stats_needed: false,
            poll_fields: Vec::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct AppData {
    pub connection: Connection,
    pub hostname: String,
    pub session: Option<crate::session::SessionRaw>,
    pub session_stats: Option<crate::rpc::SessionStatistics>,
    pub torrents: HashMap<u32, Torrent>,
    pub selected: HashSet<u32>,
    /// Active filter list; empty means "show everything".
    pub filters: Vec<Filter>,
    pub expanded_dirs: HashSet<String>,
    pub search: String,
    pub sort_by: SortBy,
    pub details: Option<Torrent>,
    pub details_tab: DetailsTab,
    pub details_busy: bool,
    pub error: Option<String>,
    pub filter_sections: FilterSections,
    /// Per-status-filter visibility ("Status filters" submenu), default
    /// hides Running and Magnetizing.
    pub status_filters_visibility: HashMap<&'static str, bool>,
    pub compact_dirs: bool,
    pub recursive_dirs: bool,
    pub show_sizes_in_filters: bool,
    pub show_filters_panel: bool,
    pub show_details_panel: bool,
    pub show_statusbar: bool,
    pub column_visibility: HashMap<SortKey, bool>,
    pub column_order: Vec<SortKey>,
    /// Column widths in points; only resized columns have an entry, the
    /// table's default width applies otherwise.
    pub column_sizes: HashMap<SortKey, f64>,
    pub animated_progressbars: bool,
    pub colorful_progressbars: bool,
    /// Open context menu, if any: kind and pointer position.
    pub menu: Option<(crate::ui::MenuKind, egui::Pos2)>,
    /// Popup rect from the previous frame, for outside-click closing.
    pub menu_rect: Option<egui::Rect>,
    /// Column currently being drag-reordered from the columns menu.
    pub column_drag: Option<SortKey>,
}

impl Default for AppData {
    fn default() -> Self {
        let mut column_visibility = HashMap::new();
        for key in SortKey::ALL {
            column_visibility.insert(key, key.default_visible());
        }
        let mut status_filters_visibility = HashMap::new();
        for name in [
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
        ] {
            status_filters_visibility.insert(name, !matches!(name, "Running" | "Magnetizing"));
        }
        AppData {
            connection: Connection {
                url: "http://localhost:9091/transmission/rpc".to_string(),
                username: String::new(),
                password: String::new(),
            },
            hostname: String::new(),
            session: None,
            session_stats: None,
            torrents: HashMap::new(),
            selected: HashSet::new(),
            filters: Vec::new(),
            expanded_dirs: HashSet::new(),
            search: String::new(),
            sort_by: SortBy::default(),
            details: None,
            details_tab: DetailsTab::General,
            details_busy: false,
            error: None,
            filter_sections: FilterSections {
                status: true,
                directories: true,
                labels: true,
                trackers: true,
            },
            status_filters_visibility,
            compact_dirs: false,
            recursive_dirs: true,
            show_sizes_in_filters: true,
            show_filters_panel: true,
            show_details_panel: true,
            show_statusbar: true,
            column_visibility,
            column_order: SortKey::ALL.to_vec(),
            column_sizes: HashMap::new(),
            animated_progressbars: true,
            colorful_progressbars: false,
            menu: None,
            menu_rect: None,
            column_drag: None,
        }
    }
}

impl AppData {
    pub fn set_hostname(&mut self) {
        let url = &self.connection.url;
        let after_scheme = url.find("://").map(|i| &url[i + 3..]).unwrap_or(url);
        let host = after_scheme.split(['/', ':']).next().unwrap_or(after_scheme);
        self.hostname = if host.is_empty() { "unknown".to_string() } else { host.to_string() };
    }

    /// Set or toggle a filter, mirroring `currentFiltersReducer`.
    pub fn set_filter(&mut self, filter: Filter, toggle: bool) {
        if toggle {
            match self.filters.iter().position(|f| f.id() == filter.id()) {
                Some(idx) => {
                    self.filters.remove(idx);
                }
                None => self.filters.push(filter),
            }
        } else {
            self.filters = vec![filter];
        }
    }

    /// Torrents passing all filters and the search box, in sort order.
    pub fn filtered_torrents(&self) -> Vec<&Torrent> {
        let search = self.search.to_lowercase();
        let mut v: Vec<&Torrent> = self
            .torrents
            .values()
            .filter(|t| {
                self.filters
                    .iter()
                    .all(|f| f.matches(t, self.recursive_dirs))
                    && (search.is_empty() || t.name.to_lowercase().contains(&search))
            })
            .collect();
        v.sort_by(|a, b| sort_torrents(a, b, self.sort_by.column));
        if self.sort_by.direction == SortDir::Desc {
            v.reverse();
        }
        v
    }

    pub fn visible_columns(&self) -> Vec<SortKey> {
        self.column_order
            .iter()
            .copied()
            .filter(|k| *self.column_visibility.get(k).unwrap_or(&true))
            .collect()
    }

    /// RPC fields to request for the torrent list, given visible columns.
    pub fn poll_fields(&self) -> Vec<String> {
        let mut fields: Vec<String> = crate::fields::TORRENT_MINIMUM_FIELDS
            .iter()
            .map(|s| s.to_string())
            .collect();
        for key in self.visible_columns() {
            for f in key.extra_fields() {
                if !fields.contains(&f.to_string()) {
                    fields.push(f.to_string());
                }
            }
        }
        fields
    }

    /// First selected torrent in display order, for the details panel.
    pub fn current_details_id(&self) -> Option<u32> {
        self.filtered_torrents()
            .iter()
            .find(|t| self.selected.contains(&t.id))
            .map(|t| t.id)
    }

    pub fn handle_event(&mut self, event: crate::rpc::PollEvent) {
        use crate::rpc::PollEvent;
        match event {
            PollEvent::Session(Ok(map)) => {
                let mut session = self.session.take().unwrap_or_default();
                session.merge(map);
                self.session = Some(session);
                self.error = None;
            }
            PollEvent::Session(Err(e)) => {
                self.error = Some(e);
            }
            PollEvent::Torrents(Ok(list)) => {
                let ids: HashSet<u32> = list.iter().map(|t| t.id).collect();
                self.torrents.retain(|id, _| ids.contains(id));
                for t in list {
                    self.torrents.insert(t.id, process_torrent(t));
                }
                self.selected.retain(|id| self.torrents.contains_key(id));
                // Keep the rich details payload across list updates: it is
                // refreshed by the details poll and only dropped once the
                // torrent itself disappears.
                if let Some(details) = self.details.as_ref() {
                    if !self.torrents.contains_key(&details.id) {
                        self.details = None;
                    }
                }
                self.error = None;
            }
            PollEvent::Torrents(Err(e)) => {
                self.error = Some(e);
            }
            PollEvent::Details(Ok(t)) => {
                // A response whose target moved on in the meantime is stale.
                if self.current_details_id() == Some(t.id) {
                    self.details = Some(process_torrent(t));
                }
                self.details_busy = false;
                self.error = None;
            }
            PollEvent::Details(Err(e)) => {
                self.details_busy = false;
                self.error = Some(e);
            }
            PollEvent::Stats(Ok(stats)) => {
                self.session_stats = Some(stats);
            }
            PollEvent::Stats(Err(e)) => {
                self.error = Some(e);
            }
        }
    }
}

fn sort_torrents(a: &Torrent, b: &Torrent, key: SortKey) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    match key {
        SortKey::Name => a.name.cmp(&b.name),
        SortKey::TotalSize => a.total_size.cmp(&b.total_size),
        SortKey::SizeWhenDone => a.size_when_done.cmp(&b.size_when_done),
        SortKey::LeftUntilDone => a.left_until_done.cmp(&b.left_until_done),
        SortKey::HaveValid => a.have_valid.cmp(&b.have_valid),
        SortKey::DownloadedEver => a.downloaded_ever.cmp(&b.downloaded_ever),
        SortKey::UploadedEver => a.uploaded_ever.cmp(&b.uploaded_ever),
        SortKey::SimpleRatio => {
            let ratio = |t: &Torrent| {
                if t.uploaded_ever == 0 {
                    f64::NEG_INFINITY
                } else if t.downloaded_ever == 0 {
                    f64::INFINITY
                } else {
                    t.uploaded_ever as f64 / t.downloaded_ever as f64
                }
            };
            ratio(a).partial_cmp(&ratio(b)).unwrap_or(Ordering::Equal)
        }
        SortKey::PercentDone => a
            .percent_done
            .partial_cmp(&b.percent_done)
            .unwrap_or(Ordering::Equal),
        SortKey::RateDownload => a.rate_download.cmp(&b.rate_download),
        SortKey::RateUpload => a.rate_upload.cmp(&b.rate_upload),
        SortKey::Status => status_string(a).cmp(&status_string(b)),
        SortKey::AddedDate => a.added_date.cmp(&b.added_date),
        SortKey::PeersSendingToUs => a.peers_sending_to_us.cmp(&b.peers_sending_to_us),
        SortKey::PeersGettingFromUs => a.peers_getting_from_us.cmp(&b.peers_getting_from_us),
        SortKey::Eta => a.eta.cmp(&b.eta),
        SortKey::UploadRatio | SortKey::UploadRatioProgress => a
            .upload_ratio
            .partial_cmp(&b.upload_ratio)
            .unwrap_or(Ordering::Equal),
        SortKey::Tracker => a.cached_main_tracker.cmp(&b.cached_main_tracker),
        SortKey::TrackerStatus => a.cached_tracker_status.cmp(&b.cached_tracker_status),
        SortKey::TrackerDownloads => a.cached_tracker_dl_count.cmp(&b.cached_tracker_dl_count),
        SortKey::Error => a.cached_error.cmp(&b.cached_error),
        SortKey::DoneDate => a.done_date.cmp(&b.done_date),
        SortKey::ActivityDate => a.activity_date.cmp(&b.activity_date),
        SortKey::DownloadDir => a.download_dir.cmp(&b.download_dir),
        SortKey::BandwidthPriority => a.bandwidth_priority.cmp(&b.bandwidth_priority),
        SortKey::Id => a.id.cmp(&b.id),
        SortKey::QueuePosition => a.queue_position.cmp(&b.queue_position),
        SortKey::SecondsSeeding => a.seconds_seeding.cmp(&b.seconds_seeding),
        SortKey::IsPrivate => a.is_private.cmp(&b.is_private),
        SortKey::Labels => a.labels.join(",").cmp(&b.labels.join(",")),
        SortKey::Group => a.group.cmp(&b.group),
        SortKey::FileCount => a.file_count.cmp(&b.file_count),
        SortKey::PieceCount => a.piece_count.cmp(&b.piece_count),
        SortKey::MetadataPercentComplete => a
            .metadata_percent_complete
            .partial_cmp(&b.metadata_percent_complete)
            .unwrap_or(Ordering::Equal),
    }
}

/// Status filter rows with per-filter counts and sizes.
pub fn status_filter_rows(data: &AppData) -> Vec<(Filter, usize, u64)> {
    let torrents: Vec<&Torrent> = data.torrents.values().collect();
    STATUS_FILTERS
        .iter()
        .map(|f| {
            let matching: Vec<&&Torrent> = torrents
                .iter()
                .filter(|t| f.matches(t, data.recursive_dirs))
                .collect();
            let size = matching.iter().map(|t| t.size_when_done).sum();
            (f.clone(), matching.len(), size)
        })
        .collect()
}