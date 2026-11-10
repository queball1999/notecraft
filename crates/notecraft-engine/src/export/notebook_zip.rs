//! Notebook zip (build_plan/05 PR 3.8, parity row EX-04): the notebook folder as it is, in one
//! zip file, minus the rebuildable search index.
//!
//! [`zip_notebook`] walks the folder, lists what goes in, checks the bounds, and then writes
//! the archive with `craft-atomic`, so a failed export never leaves half a zip at the target.
//! Every file is stored as it is on disk, under one top-level folder named after the notebook
//! folder, so unzipping gives back a folder that opens as a notebook. Left out:
//! `.notecraft/index.sqlite` with its `-wal`, `-shm`, and `-journal` files (the index is
//! rebuilt when the notebook is opened), symbolic links (never followed), and files that
//! cannot be read (listed in [`ZipReport::skipped`]).
//!
//! Text that has not been saved yet is not in the zip: the app saves the open pages first
//! (`file.export_zip` is run after a flush in the shell).
//!
//! The zip writer is the `zip` crate (MIT, pure Rust) with only deflate on; pictures and other
//! already-compressed files are stored without recompressing.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

/// Most entries (files and folders) one zip takes.
pub const MAX_ZIP_ENTRIES: usize = 200_000;
/// Most bytes of file content one zip takes (before compression).
pub const MAX_ZIP_BYTES: u64 = 8 * 1024 * 1024 * 1024;
/// Deepest folder nesting walked.
const MAX_DEPTH: usize = 64;

/// The index files that are not exported, as paths from the notebook folder.
const EXCLUDED: [&str; 4] = [
    ".notecraft/index.sqlite",
    ".notecraft/index.sqlite-wal",
    ".notecraft/index.sqlite-shm",
    ".notecraft/index.sqlite-journal",
];

/// Extensions of files that are already compressed: stored as they are.
const STORED: [&str; 16] = [
    "png", "jpg", "jpeg", "webp", "gif", "zip", "gz", "7z", "xz", "mp3", "mp4", "m4a", "pdf",
    "docx", "xlsx", "pptx",
];

/// What a zip export did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ZipReport {
    /// Files written.
    pub files: usize,
    /// Folders written (empty folders are kept).
    pub folders: usize,
    /// Bytes of file content, before compression.
    pub bytes: u64,
    /// Paths (from the notebook folder) that were not written: unreadable files, links, and
    /// names that are not valid text.
    pub skipped: Vec<String>,
    /// Size of the zip file.
    pub zip_bytes: u64,
}

/// Why a zip export did not produce a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ZipError {
    /// The notebook folder is missing or not a folder.
    NotAFolder,
    /// The notebook passes a bound; the text says which.
    TooLarge(String),
    /// A read or write failed; the text is a short reason.
    Io(String),
}

impl std::fmt::Display for ZipError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotAFolder => f.write_str("the notebook folder was not found"),
            Self::TooLarge(why) => write!(f, "the notebook is too large to zip: {why}"),
            Self::Io(why) => write!(f, "the zip could not be written: {why}"),
        }
    }
}

impl std::error::Error for ZipError {}

impl From<io::Error> for ZipError {
    fn from(err: io::Error) -> Self {
        Self::Io(err.to_string())
    }
}

/// One thing to write.
#[derive(Debug)]
struct Entry {
    /// The name in the zip, with `/` separators, without the top folder.
    name: String,
    path: PathBuf,
    folder: bool,
    size: u64,
    modified: Option<SystemTime>,
}

/// Whether `rel` (with `/` separators) is one of the index files.
pub fn is_excluded(rel: &str) -> bool {
    EXCLUDED.iter().any(|e| rel.eq_ignore_ascii_case(e))
}

/// List what goes into the zip, in name order. `skip` is a file that must not be listed (the
/// zip being replaced).
fn list(root: &Path, skip: Option<&Path>) -> Result<(Vec<Entry>, Vec<String>), ZipError> {
    if !root.is_dir() {
        return Err(ZipError::NotAFolder);
    }
    let mut entries = Vec::new();
    let mut skipped = Vec::new();
    let mut total = 0u64;
    // (folder, name of the folder from the root, depth)
    let mut stack: Vec<(PathBuf, String, usize)> = vec![(root.to_path_buf(), String::new(), 0)];
    while let Some((dir, rel, depth)) = stack.pop() {
        let Ok(read) = fs::read_dir(&dir) else {
            skipped.push(if rel.is_empty() { ".".to_owned() } else { rel });
            continue;
        };
        let mut children: Vec<(String, PathBuf)> = Vec::new();
        for child in read.flatten() {
            let path = child.path();
            match child.file_name().into_string() {
                Ok(name) => children.push((name, path)),
                Err(name) => skipped.push(join(&rel, &name.to_string_lossy())),
            }
        }
        children.sort();
        for (name, path) in children {
            let child_rel = join(&rel, &name);
            if is_excluded(&child_rel) || skip.is_some_and(|s| s == path) {
                continue;
            }
            let Ok(meta) = fs::symlink_metadata(&path) else {
                skipped.push(child_rel);
                continue;
            };
            if meta.file_type().is_symlink() {
                skipped.push(child_rel);
                continue;
            }
            if entries.len() >= MAX_ZIP_ENTRIES {
                return Err(ZipError::TooLarge(format!(
                    "more than {MAX_ZIP_ENTRIES} files and folders"
                )));
            }
            if meta.is_dir() {
                if depth < MAX_DEPTH {
                    entries.push(Entry {
                        name: format!("{child_rel}/"),
                        path: path.clone(),
                        folder: true,
                        size: 0,
                        modified: meta.modified().ok(),
                    });
                    stack.push((path, child_rel, depth + 1));
                } else {
                    skipped.push(child_rel);
                }
            } else if meta.is_file() {
                total = total.saturating_add(meta.len());
                if total > MAX_ZIP_BYTES {
                    return Err(ZipError::TooLarge(format!(
                        "more than {} GB of files",
                        MAX_ZIP_BYTES / (1024 * 1024 * 1024)
                    )));
                }
                entries.push(Entry {
                    name: child_rel,
                    path,
                    folder: false,
                    size: meta.len(),
                    modified: meta.modified().ok(),
                });
            } else {
                skipped.push(child_rel);
            }
        }
    }
    // Sorted by name, so the order is the same everywhere (a folder precedes its contents).
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    Ok((entries, skipped))
}

fn join(rel: &str, name: &str) -> String {
    if rel.is_empty() {
        name.to_owned()
    } else {
        format!("{rel}/{name}")
    }
}

/// The zip time of a file time (UTC), or `None` before 1980 or past 2107.
fn zip_time(time: Option<SystemTime>) -> Option<DateTime> {
    let secs = time?.duration_since(UNIX_EPOCH).ok()?.as_secs();
    let days = i64::try_from(secs / 86_400).ok()?;
    let rest = secs % 86_400;
    // Civil date from days since 1970-01-01.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = year + i64::from(month <= 2);
    DateTime::from_date_and_time(
        u16::try_from(year).ok()?,
        u8::try_from(month).ok()?,
        u8::try_from(day).ok()?,
        u8::try_from(rest / 3_600).ok()?,
        u8::try_from(rest % 3_600 / 60).ok()?,
        u8::try_from(rest % 60).ok()?,
    )
    .ok()
}

fn options_for(entry: &Entry) -> SimpleFileOptions {
    let ext = entry
        .name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    let method = if STORED.contains(&ext.as_str()) {
        CompressionMethod::Stored
    } else {
        CompressionMethod::Deflated
    };
    let mut options = SimpleFileOptions::default()
        .compression_method(method)
        .large_file(entry.size >= u64::from(u32::MAX));
    if let Some(time) = zip_time(entry.modified) {
        options = options.last_modified_time(time);
    }
    options
}

/// Zip the notebook folder `root` to the file `dest`, replacing it atomically.
///
/// The archive holds one top-level folder (the name of `root`, or `Notebook`), with the files
/// and folders of the notebook as they are on disk, except the search index. Returns what was
/// written. Nothing is written, and an existing `dest` is left alone, on failure.
pub fn zip_notebook(root: &Path, dest: &Path) -> Result<ZipReport, ZipError> {
    let root = fs::canonicalize(root).map_err(|_| ZipError::NotAFolder)?;
    let root = root.as_path();
    let canonical_dest = fs::canonicalize(dest).ok();
    let (entries, skipped) = list(root, canonical_dest.as_deref().or(Some(dest)))?;
    let top = root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| "Notebook".to_owned());
    let mut report = ZipReport {
        skipped,
        ..ZipReport::default()
    };
    let mut skipped_late: Vec<String> = Vec::new();
    craft_atomic::atomic_write_with(dest, |file: &mut File| {
        let mut writer = ZipWriter::new(io::BufWriter::new(file));
        let top_options = SimpleFileOptions::default();
        writer
            .add_directory(format!("{top}/"), top_options)
            .map_err(io::Error::other)?;
        report.folders += 1;
        let mut buffer = vec![0u8; 64 * 1024];
        for entry in &entries {
            let name = format!("{top}/{}", entry.name);
            if entry.folder {
                writer
                    .add_directory(name, options_for(entry))
                    .map_err(io::Error::other)?;
                report.folders += 1;
                continue;
            }
            // A file that cannot be opened now is skipped; one that fails while it is read
            // stops the export (the archive would be damaged).
            let Ok(mut source) = File::open(&entry.path) else {
                skipped_late.push(entry.name.clone());
                continue;
            };
            writer
                .start_file(name, options_for(entry))
                .map_err(io::Error::other)?;
            let mut copied = 0u64;
            loop {
                let n = source.read(&mut buffer)?;
                if n == 0 {
                    break;
                }
                // The file may have grown since it was listed; keep to the bound.
                copied = copied.saturating_add(n as u64);
                if copied > entry.size.saturating_add(MAX_ZIP_BYTES / 64) {
                    return Err(io::Error::other("a file grew while it was being zipped"));
                }
                writer.write_all(buffer.get(..n).unwrap_or_default())?;
            }
            report.files += 1;
            report.bytes = report.bytes.saturating_add(copied);
        }
        let mut inner = writer.finish().map_err(io::Error::other)?;
        inner.flush()?;
        Ok(())
    })?;
    report.skipped.extend(skipped_late);
    report.zip_bytes = fs::metadata(dest).map(|m| m.len()).unwrap_or(0);
    Ok(report)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    fn write(root: &Path, rel: &str, bytes: &[u8]) {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        fs::write(path, bytes).expect("write");
    }

    fn read_zip(path: &Path) -> BTreeMap<String, Vec<u8>> {
        let file = File::open(path).expect("zip file");
        let mut archive = zip::ZipArchive::new(file).expect("a valid zip");
        let mut out = BTreeMap::new();
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i).expect("entry");
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).expect("read");
            out.insert(
                entry
                    .name_raw()
                    .iter()
                    .map(|b| char::from(*b))
                    .collect::<String>(),
                bytes,
            );
        }
        out
    }

    #[test]
    fn the_folder_is_zipped_as_it_is_without_the_index() {
        let dir = tempfile::TempDir::new().expect("temp dir");
        let root = dir.path().join("My Notebook");
        write(&root, "notebook.toml", b"name = \"My Notebook\"\n");
        write(&root, "Sec/One.md", b"# One\n\nHello.\n");
        write(&root, "Sec/Two.notecraft", b"# Two\n");
        write(
            &root,
            "Sec/attachments/ab-pic.png",
            &[0x89, b'P', b'N', b'G', 1, 2, 3],
        );
        write(&root, ".notecraft/index.sqlite", b"SQLite format 3");
        write(&root, ".notecraft/index.sqlite-wal", b"wal");
        write(&root, ".notecraft/index.sqlite-shm", b"shm");
        write(&root, ".notecraft/history/Sec_One-1.md", b"old");
        fs::create_dir_all(root.join("Empty")).expect("empty folder");
        let out = dir.path().join("out.zip");
        let report = zip_notebook(&root, &out).expect("zip");
        let zipped = read_zip(&out);
        let names: Vec<&str> = zipped.keys().map(String::as_str).collect();
        assert_eq!(
            names,
            vec![
                "My Notebook/",
                "My Notebook/.notecraft/",
                "My Notebook/.notecraft/history/",
                "My Notebook/.notecraft/history/Sec_One-1.md",
                "My Notebook/Empty/",
                "My Notebook/Sec/",
                "My Notebook/Sec/One.md",
                "My Notebook/Sec/Two.notecraft",
                "My Notebook/Sec/attachments/",
                "My Notebook/Sec/attachments/ab-pic.png",
                "My Notebook/notebook.toml",
            ]
        );
        assert_eq!(
            zipped.get("My Notebook/Sec/One.md").map(Vec::as_slice),
            Some(&b"# One\n\nHello.\n"[..])
        );
        assert!(zipped.keys().all(|n| !n.contains("index.sqlite")));
        assert_eq!(report.files, 5);
        assert_eq!(report.folders, 6);
        assert!(report.skipped.is_empty());
        assert!(report.zip_bytes > 0);
    }

    #[test]
    fn a_zip_inside_the_notebook_does_not_include_itself_and_replaces_the_old_one() {
        let dir = tempfile::TempDir::new().expect("temp dir");
        let root = dir.path().join("nb");
        write(&root, "A.md", b"a");
        let out = root.join("backup.zip");
        fs::write(&out, b"old zip").expect("old");
        zip_notebook(&root, &out).expect("zip");
        let zipped = read_zip(&out);
        assert!(zipped.contains_key("nb/A.md"));
        assert!(!zipped.keys().any(|n| n.ends_with("backup.zip")));
    }

    #[test]
    fn a_missing_folder_is_an_error_and_writes_nothing() {
        let dir = tempfile::TempDir::new().expect("temp dir");
        let out = dir.path().join("out.zip");
        assert_eq!(
            zip_notebook(&dir.path().join("missing"), &out),
            Err(ZipError::NotAFolder)
        );
        assert!(!out.exists());
    }

    #[cfg(unix)]
    #[test]
    fn links_are_not_followed() {
        let dir = tempfile::TempDir::new().expect("temp dir");
        let root = dir.path().join("nb");
        write(&root, "A.md", b"a");
        write(dir.path(), "secret.txt", b"outside");
        std::os::unix::fs::symlink(dir.path().join("secret.txt"), root.join("link.txt"))
            .expect("link");
        let out = dir.path().join("out.zip");
        let report = zip_notebook(&root, &out).expect("zip");
        assert_eq!(report.skipped, vec!["link.txt".to_owned()]);
        assert!(!read_zip(&out).keys().any(|n| n.contains("link.txt")));
    }

    #[test]
    fn file_times_become_zip_times() {
        let t = UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
        let z = zip_time(Some(t)).expect("a time");
        assert_eq!((z.year(), z.month(), z.day()), (2023, 11, 14));
        assert_eq!((z.hour(), z.minute(), z.second()), (22, 13, 20));
        assert!(zip_time(None).is_none());
        assert!(zip_time(Some(UNIX_EPOCH)).is_none());
    }
}
