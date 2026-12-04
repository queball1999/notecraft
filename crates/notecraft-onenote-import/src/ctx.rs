//! The state of one import (`Shared`) and of one page (`PageCtx`).

use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use crate::links::PageLinks;
use crate::output::{token, Attachment, Summary};
use crate::report::{Kind, Report, Scope};
use crate::tags::Tags;

/// Everything the pages of one import share.
pub(crate) struct Shared {
    pub tags: Tags,
    pub report: Report,
    pub links: PageLinks,
    pub summary: Summary,
}

/// The state while one page is mapped.
pub(crate) struct PageCtx<'a> {
    pub shared: &'a mut Shared,
    /// Where findings about this page are filed.
    pub scope: Scope,
    /// The most common font and size of the page's text: runs that match are not wrapped in a
    /// font or size span, so a page in one font stays clean.
    pub base_font: Option<String>,
    pub base_size: Option<u16>,
    pub attachments: Vec<Attachment>,
    /// (content hash, length, name) to the index in `attachments`, so one picture used twice
    /// is stored once.
    seen: HashMap<(u64, usize, String), usize>,
    /// How often each attachment's link was written so far, by (token, is a file): the `nth` of
    /// a placed picture or file (docs/markdown.md section 3.4).
    written: HashMap<(String, bool), usize>,
    /// Equations checked for typesetting on this page (bounded).
    pub math_checks: usize,
    next_object: usize,
}

/// Most equations checked per page.
pub(crate) const MAX_MATH_CHECKS: usize = 400;

impl<'a> PageCtx<'a> {
    pub(crate) fn new(shared: &'a mut Shared, scope: Scope) -> Self {
        Self {
            shared,
            scope,
            base_font: None,
            base_size: None,
            attachments: Vec::new(),
            seen: HashMap::new(),
            written: HashMap::new(),
            math_checks: 0,
            next_object: 0,
        }
    }

    /// File a finding about this page.
    pub(crate) fn note(&mut self, kind: Kind, detail: impl Into<String>) {
        let scope = self.scope.clone();
        self.shared.report.add(scope, kind, detail);
    }

    /// The placeholder for a file with these bytes and this name (the same file twice gives
    /// the same placeholder).
    pub(crate) fn attach(&mut self, name: &str, data: &Arc<Vec<u8>>) -> String {
        let mut hasher = DefaultHasher::new();
        data.hash(&mut hasher);
        let key = (hasher.finish(), data.len(), name.to_owned());
        if let Some(i) = self.seen.get(&key) {
            if let Some(a) = self.attachments.get(*i) {
                return a.token.clone();
            }
        }
        let tok = token(self.attachments.len());
        self.seen.insert(key, self.attachments.len());
        self.attachments.push(Attachment {
            token: tok.clone(),
            name: name.to_owned(),
            data: Arc::clone(data),
        });
        tok
    }

    /// Count one more link to `token` in the page text and return which occurrence it is
    /// (counting from 0), for a picture (`file` false) or a file paragraph (`file` true).
    pub(crate) fn occurrence(&mut self, token: &str, file: bool) -> usize {
        let n = self.written.entry((token.to_owned(), file)).or_default();
        let at = *n;
        *n += 1;
        at
    }

    /// A fresh id for a placed object: `i1`, `i2`, ... for pictures, `f1`, ... for files.
    pub(crate) fn object_id(&mut self, file: bool) -> String {
        self.next_object += 1;
        format!("{}{}", if file { "f" } else { "i" }, self.next_object)
    }
}
