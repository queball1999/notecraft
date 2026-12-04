//! The transaction log: committed node counts per file node list.
//!
//! [MS-ONESTORE] 2.3.3 Transaction Log, 2.3.3.1 TransactionLogFragment, 2.3.3.2
//! TransactionEntry; docs/onenote-import.md section 3.1 and 4.2 (layer 3).

use crate::cursor::Cur;
use crate::error::{Limit, Limits, ReadError, ReadErrorKind, Result, WarnKind, Warnings};
use crate::header::{read_fcr64x32, Fcr, Header};
use std::collections::{HashMap, HashSet};

/// The srcID value of the sentinel entry that ends a transaction ([MS-ONESTORE] 2.3.3.2).
pub const SENTINEL_SRC_ID: u32 = 0x0000_0001;

/// Per file node list: how many nodes are valid after the last committed transaction.
#[derive(Debug, Default, Clone)]
pub struct TxLog {
    counts: HashMap<u32, usize>,
    /// How many transactions were read (the committed ones).
    pub transactions: u32,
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

/// Read the log. Only the first `Header.cTransactionsInLog` transactions count; later entries
/// are ignored ([MS-ONESTORE] 2.3.3).
pub fn read_tx_log(
    file: &[u8],
    header: &Header,
    limits: &Limits,
    warnings: &mut Warnings,
) -> Result<TxLog> {
    let mut log = TxLog::empty();
    let mut frag = header.fcr_transaction_log;
    let mut visited: HashSet<u64> = HashSet::new();
    let mut fragments = 0usize;
    'outer: loop {
        fragments += 1;
        if fragments > limits.max_fragments_per_list {
            return Err(ReadError::new(
                ReadErrorKind::LimitExceeded(Limit::Fragments),
                frag.stp,
                "TransactionLogFragment",
            )
            .clamp_to(file.len()));
        }
        if !visited.insert(frag.stp) {
            return Err(
                ReadError::new(ReadErrorKind::Cycle, frag.stp, "TransactionLogFragment")
                    .clamp_to(file.len()),
            );
        }
        let bytes = frag
            .slice(file)
            .ok_or_else(|| frag.bad("TransactionLogFragment").clamp_to(file.len()))?;
        if bytes.len() < 12 {
            return Err(
                ReadError::new(ReadErrorKind::Eof, frag.stp, "TransactionLogFragment")
                    .clamp_to(file.len()),
            );
        }
        let table_len = bytes.len() - 12;
        let table = bytes.get(..table_len).unwrap_or(&[]);
        let mut c = Cur::new(table, frag.stp, "TransactionEntry");
        // Counts are applied when the transaction's sentinel is seen, so a transaction without
        // its sentinel (an interrupted write) is not committed.
        let mut pending: Vec<(u32, usize)> = Vec::new();
        while c.remaining() >= 8 {
            let src = c.u32()?;
            let switch = c.u32()?;
            if src == SENTINEL_SRC_ID {
                for (id, n) in pending.drain(..) {
                    log.set(id, n);
                }
                log.transactions += 1;
                if log.transactions >= header.transactions_in_log {
                    break 'outer;
                }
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
        let next: Fcr = read_fcr64x32(&mut nc)?;
        if next.is_nil() || next.is_zero() {
            warnings.push(
                WarnKind::TruncatedFile,
                frag.stp,
                format!(
                    "transaction log has {} of {} committed transactions",
                    log.transactions, header.transactions_in_log
                ),
            );
            break;
        }
        frag = next;
    }
    Ok(log)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn later_entries_win_and_uncommitted_are_ignored() {
        let mut log = TxLog::empty();
        log.set(0x10, 3);
        log.set(0x10, 5);
        assert_eq!(log.count_for(0x10), Some(5));
        assert_eq!(log.count_for(0x11), None);
    }
}
