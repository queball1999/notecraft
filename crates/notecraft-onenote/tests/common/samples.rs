//! Sample sections built from the object model of [MS-ONE] 3.1 (a section with one page: a
//! title and a paragraph "Text with formatting" in three runs), with extra pages that use the
//! other content types of docs/onenote-import.md section 5.
#![allow(dead_code)]

use super::*;
use notecraft_onenote::pid::{jcid, prop};

/// 2010-01-01 12:00:00 as FILETIME ticks (the example of [MS-ONE] 3.1 uses this time).
pub const FILETIME_2010: u64 = 129_067_776_000_000_000 + 12 * 3600 * 10_000_000;
pub const GUID_SECTION: u8 = 0x11;

pub fn o(space: u8, n: u32) -> ExGuid {
    eg(space, n)
}

pub fn style(oid: ExGuid, name: &str, bold: bool, size: Option<u16>) -> Obj {
    let mut props = vec![(prop::PARAGRAPH_STYLE_ID, V::Wz(name.into()))];
    if bold {
        props.push((prop::BOLD, V::Bool(true)));
    }
    if let Some(s) = size {
        props.push((prop::FONT_SIZE, V::U16(s)));
    }
    Obj::prop(oid, jcid::PARAGRAPH_STYLE_OBJECT, props)
}

pub fn run_format(oid: ExGuid, bold: bool, italic: bool) -> Obj {
    let mut props = vec![(prop::LANGUAGE_ID, V::U32(0x0409))];
    if bold {
        props.push((prop::BOLD, V::Bool(true)));
    }
    if italic {
        props.push((prop::ITALIC, V::Bool(true)));
    }
    Obj::prop(oid, jcid::PARAGRAPH_STYLE_OBJECT, props)
}

/// The text paragraph of the example: "Text with formatting", runs 0..5, 5..9, 9..end.
pub fn text_paragraph(
    ids: &mut u32,
    space: u8,
    text: &str,
    style_oid: ExGuid,
    fmts: (ExGuid, ExGuid),
    objs: &mut Vec<Obj>,
) -> ExGuid {
    let mut next = || {
        *ids += 1;
        o(space, *ids)
    };
    let rt = next();
    let oe = next();
    objs.push(Obj::prop(
        rt,
        jcid::RICH_TEXT_OE_NODE,
        vec![
            (prop::LAST_MODIFIED_TIME, V::U32(946_771_200)),
            (
                prop::TEXT_RUN_FORMATTING,
                V::Oids(vec![fmts.0, fmts.1, fmts.0]),
            ),
            (prop::TEXT_RUN_INDEX, u32s(&[5, 9])),
            (prop::PARAGRAPH_STYLE, V::Oid(style_oid)),
            (
                prop::TEXT_EXTENDED_ASCII,
                V::Bytes(text.as_bytes().to_vec()),
            ),
            (prop::RICH_EDIT_TEXT_LANG_ID, V::U16(0x0409)),
        ],
    ));
    objs.push(Obj::prop(
        oe,
        jcid::OUTLINE_ELEMENT_NODE,
        vec![
            (prop::CONTENT_CHILD_NODES, V::Oids(vec![rt])),
            (prop::OUTLINE_ELEMENT_CHILD_LEVEL, V::U8(1)),
            (prop::CREATION_TIME_STAMP, V::U32(946_771_200)),
        ],
    ));
    oe
}

pub fn outline(oid: ExGuid, x: f32, y: f32, children: Vec<ExGuid>) -> Obj {
    Obj::prop(
        oid,
        jcid::OUTLINE_NODE,
        vec![
            (prop::ELEMENT_CHILD_NODES, V::Oids(children)),
            (prop::OFFSET_FROM_PARENT_HORIZ, V::F32(x)),
            (prop::OFFSET_FROM_PARENT_VERT, V::F32(y)),
            (prop::LAYOUT_MAX_WIDTH, V::F32(6.0)),
        ],
    )
}

/// A page object space: manifest, page node, title, one outline with `content` children, and
/// the metadata object. Extra objects can be added through `extra`.
pub fn page_space(
    space: u8,
    title: &str,
    level: u32,
    deleted: bool,
    content_oes: &dyn Fn(&mut u32, &mut Vec<Obj>) -> Vec<ExGuid>,
    page_extra: Vec<(u32, V)>,
) -> SpaceSpec {
    let mut ids = 0u32;
    let mut objs = Vec::new();
    let manifest = o(space, 1);
    let page = o(space, 2);
    let meta = o(space, 3);
    ids += 3;
    let stl_normal = o(space, 4);
    let stl_title = o(space, 5);
    let f1 = o(space, 6);
    let f2 = o(space, 7);
    ids += 4;
    objs.push(style(stl_normal, "Normal", false, None));
    objs.push(style(stl_title, "Title", true, Some(40)));
    objs.push(run_format(f1, false, false));
    objs.push(run_format(f2, true, false));
    // Title block.
    let title_node = {
        ids += 1;
        o(space, ids)
    };
    let title_outline = {
        ids += 1;
        o(space, ids)
    };
    let title_rt = {
        ids += 1;
        o(space, ids)
    };
    let title_oe = {
        ids += 1;
        o(space, ids)
    };
    objs.push(Obj::prop(
        title_rt,
        jcid::RICH_TEXT_OE_NODE,
        vec![
            (prop::TEXT_RUN_FORMATTING, V::Oids(vec![f1])),
            (prop::PARAGRAPH_STYLE, V::Oid(stl_title)),
            (
                prop::TEXT_EXTENDED_ASCII,
                V::Bytes(title.as_bytes().to_vec()),
            ),
            (prop::IS_TITLE_TEXT, V::Bool(true)),
        ],
    ));
    objs.push(Obj::prop(
        title_oe,
        jcid::OUTLINE_ELEMENT_NODE,
        vec![
            (prop::CONTENT_CHILD_NODES, V::Oids(vec![title_rt])),
            (prop::IS_TITLE_TEXT, V::Bool(true)),
        ],
    ));
    objs.push(Obj::prop(
        title_outline,
        jcid::OUTLINE_NODE,
        vec![
            (prop::ELEMENT_CHILD_NODES, V::Oids(vec![title_oe])),
            (prop::IS_TITLE_TEXT, V::Bool(true)),
        ],
    ));
    objs.push(Obj::prop(
        title_node,
        jcid::TITLE_NODE,
        vec![
            (prop::ELEMENT_CHILD_NODES, V::Oids(vec![title_outline])),
            (prop::OFFSET_FROM_PARENT_HORIZ, V::F32(0.5)),
            (prop::OFFSET_FROM_PARENT_VERT, V::F32(0.5)),
        ],
    ));
    // Content outline.
    let oes = content_oes(&mut ids, &mut objs);
    ids += 1;
    let out = o(space, ids);
    objs.push(outline(out, 1.0, 2.4, oes));
    let mut page_props = vec![
        (prop::LAST_MODIFIED_TIME, V::U32(946_771_200)),
        (prop::ELEMENT_CHILD_NODES, V::Oids(vec![out])),
        (
            prop::STRUCTURE_ELEMENT_CHILD_NODES,
            V::Oids(vec![title_node]),
        ),
        (prop::PAGE_WIDTH, V::F32(17.0)),
        (prop::PAGE_HEIGHT, V::F32(22.0)),
        (prop::AUTHOR, V::Wz("Microsoft".into())),
        (prop::PORTRAIT_PAGE, V::Bool(true)),
    ];
    page_props.extend(page_extra);
    objs.push(Obj::prop(page, jcid::PAGE_NODE, page_props));
    objs.push(Obj::prop(
        manifest,
        jcid::PAGE_MANIFEST_NODE,
        vec![(prop::CONTENT_CHILD_NODES, V::Oids(vec![page]))],
    ));
    let mut meta_props = vec![
        (
            prop::NOTEBOOK_MANAGEMENT_ENTITY_GUID,
            V::Bytes(guid(0xB0 + space).0.to_vec()),
        ),
        (prop::CACHED_TITLE_STRING, V::Wz(title.into())),
        (prop::PAGE_LEVEL, V::U32(level)),
        (prop::TOPOLOGY_CREATION_TIME_STAMP, V::U64(FILETIME_2010)),
    ];
    if deleted {
        meta_props.push((prop::IS_DELETED_GRAPH_SPACE_CONTENT, V::Bytes(vec![1])));
    }
    objs.push(Obj::prop(meta, jcid::PAGE_META_DATA, meta_props));
    SpaceSpec::single(
        o(space, 0x70),
        RevSpec::new(o(space, 0x71), vec![(1, manifest), (2, meta)], objs),
    )
}

/// The page of [MS-ONE] 3.1: "Text with formatting".
pub fn example_page(space: u8, title: &str, level: u32) -> SpaceSpec {
    page_space(
        space,
        title,
        level,
        false,
        &|ids, objs| {
            let sp = space;
            let normal = o(sp, 4);
            let f1 = o(sp, 6);
            let f2 = o(sp, 7);
            vec![text_paragraph(
                ids,
                sp,
                "Text with formatting",
                normal,
                (f1, f2),
                objs,
            )]
        },
        Vec::new(),
    )
}

/// A section with pages. `pages[i]` is `(space id byte, spec)`.
pub fn section_spec(
    name: &str,
    pages: Vec<(u8, u32, SpaceSpec)>,
    series_split: usize,
) -> StoreSpec {
    let sec_space = o(0x20, 0x70);
    let section_node = o(0x20, 1);
    let meta = o(0x20, 2);
    let mut objs = Vec::new();
    let split = series_split.min(pages.len());
    let (first, second) = pages.split_at(split);
    let mut series_ids = Vec::new();
    for (si, chunk) in [first, second].iter().enumerate() {
        if chunk.is_empty() {
            continue;
        }
        let sid = o(0x20, 10 + si as u32);
        series_ids.push(sid);
        objs.push(Obj::prop(
            sid,
            jcid::PAGE_SERIES_NODE,
            vec![
                (
                    prop::NOTEBOOK_MANAGEMENT_ENTITY_GUID,
                    V::Bytes(guid(0xC0 + si as u8).0.to_vec()),
                ),
                (
                    prop::CHILD_GRAPH_SPACE_ELEMENT_NODES,
                    V::Osids(chunk.iter().map(|(_, _, s)| s.id).collect()),
                ),
                (prop::TOPOLOGY_CREATION_TIME_STAMP, V::U64(FILETIME_2010)),
            ],
        ));
    }
    objs.push(Obj::prop(
        section_node,
        jcid::SECTION_NODE,
        vec![
            (
                prop::NOTEBOOK_MANAGEMENT_ENTITY_GUID,
                V::Bytes(guid(0xEC).0.to_vec()),
            ),
            (prop::ELEMENT_CHILD_NODES, V::Oids(series_ids)),
            (prop::TOPOLOGY_CREATION_TIME_STAMP, V::U64(FILETIME_2010)),
        ],
    ));
    objs.push(Obj::prop(
        meta,
        jcid::SECTION_META_DATA,
        vec![
            (prop::SCHEMA_REVISION_IN_ORDER_TO_READ, V::U32(0x28)),
            (prop::SECTION_DISPLAY_NAME, V::Wz(name.into())),
        ],
    ));
    let mut spaces = vec![SpaceSpec::single(
        sec_space,
        RevSpec::new(o(0x20, 0x71), vec![(1, section_node), (2, meta)], objs),
    )];
    for (_, _, s) in pages {
        spaces.push(s);
    }
    StoreSpec {
        is_toc: false,
        spaces,
        root: sec_space,
        guid_file: guid(GUID_SECTION),
        guid_ancestor: guid(0x22),
        file_data: Vec::new(),
    }
}

/// The section of [MS-ONE] 3.1: one page.
pub fn example_section() -> StoreSpec {
    section_spec(
        "Example",
        vec![(0x30, 1, example_page(0x30, "Page Title", 1))],
        1,
    )
}

/// A table of contents ([MS-ONE] 2.1.15) with `names` as section entries.
pub fn toc_spec(names: &[&str]) -> StoreSpec {
    let sp = o(0x40, 0x70);
    let root = o(0x40, 1);
    let mut objs = Vec::new();
    let mut entries = Vec::new();
    for (i, n) in names.iter().enumerate() {
        let e = o(0x40, 10 + i as u32);
        entries.push(e);
        objs.push(Obj::prop(
            e,
            jcid::TOC,
            vec![
                (
                    prop::FILE_IDENTITY_GUID,
                    V::Bytes(guid(0x60 + i as u8).0.to_vec()),
                ),
                (0x3333, V::Wz((*n).to_string())),
                (0x3334, V::U32(i as u32)),
            ],
        ));
    }
    objs.push(Obj::prop(
        root,
        jcid::TOC,
        vec![
            (0x3330, V::Oids(entries)),
            (prop::ENABLE_HISTORY, V::Bool(true)),
        ],
    ));
    StoreSpec {
        is_toc: true,
        spaces: vec![SpaceSpec::single(
            sp,
            RevSpec::new(o(0x40, 0x71), vec![(1, root)], objs),
        )],
        root: sp,
        guid_file: guid(0x22),
        guid_ancestor: Guid::ZERO,
        file_data: Vec::new(),
    }
}

/// A page with one picture in the file data store (`<ifndf>` with the GUID `guid(pic)`), and
/// one more picture whose reference has no data when `dangling` is set.
pub fn picture_page(space: u8, title: &str, pic: u8, dangling: bool) -> SpaceSpec {
    page_space(
        space,
        title,
        1,
        false,
        &|ids, objs| {
            let mut oes = Vec::new();
            let mut one = |ids: &mut u32, guid_byte: u8, name: &str, objs: &mut Vec<Obj>| {
                let data = o(space, 0x80 + u32::from(guid_byte));
                *ids += 1;
                let img = o(space, *ids);
                *ids += 1;
                let oe = o(space, *ids);
                objs.push(Obj::File {
                    oid: data,
                    jcid: 0x0008_0039,
                    reference: format!("<ifndf>{}", guid(guid_byte)),
                    extension: ".png".into(),
                    bytes: None,
                });
                objs.push(Obj::prop(
                    img,
                    jcid::IMAGE_NODE,
                    vec![
                        (prop::PICTURE_CONTAINER, V::Oid(data)),
                        (prop::IMAGE_FILENAME, V::Wz(name.into())),
                        (prop::PICTURE_WIDTH, V::F32(2.0)),
                        (prop::PICTURE_HEIGHT, V::F32(1.0)),
                    ],
                ));
                objs.push(Obj::prop(
                    oe,
                    jcid::OUTLINE_ELEMENT_NODE,
                    vec![(prop::CONTENT_CHILD_NODES, V::Oids(vec![img]))],
                ));
                oes.push(oe);
            };
            one(ids, pic, "Untitled picture.png", objs);
            if dangling {
                one(ids, pic.wrapping_add(1), "lost.png", objs);
            }
            oes
        },
        Vec::new(),
    )
}

/// A section with one picture page. The picture bytes go in the file data store.
pub fn picture_section(png: &[u8], dangling: bool) -> StoreSpec {
    let mut spec = section_spec(
        "Pics",
        vec![(0x30, 1, picture_page(0x30, "Pictures", 0x77, dangling))],
        1,
    );
    spec.file_data.push((guid(0x77), png.to_vec()));
    spec
}

/// The version history context of a page object space ([MS-ONE] 2.1.18, docs/onenote-import.md
/// section 5, Versions row).
pub fn version_history_context() -> ExGuid {
    ExGuid::new(
        Guid::from_fields(
            0x7111_497F,
            0x1B6B,
            0x4209,
            [0x94, 0x91, 0xC9, 0x8B, 0x04, 0xCF, 0x4C, 0x5A],
        ),
        1,
    )
}

/// The structure of the hand check on 4abe5d7 (docs/onenote-write.md section 30): a section
/// with two page series. The first page reads ("Read"). The second series lists a page object
/// space that holds only a version history revision (role 1 in the version history context,
/// roots jcidVersionHistoryContent and jcidVersionHistoryMetaData), so the file has no content
/// for that page; the series node repeats its metadata with the cached title `cached`.
pub fn version_history_only_section(cached: &str) -> StoreSpec {
    let sp = 0x31;
    let vh = SpaceSpec::single(
        o(sp, 0x70),
        RevSpec {
            context: version_history_context(),
            ..RevSpec::new(
                o(sp, 0x71),
                vec![(1, o(sp, 1)), (2, o(sp, 2))],
                vec![
                    Obj::prop(o(sp, 1), jcid::VERSION_HISTORY_CONTENT, Vec::new()),
                    Obj::prop(
                        o(sp, 2),
                        jcid::VERSION_HISTORY_META_DATA,
                        vec![(prop::SCHEMA_REVISION_IN_ORDER_TO_READ, V::U32(0x28))],
                    ),
                ],
            )
        },
    );
    let mut spec = section_spec(
        "Check",
        vec![(0x30, 1, example_page(0x30, "Read", 1)), (sp, 1, vh)],
        1,
    );
    // The second series node (o(0x20, 11)) repeats the page metadata above the graph space.
    let meta = o(0x20, 21);
    if let Some(objs) = spec
        .spaces
        .first_mut()
        .and_then(|s| s.revs.first_mut())
        .map(|r| &mut r.objects)
    {
        for obj in objs.iter_mut() {
            if let Obj::Prop { oid, props, .. } = obj {
                if *oid == o(0x20, 11) {
                    props.push((
                        prop::META_DATA_OBJECTS_ABOVE_GRAPH_SPACE,
                        V::Oids(vec![meta]),
                    ));
                }
            }
        }
        objs.push(Obj::prop(
            meta,
            jcid::PAGE_META_DATA,
            vec![
                (prop::CACHED_TITLE_STRING, V::Wz(cached.into())),
                (prop::SCHEMA_REVISION_IN_ORDER_TO_READ, V::U32(0x28)),
            ],
        ));
    }
    spec
}
