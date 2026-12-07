//! Where NoteCraft keeps its own data for a notebook (docs/onenote-write.md section 21).
//!
//! A notebook stored in Markdown format keeps `.notecraft/` inside the notebook folder
//! (docs/markdown.md section 2). A notebook stored in OneNote format must not: OneNote shows
//! every subfolder of the notebook folder as a section group, so a `.notecraft` folder there
//! appears as a group, and OneNote writes its own `Open Notebook.onetoc2` files into it. Such a
//! notebook keeps NoteCraft's data (the index, the version history, the Recycle Bin, the media
//! cache, the convert journal) in the per-user data folder instead, in
//! `<data>/onenote-notebooks/<uuid>/`, and only one small loose file stays in the notebook
//! folder: the marker [`MARKER_FILE_NAME`]. OneNote ignores loose files that are not `.one`.
//!
//! [`meta_dir`] is the one resolver: every path that used to be `<root>/.notecraft/...` goes
//! through it. A folder without a valid marker resolves to `<root>/.notecraft`, which is also
//! how a notebook of the older layout (OneNote storage, `.notecraft` inside) keeps working until
//! [`crate::sidecar::prepare`] moves it.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use toml::Value;

use crate::notebook_dir::NOTEBOOK_DIR_NAME;
use crate::structure::{write_text, StructureError};

/// The marker file at the root of a notebook stored in OneNote format. It is a plain file, not
/// a folder and not a `.one` file, so OneNote does not show it.
pub const MARKER_FILE_NAME: &str = "notecraft.toml";
/// The folder of the per-user data folder that holds one subfolder per notebook.
pub const SIDECAR_PARENT: &str = "onenote-notebooks";
/// The file in a sidecar folder that records the notebook folder it belongs to.
pub const LOCATION_FILE_NAME: &str = "location.toml";
/// The environment variable that overrides the per-user data folder.
pub const DATA_DIR_ENV: &str = "NOTECRAFT_DATA_DIR";
/// The application id craft-settings uses for the folder name.
const APP_ID: &str = "notecraft";

/// What the marker file says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Marker {
    /// The notebook's stable id, which names its sidecar folder.
    pub uuid: String,
}

/// True when `text` is a lowercase hyphenated UUID, which is the only shape accepted as a
/// folder name (a damaged or hostile marker cannot point outside the sidecar parent).
pub fn valid_uuid(text: &str) -> bool {
    text.len() == 36
        && text.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_digit() || (b'a'..=b'f').contains(&b)
            }
        })
}

/// A new random version-4 UUID in text form.
pub fn new_uuid() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let mut bytes: Vec<u8> = Vec::with_capacity(16);
    for _ in 0..2 {
        // RandomState is seeded from the operating system, so two processes differ even in
        // the same nanosecond.
        let mut hasher = RandomState::new().build_hasher();
        hasher.write_u64(COUNTER.fetch_add(1, Ordering::Relaxed));
        hasher.write_u128(nanos);
        hasher.write_u32(std::process::id());
        bytes.extend_from_slice(&hasher.finish().to_le_bytes());
    }
    if let Some(b) = bytes.get_mut(6) {
        *b = (*b & 0x0f) | 0x40;
    }
    if let Some(b) = bytes.get_mut(8) {
        *b = (*b & 0x3f) | 0x80;
    }
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    let part = |range: std::ops::Range<usize>| hex.get(range).unwrap_or_default().to_owned();
    format!(
        "{}-{}-{}-{}-{}",
        part(0..8),
        part(8..12),
        part(12..16),
        part(16..20),
        part(20..32)
    )
}

/// The marker file of the notebook folder `root`.
pub fn marker_path(root: &Path) -> PathBuf {
    root.join(MARKER_FILE_NAME)
}

/// Read the marker of `root`. `None` when there is none, when it is not a OneNote-format marker,
/// or when its uuid is not valid. The read is lenient and bounded.
pub fn read_marker(root: &Path) -> Option<Marker> {
    use std::io::Read;
    let mut text = String::new();
    std::fs::File::open(marker_path(root))
        .ok()?
        .take(16 * 1024)
        .read_to_string(&mut text)
        .ok()?;
    let table: toml::Table = text.parse().ok()?;
    if table.get("storage").and_then(Value::as_str) != Some("onenote") {
        return None;
    }
    let uuid = table.get("uuid").and_then(Value::as_str)?;
    valid_uuid(uuid).then(|| Marker {
        uuid: uuid.to_owned(),
    })
}

/// Write the marker of `root` atomically (craft-atomic).
pub fn write_marker(root: &Path, uuid: &str) -> Result<(), StructureError> {
    let text = format!(
        "# NoteCraft marker for a notebook stored in OneNote format. Keep this file with the\n\
         # notebook folder; NoteCraft's index and history for it live in the NoteCraft data folder.\n\
         storage = \"onenote\"\n\
         format = 2\n\
         uuid = \"{uuid}\"\n"
    );
    write_text(&marker_path(root), Some(&text))
}

/// Remove the marker of `root` (a missing marker is fine).
pub fn remove_marker(root: &Path) -> Result<(), StructureError> {
    write_text(&marker_path(root), None)
}

static DATA_OVERRIDE: Mutex<Option<PathBuf>> = Mutex::new(None);
static OVERRIDE_LOCK: Mutex<()> = Mutex::new(());

/// Keeps the injected data folder in place; dropping it puts the default back.
#[must_use]
pub struct DataDirGuard {
    _lock: std::sync::MutexGuard<'static, ()>,
}

impl Drop for DataDirGuard {
    fn drop(&mut self) {
        if let Ok(mut slot) = DATA_OVERRIDE.lock() {
            *slot = None;
        }
    }
}

/// Use `dir` as the per-user data folder until the guard is dropped (tests; the real user
/// folder is never touched). Only one injected folder is active at a time: a second call waits
/// for the first guard.
pub fn override_data_dir(dir: &Path) -> DataDirGuard {
    let lock = OVERRIDE_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Ok(mut slot) = DATA_OVERRIDE.lock() {
        *slot = Some(dir.to_path_buf());
    }
    DataDirGuard { _lock: lock }
}

/// The per-user data folder: an injected one (tests), else `NOTECRAFT_DATA_DIR`, else the
/// platform data folder from craft-settings (`~/.local/share/notecraft`,
/// `~/Library/Application Support/notecraft`, `%LOCALAPPDATA%\notecraft`).
pub fn data_dir() -> Option<PathBuf> {
    if let Ok(slot) = DATA_OVERRIDE.lock() {
        if let Some(dir) = slot.as_ref() {
            return Some(dir.clone());
        }
    }
    if let Some(dir) = std::env::var_os(DATA_DIR_ENV).filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    platform_data_dir()
}

#[cfg(not(target_arch = "wasm32"))]
fn platform_data_dir() -> Option<PathBuf> {
    craft_settings::paths::data_dir(APP_ID)
}

#[cfg(target_arch = "wasm32")]
fn platform_data_dir() -> Option<PathBuf> {
    let _ = APP_ID;
    None
}

/// The folder that holds every sidecar folder. With no data folder at all (no home folder) it
/// is a folder in the system temp folder, so NoteCraft's data still stays out of the notebook.
pub fn sidecar_parent() -> PathBuf {
    data_dir()
        .unwrap_or_else(|| std::env::temp_dir().join("notecraft-data"))
        .join(SIDECAR_PARENT)
}

/// The sidecar folder of the notebook with `uuid`.
pub fn sidecar_dir(uuid: &str) -> PathBuf {
    sidecar_parent().join(uuid)
}

/// The `.notecraft` folder inside the notebook folder `root`: where a Markdown notebook keeps
/// its data, and where a notebook of the older OneNote layout still has it.
pub fn legacy_dir(root: &Path) -> PathBuf {
    root.join(NOTEBOOK_DIR_NAME)
}

/// The folder that holds NoteCraft's data for the notebook at `root`: the sidecar folder when
/// the notebook has a OneNote-format marker, else `<root>/.notecraft`. Nothing is created.
pub fn meta_dir(root: &Path) -> PathBuf {
    match read_marker(root) {
        Some(marker) => sidecar_dir(&marker.uuid),
        None => legacy_dir(root),
    }
}

/// `meta_dir(root)/<name>`.
pub fn meta_path(root: &Path, name: &str) -> PathBuf {
    meta_dir(root).join(name)
}

/// The notebook settings file of the notebook at `root`.
pub fn notebook_toml_path(root: &Path) -> PathBuf {
    meta_dir(root).join(crate::notebook_dir::NOTEBOOK_FILE_NAME)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uuids_are_valid_and_distinct() {
        let a = new_uuid();
        let b = new_uuid();
        assert!(valid_uuid(&a), "{a}");
        assert_ne!(a, b);
        assert_eq!(a.as_bytes().get(14), Some(&b'4'));
        assert!(!valid_uuid("../x"));
        assert!(!valid_uuid(""));
        assert!(!valid_uuid("ABCDEF01-2345-4678-9abc-def012345678"));
    }

    #[test]
    fn the_marker_round_trips_and_bad_ones_are_ignored() {
        let dir = tempfile::TempDir::new().expect("dir");
        assert_eq!(read_marker(dir.path()), None);
        let uuid = new_uuid();
        write_marker(dir.path(), &uuid).expect("write");
        assert_eq!(read_marker(dir.path()), Some(Marker { uuid: uuid.clone() }));
        let text = std::fs::read_to_string(marker_path(dir.path())).expect("read");
        assert!(text.contains("storage = \"onenote\""));
        assert!(text.contains("format = 2"));
        assert!(text.is_ascii());
        std::fs::write(
            marker_path(dir.path()),
            "storage = \"onenote\"\nuuid = \"../x\"\n",
        )
        .expect("bad");
        assert_eq!(read_marker(dir.path()), None);
        std::fs::write(marker_path(dir.path()), "= = broken").expect("bad");
        assert_eq!(read_marker(dir.path()), None);
        remove_marker(dir.path()).expect("remove");
        remove_marker(dir.path()).expect("again");
    }

    #[test]
    fn meta_dir_follows_the_marker() {
        let data = tempfile::TempDir::new().expect("data");
        let root = tempfile::TempDir::new().expect("root");
        let _guard = override_data_dir(data.path());
        assert_eq!(meta_dir(root.path()), root.path().join(".notecraft"));
        let uuid = new_uuid();
        write_marker(root.path(), &uuid).expect("write");
        assert_eq!(
            meta_dir(root.path()),
            data.path().join("onenote-notebooks").join(&uuid)
        );
        assert_eq!(
            notebook_toml_path(root.path()),
            data.path()
                .join("onenote-notebooks")
                .join(&uuid)
                .join("notebook.toml")
        );
    }
}
