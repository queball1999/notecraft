//! Preservation helpers for the hybrid write (docs/onenote-write.md section 2.2): copy the
//! object space of a page that did not change out of the source section, and re-attach the
//! foreign top-level objects (ink, shapes, printouts) of a page that is written again.
//!
//! The copy works on decoded objects, not on file bytes: every property, also the ones this
//! crate does not know, is read from the source and written again with the same object ids, so
//! OneNote sees the same page. File data (pictures, attachments) is copied with it.

use super::layout::{ObjBody, ObjOut, SpaceOut};
use super::{WriteError, WriteResult};
use crate::error::{Limits, Warnings};
use crate::guid::{ExGuid, Guid};
use crate::model::{Counters, NoFiles, Walk};
use crate::pid::{jcid, prop};
use crate::propset::{Prop, PropSet, PropValue};
use crate::store::{read_store, DeclBody, Store};
use crate::tree::Section;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Decode one object space (its active revision) into writer objects.
fn space_out(store: &Store<'_>, osid: ExGuid, limits: &Limits) -> WriteResult<SpaceOut> {
    let mut w = Warnings::new(64);
    let space = store
        .space(osid)
        .ok_or_else(|| WriteError::Invalid("a page object space is missing".into()))?;
    let view = space
        .active_view(limits, &mut w)
        .ok_or_else(|| WriteError::Invalid("a page object space has no revision".into()))?;
    if view.encrypted {
        return Err(WriteError::Invalid(
            "an encrypted page cannot be copied".into(),
        ));
    }
    let mut keys: Vec<ExGuid> = view.objects.keys().copied().collect();
    keys.sort_unstable();
    let mut objects = Vec::with_capacity(keys.len());
    for k in keys {
        let Some(vo) = view.objects.get(&k) else {
            continue;
        };
        let body = match &vo.decl.body {
            DeclBody::Prop { .. } => ObjBody::Props(
                store
                    .propset(vo, limits, &mut w)
                    .map_err(|e| WriteError::Invalid(format!("an object cannot be read: {e}")))?,
            ),
            DeclBody::File {
                reference,
                extension,
                bytes,
            } => {
                let guid = reference.strip_prefix("<ifndf>").and_then(Guid::parse);
                let data: Option<Vec<u8>> = match (bytes, guid) {
                    (Some(b), _) => Some(b.to_vec()),
                    (None, Some(g)) => store.file_data_store_object(g, limits).map(<[u8]>::to_vec),
                    _ => None,
                };
                let Some(data) = data else {
                    return Err(WriteError::Invalid(
                        "file data of a page is not in the file data store".into(),
                    ));
                };
                ObjBody::File {
                    guid: guid.unwrap_or_default(),
                    extension: extension.clone(),
                    data: Arc::new(data),
                }
            }
        };
        objects.push(ObjOut {
            oid: k,
            jcid: vo.jcid,
            body,
        });
    }
    let mut roots: Vec<(u32, ExGuid)> = view.roots.iter().map(|(r, o)| (*r, *o)).collect();
    roots.sort_unstable();
    Ok(SpaceOut {
        gosid: osid,
        rid: view.rid,
        roots,
        objects,
    })
}

/// The page object spaces of a source section in reading order: element `i` belongs to
/// `Section::pages[i]` of the tree read from the same bytes.
pub fn source_spaces(bytes: &[u8]) -> WriteResult<Vec<SpaceOut>> {
    let limits = Limits::default();
    let mut w = Warnings::new(limits.max_warnings);
    let store = read_store(bytes, &limits, &mut w)
        .map_err(|e| WriteError::Invalid(format!("the source section cannot be read: {e}")))?;
    let root = store
        .space(store.root_space)
        .ok_or_else(|| WriteError::Invalid("the source has no root object space".into()))?;
    let mut hw = Warnings::new(64);
    let view = root
        .active_view(&limits, &mut hw)
        .ok_or_else(|| WriteError::Invalid("the source has no root revision".into()))?;
    let mut ctr = Counters::default();
    let mut tmp = Section::default();
    let series = {
        let mut walk = Walk::new(&store, &view, &NoFiles, &limits, &mut hw, &mut ctr);
        walk.section_head(&mut tmp)
    };
    let mut out = Vec::new();
    for osid in series.into_iter().flatten() {
        out.push(space_out(&store, osid, &limits)?);
    }
    Ok(out)
}

fn refs_of(ps: &PropSet, out: &mut Vec<ExGuid>) {
    for p in &ps.props {
        match &p.value {
            PropValue::Oid(o) => out.push(*o),
            PropValue::Oids(v) => out.extend(v.iter().copied()),
            PropValue::Array(sets) => sets.iter().for_each(|s| refs_of(s, out)),
            PropValue::Set(s) => refs_of(s, out),
            _ => {}
        }
    }
}

fn page_node(space: &SpaceOut) -> Option<usize> {
    let by_oid: HashMap<ExGuid, usize> = space
        .objects
        .iter()
        .enumerate()
        .map(|(i, o)| (o.oid, i))
        .collect();
    let (_, manifest) = space.roots.iter().find(|(r, _)| *r == 1)?;
    let m = by_oid.get(manifest)?;
    let ObjBody::Props(ps) = &space.objects.get(*m)?.body else {
        return None;
    };
    ps.oids(prop::CONTENT_CHILD_NODES)
        .into_iter()
        .find_map(|o| by_oid.get(&o).copied())
}

/// Copy the top-level objects of `old` that this crate does not model (ink, shapes, printouts:
/// children of the page node whose JCID is not an outline, picture, or file) into `new`, with
/// everything they reference, and list them under the page node of `new`. Returns how many
/// top-level objects were attached.
pub fn reattach_foreign(old: &SpaceOut, new: &mut SpaceOut) -> usize {
    reattach_foreign_with(old, new, false)
}

/// [`reattach_foreign`] with the option of docs/onenote-write.md 19.1: with `drop_ink` the ink
/// containers (strokes and shapes, JCID 0x00060014) and the page counters and summary that go
/// with them are left behind, because the caller writes the page's ink again from its own
/// strokes and shapes and keeping the old containers would draw every stroke twice. Other
/// foreign objects (printouts) are still attached.
pub fn reattach_foreign_with(old: &SpaceOut, new: &mut SpaceOut, drop_ink: bool) -> usize {
    let Some(old_pn) = page_node(old) else {
        return 0;
    };
    let Some(new_pn) = page_node(new) else {
        return 0;
    };
    let by_oid: HashMap<ExGuid, &ObjOut> = old.objects.iter().map(|o| (o.oid, o)).collect();
    let Some(ObjBody::Props(ops)) = old.objects.get(old_pn).map(|o| &o.body) else {
        return 0;
    };
    let known = |j: u32| {
        matches!(
            j & jcid::MASK,
            jcid::OUTLINE_NODE | jcid::IMAGE_NODE | jcid::EMBEDDED_FILE_NODE
        ) || (drop_ink && j & jcid::MASK == crate::observed::ids::jcid::INK_CONTAINER)
    };
    let tops: Vec<ExGuid> = ops
        .oids(prop::ELEMENT_CHILD_NODES)
        .into_iter()
        .filter(|o| by_oid.get(o).is_some_and(|x| !known(x.jcid)))
        .collect();
    if tops.is_empty() {
        return 0;
    }
    // A page with ink carries counters and a summary object on its page node (observed); they
    // go with the ink containers.
    let has_ink = tops.iter().any(|o| {
        by_oid
            .get(o)
            .is_some_and(|x| x.jcid & jcid::MASK == crate::observed::ids::jcid::INK_CONTAINER)
    });
    let ink_props: Vec<Prop> = if has_ink {
        use crate::observed::ids::prop as ip;
        [
            ip::PAGE_INK_COUNT_A,
            ip::PAGE_INK_MARK,
            ip::PAGE_INK_SUMMARY,
            ip::PAGE_INK_COUNT_B,
        ]
        .iter()
        .filter_map(|id| ops.props.iter().find(|p| p.id == *id).cloned())
        .collect()
    } else {
        Vec::new()
    };
    // Transitive closure of references, bounded by the object count of the old space.
    let mut seen: HashSet<ExGuid> = HashSet::new();
    let mut stack = tops.clone();
    stack.extend(ink_props.iter().filter_map(|p| match &p.value {
        PropValue::Oid(o) => Some(*o),
        _ => None,
    }));
    let mut order: Vec<ExGuid> = Vec::new();
    while let Some(o) = stack.pop() {
        if !seen.insert(o) {
            continue;
        }
        let Some(obj) = by_oid.get(&o) else {
            continue;
        };
        order.push(o);
        if let ObjBody::Props(ps) = &obj.body {
            refs_of(ps, &mut stack);
        }
    }
    let have: HashSet<ExGuid> = new.objects.iter().map(|o| o.oid).collect();
    for o in &order {
        if have.contains(o) {
            continue;
        }
        if let Some(obj) = by_oid.get(o) {
            new.objects.push((*obj).clone());
        }
    }
    if let Some(ObjOut {
        body: ObjBody::Props(ps),
        ..
    }) = new.objects.get_mut(new_pn)
    {
        match ps
            .props
            .iter_mut()
            .find(|p| p.id == prop::ELEMENT_CHILD_NODES)
        {
            Some(Prop {
                value: PropValue::Oids(v),
                ..
            }) => v.extend(tops.iter().copied()),
            _ => ps.props.push(Prop {
                id: prop::ELEMENT_CHILD_NODES,
                ty: 0x9,
                value: PropValue::Oids(tops.clone()),
            }),
        }
        for p in ink_props {
            if !ps.props.iter().any(|q| q.id == p.id) {
                ps.props.push(p);
            }
        }
    }
    tops.len()
}
