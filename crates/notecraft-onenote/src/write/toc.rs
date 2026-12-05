//! Table of contents writer: a [`Toc`] as a `.onetoc2` file.
//!
//! [MS-ONESTORE] 2.7.2 gives FileIdentityGuid (0x1C001D94). The other property ids of the
//! table of contents are not in the published specifications; the ids below were observed in
//! files OneNote wrote (docs/onenote-write.md section 1.6): 0x1CB9 is the position of an entry
//! (NotebookElementOrderingID), 0x1D6B its file or folder name (FolderChildFilename, a
//! WzInAtom), 0x1CBE its color (a COLORREF), and 0x1CF6 the list of entries on the root.

use super::emit::{colorref, wz, Ps};
use super::ids::{IdSource, OidAlloc};
use super::layout::{build, FileOut, Kind, ObjBody, ObjOut, SpaceOut};
use super::{WriteOptions, WriteResult, Written};
use crate::guid::{ExGuid, Guid};
use crate::pid::{jcid, prop};
use crate::propset::PropValue;
use crate::tree::Toc;

/// FolderChildFilename (observed id).
pub const TOC_FILE_NAME: u32 = 0x1D6B;
/// NotebookElementOrderingID (observed id).
pub const TOC_ORDER: u32 = 0x1CB9;
/// NotebookColor (observed id).
pub const TOC_COLOR: u32 = 0x1CBE;
/// The entries of a table of contents (observed id).
pub const TOC_ENTRIES: u32 = 0x1CF6;

/// Write a table of contents as a `.onetoc2` file.
pub fn write_toc(toc: &Toc, opts: &WriteOptions) -> WriteResult<Written> {
    let mut ids = IdSource::new(opts.seed);
    let guid_file = Guid::parse(&toc.guid_file).unwrap_or_else(|| ids.guid());
    let gosid = ExGuid::new(ids.guid(), 1);
    let rid = ExGuid::new(ids.guid(), 1);
    let mut al = OidAlloc::new(&mut ids);
    let mut objects: Vec<ObjOut> = Vec::new();
    let mut entries: Vec<ExGuid> = Vec::new();
    for (i, s) in toc.sections.iter().enumerate() {
        let g = Guid::parse(&s.guid).unwrap_or_else(|| ids.guid());
        let mut ps = Ps::new();
        ps.put(prop::FILE_IDENTITY_GUID, PropValue::Bytes(g.0.to_vec()));
        ps.u32(TOC_ORDER, (i + 1) as u32);
        ps.put(TOC_FILE_NAME, PropValue::Bytes(wz(&s.file_name)));
        if let Some(c) = s.color {
            ps.u32(TOC_COLOR, colorref(c));
        }
        let oid = al.next(&mut ids);
        objects.push(ObjOut {
            oid,
            jcid: jcid::TOC,
            body: ObjBody::Props(ps.set()),
        });
        entries.push(oid);
    }
    let mut ps = Ps::new();
    ps.oids(TOC_ENTRIES, entries);
    if let Some(c) = toc.color {
        ps.u32(TOC_COLOR, colorref(c));
    }
    if let Some(h) = toc.enable_history {
        ps.bool(prop::ENABLE_HISTORY, h);
    }
    let root = al.next(&mut ids);
    objects.push(ObjOut {
        oid: root,
        jcid: jcid::TOC,
        body: ObjBody::Props(ps.set()),
    });
    let bytes = build(
        &FileOut {
            kind: Kind::Toc,
            guid_file,
            root_space: gosid,
            spaces: vec![SpaceOut {
                gosid,
                rid,
                roots: vec![(1, root)],
                objects,
            }],
        },
        &mut ids,
    )?;
    Ok(Written {
        bytes,
        notes: Vec::new(),
    })
}
