//! Painting in the page's paint order (docs/markdown.md section 3.4, the `z` list): the passes
//! the canvas draws, back to front, when strokes, shapes, pictures, files, and containers with
//! a place of their own are not in the default order (text and pictures, then shapes, then
//! ink).
//!
//! The engine gives the order ([`notecraft_engine::Session::paint_order`]). This module cuts it
//! into passes of one kind each. A page in the default order has no plan and is drawn the way it
//! always was, in three steps. Highlighter ink is drawn in the ink pass its stroke belongs to
//! only when the multiply paint callback is in use; the fallback (a pre-blended mesh under the
//! text) cannot be interleaved and stays under the text.

use std::collections::HashSet;
use std::sync::Arc;

use notecraft_engine::selection::ObjectRef;
use notecraft_engine::Session;

/// Most passes drawn; a page that alternates more often than this has the rest merged by kind.
const MAX_PASSES: usize = 64;

/// One pass of painting.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Pass {
    /// Containers, pictures, and files with a place of their own, back to front.
    Layout(Vec<ObjectRef>),
    /// Shapes, by id.
    Shapes(Arc<HashSet<String>>),
    /// Strokes, by id.
    Ink(Arc<HashSet<String>>),
}

/// How to draw a page whose order is not the default.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Plan {
    /// The objects drawn by a [`Pass::Layout`]. The text that flows, and every layout object
    /// not listed here, is drawn first.
    pub listed: HashSet<ObjectRef>,
    pub passes: Vec<Pass>,
}

/// The kind of pass an object belongs to: 0 layout, 1 shape, 2 stroke.
fn class(object: &ObjectRef) -> u8 {
    match object {
        ObjectRef::Container(_) | ObjectRef::Picture { .. } | ObjectRef::File { .. } => 0,
        ObjectRef::Shape(_) => 1,
        ObjectRef::Stroke(_) => 2,
    }
}

/// The plan for `order` (back to front), or `None` when it is the default order.
pub(super) fn plan_for(order: &[ObjectRef]) -> Option<Plan> {
    let sorted = order
        .iter()
        .zip(order.iter().skip(1))
        .all(|(a, b)| class(a) <= class(b));
    if sorted {
        return None;
    }
    let mut plan = Plan::default();
    let mut tail: [Vec<&ObjectRef>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    let mut run: Vec<&ObjectRef> = Vec::new();
    let mut run_class = 0u8;
    let flush = |plan: &mut Plan, run: &mut Vec<&ObjectRef>, kind: u8| {
        if run.is_empty() {
            return;
        }
        let pass = match kind {
            0 => Pass::Layout(run.iter().map(|o| (*o).clone()).collect()),
            1 => Pass::Shapes(Arc::new(ids(run))),
            _ => Pass::Ink(Arc::new(ids(run))),
        };
        plan.passes.push(pass);
        run.clear();
    };
    for object in order {
        let kind = class(object);
        if plan.passes.len() >= MAX_PASSES {
            if let Some(list) = tail.get_mut(usize::from(kind)) {
                list.push(object);
            }
            continue;
        }
        if kind != run_class {
            flush(&mut plan, &mut run, run_class);
            run_class = kind;
        }
        run.push(object);
    }
    flush(&mut plan, &mut run, run_class);
    for (kind, list) in tail.iter_mut().enumerate() {
        flush(&mut plan, list, kind as u8);
    }
    plan.listed = order.iter().filter(|o| class(o) == 0).cloned().collect();
    Some(plan)
}

fn ids(objects: &[&ObjectRef]) -> HashSet<String> {
    objects
        .iter()
        .filter_map(|o| match o {
            ObjectRef::Shape(id) | ObjectRef::Stroke(id) => Some(id.clone()),
            _ => None,
        })
        .collect()
}

/// The plan for the page shown, or `None` for the default order. A page with no `z` list is
/// the default without computing anything.
pub(super) fn plan(session: &Session) -> Option<Plan> {
    let page = session.selection().page.as_deref()?;
    if session.page_z(page).is_empty() {
        return None;
    }
    plan_for(&session.paint_order_of(page))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stroke(id: &str) -> ObjectRef {
        ObjectRef::Stroke(id.to_owned())
    }
    fn shape(id: &str) -> ObjectRef {
        ObjectRef::Shape(id.to_owned())
    }
    fn container(id: &str) -> ObjectRef {
        ObjectRef::Container(id.to_owned())
    }

    #[test]
    fn the_default_order_has_no_plan() {
        let order = [container("c1"), shape("a"), stroke("s1"), stroke("s2")];
        assert_eq!(plan_for(&order), None);
        assert_eq!(plan_for(&[]), None);
    }

    #[test]
    fn a_stroke_under_a_container_is_three_passes() {
        let order = [stroke("s1"), container("c1"), shape("a")];
        let plan = plan_for(&order).expect("a plan");
        assert_eq!(plan.passes.len(), 3);
        assert!(matches!(&plan.passes[0], Pass::Ink(ids) if ids.contains("s1")));
        assert!(matches!(&plan.passes[1], Pass::Layout(l) if l == &[container("c1")]));
        assert!(matches!(&plan.passes[2], Pass::Shapes(ids) if ids.contains("a")));
        assert!(plan.listed.contains(&container("c1")));
    }

    #[test]
    fn runs_of_one_kind_share_a_pass_and_many_passes_are_merged() {
        let order = [stroke("s1"), stroke("s2"), container("c1")];
        assert_eq!(plan_for(&order).expect("plan").passes.len(), 2);
        // Alternate far more often than the cap: nothing is lost, the tail is merged by kind.
        let mut many = Vec::new();
        for i in 0..400 {
            many.push(stroke(&format!("s{i}")));
            many.push(container(&format!("c{i}")));
        }
        let plan = plan_for(&many).expect("plan");
        assert!(plan.passes.len() <= MAX_PASSES + 3);
        let strokes: usize = plan
            .passes
            .iter()
            .map(|p| match p {
                Pass::Ink(ids) => ids.len(),
                _ => 0,
            })
            .sum();
        let layouts: usize = plan
            .passes
            .iter()
            .map(|p| match p {
                Pass::Layout(l) => l.len(),
                _ => 0,
            })
            .sum();
        assert_eq!((strokes, layouts), (400, 400));
    }
}
