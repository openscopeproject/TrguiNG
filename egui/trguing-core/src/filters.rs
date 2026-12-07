//! Filter panel state and matching, mirroring `src/components/filters.tsx`.

use std::collections::{BTreeMap, HashSet};

use crate::torrent::Torrent;

#[derive(Clone, Debug, PartialEq)]
pub enum Filter {
    All,
    Downloading,
    Completed,
    Active,
    Inactive,
    Running,
    Stopped,
    Error,
    Waiting,
    Magnetizing,
    NoLabels,
    Label(String),
    Tracker(String),
    Dir { path: String },
}

impl Filter {
    /// Row label, as shown in the filter panel.
    pub fn label(&self) -> String {
        match self {
            Filter::All => "All Torrents".to_string(),
            Filter::Downloading => "Downloading".to_string(),
            Filter::Completed => "Completed".to_string(),
            Filter::Active => "Active".to_string(),
            Filter::Inactive => "Inactive".to_string(),
            Filter::Running => "Running".to_string(),
            Filter::Stopped => "Stopped".to_string(),
            Filter::Error => "Error".to_string(),
            Filter::Waiting => "Waiting".to_string(),
            Filter::Magnetizing => "Magnetizing".to_string(),
            Filter::NoLabels => "<No labels>".to_string(),
            Filter::Label(l) => l.clone(),
            Filter::Tracker(t) => t.clone(),
            Filter::Dir { path } => {
                let name = path.trim_end_matches('/').rsplit('/').next().unwrap_or("");
                if name.is_empty() {
                    path.clone()
                } else {
                    name.to_string()
                }
            }
        }
    }

    /// Filter list identity, as in `currentFilters` ids in filters.tsx.
    pub fn id(&self) -> String {
        match self {
            Filter::NoLabels => "nolabels".to_string(),
            Filter::Label(l) => format!("label-{l}"),
            Filter::Tracker(t) => format!("tracker-{t}"),
            Filter::Dir { path } => format!("dir-{path}"),
            f => format!("status-{}", f.label()),
        }
    }

    /// Mirrors `filterMatches` in filters.tsx. `recursive_dirs` is the
    /// Recursive Directories interface option, read at match time.
    pub fn matches(&self, t: &Torrent, recursive_dirs: bool) -> bool {
        match self {
            Filter::All => true,
            Filter::Downloading => t.status == 4,
            Filter::Completed => {
                t.status == 6
                    || (t.size_when_done > 0 && t.have_valid >= t.size_when_done)
            }
            Filter::Active => t.rate_download > 0 || t.rate_upload > 0,
            Filter::Inactive => t.rate_download == 0 && t.rate_upload == 0 && t.status != 0,
            Filter::Running => t.status != 0,
            Filter::Stopped => t.status == 0,
            Filter::Error => t.error != 0 || !t.cached_error.is_empty(),
            Filter::Waiting => t.status == 1 || t.status == 2 || t.status == 3,
            Filter::Magnetizing => t.status == 4 && t.piece_count == 0,
            Filter::NoLabels => t.labels.is_empty(),
            Filter::Label(l) => t.labels.iter().any(|x| x == l),
            Filter::Tracker(tr) => t.cached_main_tracker == *tr,
            Filter::Dir { path } => {
                let mut p = t.download_dir.replace('\\', "/");
                if !p.ends_with('/') {
                    p.push('/');
                }
                if recursive_dirs {
                    p.starts_with(path)
                } else {
                    p == *path
                }
            }
        }
    }
}

pub const STATUS_FILTERS: [Filter; 10] = [
    Filter::All,
    Filter::Downloading,
    Filter::Completed,
    Filter::Active,
    Filter::Inactive,
    Filter::Running,
    Filter::Stopped,
    Filter::Error,
    Filter::Waiting,
    Filter::Magnetizing,
];

/// Directory tree node, mirroring `Directory` / `buildDirTree` in filters.tsx.
#[derive(Clone)]
pub struct DirNode {
    pub name: String,
    pub path: String,
    pub children: BTreeMap<String, DirNode>,
    pub expanded: bool,
    pub count: usize,
    pub recursive_count: usize,
    pub size: u64,
    pub level: i32, // root is -1, direct children are 0
}

const ROOT_LEVEL: i32 = -1;

/// Build the directory tree for all torrents. `entries` are (downloadDir,
/// sizeWhenDone) pairs, sorted like `pathsAndSizes` in filters.tsx.
pub fn build_dir_tree(
    entries: &[(String, u64)],
    expanded: &HashSet<String>,
    compact: bool,
) -> DirNode {
    let mut root = DirNode {
        name: String::new(),
        path: String::new(),
        children: BTreeMap::new(),
        expanded: true,
        count: 0,
        recursive_count: 0,
        size: 0,
        level: ROOT_LEVEL,
    };

    for (full_path, size) in entries {
        let mut dir: &mut DirNode = &mut root;
        let mut current_path = String::new();
        for part in full_path.split('/') {
            current_path.push_str(part);
            current_path.push('/');
            if part.is_empty() {
                continue;
            }
            let level = dir.level + 1;
            let child = dir
                .children
                .entry(part.to_string())
                .or_insert_with(|| DirNode {
                    name: part.to_string(),
                    path: current_path.clone(),
                    children: BTreeMap::new(),
                    expanded: expanded.contains(&current_path),
                    count: 0,
                    recursive_count: 0,
                    size: 0,
                    level,
                });
            child.recursive_count += 1;
            child.size += *size;
            dir = child;
        }
        dir.count += 1;
    }

    if compact {
        compact_tree(&mut root);
    }
    root
}

/// Squash single-child chains with equal recursive counts, then fix child
/// levels top-down, mirroring `compactDirectoriesTree` /
/// `squashSingleChildDirectory`.
fn compact_tree(node: &mut DirNode) {
    loop {
        if node.children.len() != 1 {
            break;
        }
        let key = match node.children.keys().next() {
            Some(k) => k.clone(),
            None => break,
        };
        if node.children[&key].recursive_count != node.recursive_count {
            break;
        }
        let mut child = node.children.remove(&key).unwrap();
        node.name = format!("{}/{}", node.name, child.name);
        node.children = std::mem::take(&mut child.children);
        node.recursive_count = child.recursive_count;
        node.size = child.size;
    }
    let level = node.level;
    for child in node.children.values_mut() {
        child.level = level + 1;
        compact_tree(child);
    }
}

/// Flatten the tree into display order, mirroring `flattenTree`: the root
/// itself is not rendered, only its children (and expanded descendants).
pub fn flatten_tree(root: &DirNode) -> Vec<DirNode> {
    let mut result = Vec::new();
    fn push(node: &DirNode, result: &mut Vec<DirNode>) {
        for child in node.children.values() {
            result.push(child.clone());
            if child.expanded {
                push(child, result);
            }
        }
    }
    push(root, &mut result);
    result
}