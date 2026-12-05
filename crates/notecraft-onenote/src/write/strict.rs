//! Strict checking of written files: read them back with the reader and demand that it has
//! nothing to say (docs/onenote-write.md section 6.2).

use super::crc::{crc32, mso_crc32};
use crate::error::ReadOptions;
use crate::header::{sniff, FileKind};
use crate::model::NoFiles;

fn u32at(b: &[u8], o: usize) -> Option<u32> {
    let x: [u8; 4] = b.get(o..o.checked_add(4)?)?.try_into().ok()?;
    Some(u32::from_le_bytes(x))
}

fn u64at(b: &[u8], o: usize) -> Option<u64> {
    let x: [u8; 8] = b.get(o..o.checked_add(8)?)?.try_into().ok()?;
    Some(u64::from_le_bytes(x))
}

/// Read `bytes` as a section or table of contents and list every problem: a read error, any
/// reader warning, a wrong length, or a wrong transaction log checksum.
pub fn check(bytes: &[u8]) -> Vec<String> {
    let mut problems = Vec::new();
    let opts = ReadOptions::default();
    let kind = sniff(bytes);
    match kind {
        FileKind::Section => match crate::read_section(bytes, &NoFiles, &opts) {
            Ok(r) => {
                for w in &r.warnings {
                    problems.push(format!("{:?}: {}", w.kind, w.detail));
                }
                for p in &r.value.pages {
                    for w in &p.warnings {
                        problems.push(format!("page {:?}: {:?}: {}", p.title, w.kind, w.detail));
                    }
                }
                for w in &r.value.warnings {
                    problems.push(format!("section {:?}: {}", w.kind, w.detail));
                }
            }
            Err(e) => problems.push(format!("read error: {e}")),
        },
        FileKind::TableOfContents => match crate::read_toc(bytes, &opts) {
            Ok(r) => {
                for w in &r.warnings {
                    // The reader always notes that the TOC property ids come from structure.
                    if !w.detail.contains("NotebookColor") {
                        problems.push(format!("{:?}: {}", w.kind, w.detail));
                    }
                }
            }
            Err(e) => problems.push(format!("read error: {e}")),
        },
        _ => problems.push("not a revision store file".into()),
    }
    problems.extend(crate::observed::structure::rule_problems(bytes));
    if let Some(p) = log_check(bytes, kind == FileKind::TableOfContents) {
        problems.push(p);
    }
    problems
}

/// The sentinel checksum of the one transaction, and the expected file length.
fn log_check(b: &[u8], toc: bool) -> Option<String> {
    let stp = u64at(b, 160)? as usize;
    let cb = u32at(b, 168)? as usize;
    if u64at(b, 196)? != b.len() as u64 {
        return Some("cbExpectedFileLength differs from the file length".into());
    }
    let log = b.get(stp..stp.checked_add(cb)?)?;
    let table = log.get(..cb.checked_sub(12)?)?;
    let mut off = 0usize;
    while off + 8 <= table.len() {
        if u32at(table, off)? == 1 {
            let want = u32at(table, off + 4)?;
            let head = table.get(..off)?;
            let have = if toc { mso_crc32(head) } else { crc32(head) };
            return (want != have).then(|| "transaction log checksum is wrong".to_owned());
        }
        off += 8;
    }
    Some("transaction log has no sentinel".into())
}
