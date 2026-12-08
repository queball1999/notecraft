//! The index schema and its migrations (docs/markdown.md section 8).
//!
//! The schema version is the SQLite `user_version` pragma. Each entry of [`MIGRATIONS`]
//! takes the database from version `n` to `n + 1`; a new schema adds an entry and never
//! edits an old one. The index is a cache, so a database from a newer NoteCraft is not
//! migrated down: the caller deletes and rebuilds it.

use rusqlite::Connection;

/// Version 1: every table of the section 8 schema. Phase 1 fills `sections`, `pages`, and
/// `attachments`; Phase 2 fills `links`, `tags`, and `fts_pages`.
const V1: &str = "
CREATE TABLE sections (
    path    TEXT PRIMARY KEY NOT NULL,
    parent  TEXT NOT NULL,
    name    TEXT NOT NULL,
    kind    TEXT NOT NULL,
    color   INTEGER,
    ord     INTEGER NOT NULL
);
CREATE TABLE pages (
    id       TEXT PRIMARY KEY NOT NULL,
    path     TEXT NOT NULL UNIQUE,
    section  TEXT NOT NULL,
    title    TEXT NOT NULL,
    kind     TEXT NOT NULL,
    level    INTEGER NOT NULL,
    ord      INTEGER NOT NULL,
    created  INTEGER NOT NULL,
    modified INTEGER NOT NULL,
    size     INTEGER NOT NULL,
    hash     INTEGER NOT NULL
);
CREATE INDEX pages_by_section ON pages (section, ord);
CREATE TABLE links (
    source_page   TEXT NOT NULL,
    target_text   TEXT NOT NULL,
    resolved_page TEXT,
    start_byte    INTEGER NOT NULL,
    end_byte      INTEGER NOT NULL
);
CREATE INDEX links_by_source ON links (source_page);
CREATE TABLE tags (
    page       TEXT NOT NULL,
    tag        TEXT NOT NULL,
    start_byte INTEGER NOT NULL,
    end_byte   INTEGER NOT NULL
);
CREATE INDEX tags_by_page ON tags (page);
CREATE TABLE attachments (
    path  TEXT PRIMARY KEY NOT NULL,
    size  INTEGER NOT NULL,
    mime  TEXT NOT NULL,
    hash  INTEGER
);
CREATE TABLE attachment_refs (
    attachment TEXT NOT NULL,
    page       TEXT NOT NULL,
    PRIMARY KEY (attachment, page)
);
CREATE VIRTUAL TABLE fts_pages USING fts5(page UNINDEXED, title, body);
";

/// Version 2: the title from a page's frontmatter, read by the engine after a refresh
/// (storage cannot parse markdown). Null means no frontmatter title is known, and the
/// file name is the title.
const V2: &str = "ALTER TABLE pages ADD COLUMN fm_title TEXT;";

/// Version 3: whether a page folds its subpages away in the page list (the `collapsed`
/// key of a page entry in `.section.toml`), so a tree built from the index matches the
/// folder reader.
const V3: &str = "ALTER TABLE pages ADD COLUMN collapsed INTEGER NOT NULL DEFAULT 0;";

/// Version 4: the content hash a page's full-text row was built from, so a page whose file
/// changed since is found by `pages_needing_text`. Null means no text is stored yet.
const V4: &str = "ALTER TABLE pages ADD COLUMN text_hash INTEGER;";

/// Version 5: the section folder an attachment belongs to (empty for the notebook folder)
/// and its file modified time, so a search can limit attachments to a scope.
const V5: &str = "
ALTER TABLE attachments ADD COLUMN section TEXT NOT NULL DEFAULT '';
ALTER TABLE attachments ADD COLUMN modified INTEGER NOT NULL DEFAULT 0;
DELETE FROM attachments;
";

/// Version 6: page links (PR 2.2). `links_hash` is the content hash a page's `links` rows
/// were built from, so a page whose file changed since is found by `pages_needing_links`
/// (null means no link rows yet). `page_aliases` holds the frontmatter `aliases` of each page,
/// which the last step of link resolution needs. The old link rows are dropped: nothing
/// filled them before.
const V6: &str = "
ALTER TABLE pages ADD COLUMN links_hash INTEGER;
CREATE TABLE page_aliases (
    page  TEXT NOT NULL,
    alias TEXT NOT NULL
);
CREATE INDEX page_aliases_by_page ON page_aliases (page);
DELETE FROM links;
";

/// Version 7: what the tags table needs for note tags (docs/markdown.md section 4): the
/// paragraph that holds a tag, its text, and whether a To Do is checked, plus the content
/// hash the tags were read from, so the engine finds the pages whose tags are out of date.
const V7: &str = "
ALTER TABLE tags ADD COLUMN holder_start INTEGER NOT NULL DEFAULT 0;
ALTER TABLE tags ADD COLUMN holder_end INTEGER NOT NULL DEFAULT 0;
ALTER TABLE tags ADD COLUMN body TEXT NOT NULL DEFAULT '';
ALTER TABLE tags ADD COLUMN checked INTEGER;
CREATE INDEX tags_by_tag ON tags (tag);
ALTER TABLE pages ADD COLUMN tags_hash INTEGER;
";

/// Version 8: the page id from a page's frontmatter (`notecraft.id`), read by the engine for
/// pages that are new or changed, so a page that was renamed outside NoteCraft can be found
/// again by id (PR 2.3). Null means the page has no id.
const V8: &str = "ALTER TABLE pages ADD COLUMN fm_id TEXT;";

/// Version 9: no schema change. Page search text now leaves out HTML comments (NoteCraft
/// container markers) and HTML tags, so every page's full-text row is built again.
const V9: &str = "UPDATE pages SET text_hash = NULL;";

/// Migrations in order. Index `n` upgrades version `n` to `n + 1`.
pub(super) const MIGRATIONS: &[&str] = &[V1, V2, V3, V4, V5, V6, V7, V8, V9];

/// The schema version this build writes.
pub const SCHEMA_VERSION: i64 = MIGRATIONS.len() as i64;

/// The version recorded in the database (0 for a new one).
pub(super) fn version(conn: &Connection) -> rusqlite::Result<i64> {
    conn.query_row("PRAGMA user_version", [], |row| row.get(0))
}

/// Run every migration the database has not seen yet, each in its own transaction.
/// A database from a newer schema is an error, because it cannot be read safely.
pub(super) fn migrate(conn: &mut Connection) -> rusqlite::Result<()> {
    let mut current = version(conn)?;
    if current > SCHEMA_VERSION {
        return Err(rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_SCHEMA),
            Some(format!(
                "index schema {current} is newer than {SCHEMA_VERSION}"
            )),
        ));
    }
    while current < SCHEMA_VERSION {
        let Some(sql) = usize::try_from(current)
            .ok()
            .and_then(|n| MIGRATIONS.get(n))
        else {
            break;
        };
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        current += 1;
        tx.pragma_update(None, "user_version", current)?;
        tx.commit()?;
    }
    Ok(())
}
