//! The transaction log: committed node counts per file node list.
//!
//! [MS-ONESTORE] 2.3.3 Transaction Log, 2.3.3.1 TransactionLogFragment, 2.3.3.2
//! TransactionEntry; docs/onenote-import.md section 3.1 and 4.2 (layer 3);
//! docs/onenote-write.md section 27 (transactions the header does not count yet).

use crate::cursor::Cur;
use crate::error::{Limit, Limits, ReadError, ReadErrorKind, Result, WarnKind, Warnings};
use crate::header::{read_fcr64x32, Header};
use crate::write::crc::CrcKind;
use std::collections::{HashMap, HashSet};

/// The srcID value of the sentinel entry that ends a transaction ([MS-ONESTORE] 2.3.3.2).
pub const SENTINEL_SRC_ID: u32 = 0x0000_0001;

/// Per file node list: how many nodes are valid after the last committed transaction.
#[derive(Debug, Default, Clone)]
pub struct TxLog {
    counts: HashMap<u32, usize>,
    /// How many transactions were read (the committed ones).
    pub transactions: u32,
    /// How many of them come after the count in the header (read because their checksum
    /// matched).
    pub later: u32,
}

impl TxLog {
    pub fn empty() -> Self {
        Self::default()
    }

    /// Committed node count for `list_id`, or `None` when no committed transaction touches it
    /// (the reader then reads the list to its end).
    pub fn count_for(&self, list_id: u32) -> Option<usize> {
        self.counts.get(&list_id).copied()
    }

    pub fn set(&mut self, list_id: u32, count: usize) {
        self.counts.insert(list_id, count);
    }

    pub fn len(&self) -> usize {
        self.counts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.counts.is_empty()
    }
}

/// Read the log.
///
/// The first `Header.cTransactionsInLog` transactions are committed ([MS-ONESTORE] 2.3.1,
/// 2.3.3). OneNote also appends transactions to a file before the header it writes later
/// counts them: a section OneNote had open held more transactions than its header counted, and
/// its `cbExpectedFileLength` was short by the same appended bytes (observed, docs/onenote-write.md
/// section 27), while every file OneNote had closed has the two in step. So a transaction after
/// the counted ones is read as well, but only when its sentinel entry carries the right
/// checksum: the CRC of every log byte before the sentinel (observed in every OneNote file:
/// zlib CRC-32 for a `.one`, MsoCrc32Compute for a `.onetoc2`). Reading stops at the first
/// transaction whose checksum does not match, so a half written transaction, or bytes left
/// from an older log, are never used.
pub fn read_tx_log(
    file: &[u8],
    header: &Header,
    limits: &Limits,
    warnings: &mut Warnings,
) -> Result<TxLog> {
    let crc = if header.is_toc {
        CrcKind::Mso
    } else {
        CrcKind::Zlib
    };
    let mut log = TxLog::empty();
    let mut frag = header.fcr_transaction_log;
    let mut visited: HashSet<u64> = HashSet::new();
    let mut fragments = 0usize;
    // The tables of every fragment read so far, for the checksum of a later transaction.
    let mut whole: Vec<u8> = Vec::new();
    'outer: loop {
        // Past the counted transactions, a fragment that cannot be read just ends the log.
        let counted = log.transactions >= header.transactions_in_log;
        fragments += 1;
        if fragments > limits.max_fragments_per_list {
            if counted {
                break;
            }
            return Err(ReadError::new(
                ReadErrorKind::LimitExceeded(Limit::Fragments),
                frag.stp,
                "TransactionLogFragment",
            )
            .clamp_to(file.len()));
        }
        if !visited.insert(frag.stp) {
            if counted {
                break;
            }
            return Err(
                ReadError::new(ReadErrorKind::Cycle, frag.stp, "TransactionLogFragment")
                    .clamp_to(file.len()),
            );
        }
        let Some(bytes) = frag.slice(file) else {
            if counted {
                break;
            }
            return Err(frag.bad("TransactionLogFragment").clamp_to(file.len()));
        };
        if bytes.len() < 12 {
            if counted {
                break;
            }
            return Err(
                ReadError::new(ReadErrorKind::Eof, frag.stp, "TransactionLogFragment")
                    .clamp_to(file.len()),
            );
        }
        let table_len = bytes.len() - 12;
        let table = bytes.get(..table_len).unwrap_or(&[]);
        let frag_start = whole.len();
        whole.extend_from_slice(table);
        let mut c = Cur::new(table, frag.stp, "TransactionEntry");
        // Counts are applied when the transaction's sentinel is seen, so a transaction without
        // its sentinel (an interrupted write) is not committed.
        let mut pending: Vec<(u32, usize)> = Vec::new();
        while c.remaining() >= 8 {
            let at = c.position();
            let src = c.u32()?;
            let switch = c.u32()?;
            if src == SENTINEL_SRC_ID {
                if log.transactions >= header.transactions_in_log {
                    // Not counted by the header yet: only with a matching checksum. The
                    // checksum covers the whole log before the sentinel; for a later
                    // fragment, this fragment alone is accepted as well (no file has shown
                    // which one OneNote uses there).
                    let all = whole.get(..frag_start + at).unwrap_or(&[]);
                    let here = table.get(..at).unwrap_or(&[]);
                    if crc.compute(all) != switch && crc.compute(here) != switch {
                        break 'outer;
                    }
                    log.later += 1;
                }
                for (id, n) in pending.drain(..) {
                    log.set(id, n);
                }
                log.transactions += 1;
            } else if src == 0 {
                // Unused space at the end of the table.
                break;
            } else {
                pending.push((src, switch as usize));
            }
        }
        let mut nc = Cur::new(
            bytes.get(table_len..).unwrap_or(&[]),
            frag.stp + table_len as u64,
            "TransactionLogFragment.nextFragment",
        );
        let Ok(next) = read_fcr64x32(&mut nc) else {
            break;
        };
        if next.is_nil() || next.is_zero() {
            break;
        }
        frag = next;
    }
    if log.transactions < header.transactions_in_log {
        warnings.push(
            WarnKind::TruncatedFile,
            header.fcr_transaction_log.stp,
            format!(
                "transaction log has {} of {} committed transactions",
                log.transactions, header.transactions_in_log
            ),
        );
    }
    if log.later > 0 {
        warnings.push(
            WarnKind::Other,
            header.fcr_transaction_log.stp,
            format!(
                "the transaction log holds {} more transactions than the header counts; their checksums match, so they are read (OneNote may still have had the file open)",
                log.later
            ),
        );
    }
    Ok(log)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guid::Guid;
    use crate::header::Fcr;
    use crate::write::crc::crc32;

    #[test]
    fn later_entries_win_and_uncommitted_are_ignored() {
        let mut log = TxLog::empty();
        log.set(0x10, 3);
        log.set(0x10, 5);
        assert_eq!(log.count_for(0x10), Some(5));
        assert_eq!(log.count_for(0x11), None);
    }

    fn header(count: u32, log_at: u64, log_len: u64) -> Header {
        Header {
            file_type: Guid::default(),
            is_toc: false,
            guid_file: Guid::default(),
            guid_ancestor: Guid::default(),
            crc_name: 0,
            ffv_last: 0,
            ffv_may_read: 0,
            transactions_in_log: count,
            fcr_hashed_chunk_list: Fcr::default(),
            fcr_transaction_log: Fcr {
                stp: log_at,
                cb: log_len,
            },
            fcr_file_node_list_root: Fcr::default(),
            fcr_free_chunk_list: Fcr::default(),
            expected_file_length: 0,
        }
    }

    /// A one fragment log of `txns` transactions; `bad` gets a wrong checksum.
    fn log_bytes(txns: &[&[(u32, u32)]], bad: Option<usize>) -> Vec<u8> {
        let mut table: Vec<u8> = Vec::new();
        for (i, t) in txns.iter().enumerate() {
            for (id, n) in *t {
                table.extend_from_slice(&id.to_le_bytes());
                table.extend_from_slice(&n.to_le_bytes());
            }
            let mut sum = crc32(&table);
            if bad == Some(i) {
                sum ^= 1;
            }
            table.extend_from_slice(&1u32.to_le_bytes());
            table.extend_from_slice(&sum.to_le_bytes());
        }
        table.resize(table.len() + 64, 0);
        table.extend_from_slice(&u64::MAX.to_le_bytes());
        table.extend_from_slice(&0u32.to_le_bytes());
        table
    }

    #[test]
    fn transactions_after_the_count_are_read_when_their_checksum_matches() {
        let bytes = log_bytes(&[&[(0x10, 2)], &[(0x10, 3), (0x11, 4)], &[(0x12, 1)]], None);
        let h = header(1, 0, bytes.len() as u64);
        let mut w = Warnings::new(10);
        let log = read_tx_log(&bytes, &h, &Limits::default(), &mut w).unwrap();
        assert_eq!(log.transactions, 3);
        assert_eq!(log.later, 2);
        assert_eq!(log.count_for(0x10), Some(3));
        assert_eq!(log.count_for(0x11), Some(4));
        assert_eq!(log.count_for(0x12), Some(1));
        let ws = w.finish();
        assert!(ws.iter().any(|x| x.kind == WarnKind::Other));
    }

    #[test]
    fn a_later_transaction_with_a_wrong_checksum_ends_the_log() {
        let bytes = log_bytes(&[&[(0x10, 2)], &[(0x10, 3)], &[(0x10, 9)]], Some(1));
        let h = header(1, 0, bytes.len() as u64);
        let mut w = Warnings::new(10);
        let log = read_tx_log(&bytes, &h, &Limits::default(), &mut w).unwrap();
        assert_eq!(log.transactions, 1);
        assert_eq!(log.later, 0);
        assert_eq!(log.count_for(0x10), Some(2));
    }

    #[test]
    fn counted_transactions_need_no_checksum() {
        let bytes = log_bytes(&[&[(0x10, 2)], &[(0x10, 3)]], Some(0));
        let h = header(2, 0, bytes.len() as u64);
        let mut w = Warnings::new(10);
        let log = read_tx_log(&bytes, &h, &Limits::default(), &mut w).unwrap();
        assert_eq!(log.transactions, 2);
        assert_eq!(log.later, 0);
        assert_eq!(log.count_for(0x10), Some(3));
    }
}
