//! MARKED PLACE for the goldens that need the real sample corpus (PR 3.17, tests/README.md).
//!
//! `crates/notecraft-onenote/tests/corpus/` does not exist yet. While it is missing this test
//! passes without checking anything. Once the corpus is committed, replace the body: read each
//! file with the engine's `map_file`, render every page, and compare with `tests/golden/<name>/`
//! (the list is in tests/README.md).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

#[test]
fn corpus_goldens_wait_for_the_sample_corpus() {
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("../notecraft-onenote/tests/corpus");
    if !corpus.is_dir() {
        // No corpus yet: nothing to compare. This is expected until the maintainer adds it.
        return;
    }
    // The corpus exists. Add the golden comparisons here (see tests/README.md) and remove this
    // fail-safe so the missing goldens cannot be forgotten.
    panic!(
        "tests/corpus/ exists but the goldens are not written: see crates/notecraft-onenote-import/tests/README.md"
    );
}
