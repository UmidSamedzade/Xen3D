//! Mesh booleans on an exact arrangement: every decision about topology is made in exact arithmetic, so flush faces, shared edges and touching
//! vertices are ordinary cases. Positions become 32-bit floats once, at the end. Contract: docs/CONTRACTS.md, xen-bool.
//!
//! The steps: weld and triangulate on an integer grid (`world`), intersect and subdivide triangles (`arrange`), find what is inside what
//! (`cells`), then put polygons, attributes and seam marks back together (`build`, `poly`).
/// With the feature "timing": prints the time since the last mark.
pub(crate) fn lap(_what: &str) {
    #[cfg(feature = "timing")]
    { use std::cell::Cell; thread_local! { static T: Cell<Option<std::time::Instant>> = const { Cell::new(None) }; } let n = std::time::Instant::now(); T.with(|t| { if let Some(p) = t.replace(Some(n)) && !_what.is_empty() { eprintln!("  {_what}: {:.2} ms", (n - p).as_secs_f64() * 1e3); } }); }
}
mod arrange;
mod big;
mod build;
mod bvh;
mod cells;
mod geom;
mod hash;
mod poly;
mod settle;
mod tri;
mod world;

use xen_core::{Mat4, Mesh, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoolOp { Union, Intersect, Difference }

#[derive(Clone, Debug)]
pub struct BoolOptions {
    /// Also cut every operand against itself. This happens by itself when an operand turns out to cross itself where it is cut. Separate closed parts of one operand are always cut against each other.
    pub self_intersect: bool,
    /// For open operands, let the generalized winding number alone decide what is inside; otherwise a cut surface also tells by contact.
    pub hole_tolerant: bool,
    /// true: the operands' materials move into new slots; false: faces keep their slot number, or take slot 0 if the first mesh lacks it.
    pub material_transfer: bool,
    /// New edges and slivers thinner than this are merged away (scene units). None: two millionths of the first mesh's size.
    /// The first mesh's vertices stay where they are (those that differ only by float rounding may join); a cutter's vertex this close to one of them joins it.
    pub tolerance: Option<f32>,
    /// Write "xen_cut_edge" (Edge Bool, beside the marks that the operands bring along), "xen_cut_id" (Edge Int: index in `others` of the cutter whose seam it is, else -1) and "xen_cut_face" (Face Int, the same for faces).
    pub mark_cuts: bool,
    /// Faces of different operands in one plane but for rounding count as in one plane: united parts close up, a flush tool leaves no film.
    pub settle: bool,
}
impl Default for BoolOptions { fn default() -> Self { Self { self_intersect: false, hole_tolerant: false, material_transfer: false, tolerance: None, mark_cuts: true, settle: true } } }

/// What a boolean did, and anything about its result worth a second look.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BoolReport {
    /// Vertices made by the cut, and edges marked as seams.
    pub new_verts: usize, pub cut_edges: usize,
    /// Tiny edges and slivers that were merged away.
    pub merged_verts: usize, pub merged_slivers: usize,
    /// Faces thinner than the tolerance, and triangles facing against their face, that are left among the faces the cut touched.
    pub slivers: usize, pub backward_tris: usize,
    /// Edges of the result with one face, and with more than two.
    pub open_edges: usize, pub non_manifold_edges: usize,
    /// Operands that are not closed (0 is the first mesh, 1 the first of `others`).
    pub open_operands: Vec<usize>,
    /// A closed operand crossed itself at the cut, so `self_intersect` was turned on.
    pub self_crossing: bool,
    /// Inside and outside still contradicted each other, so each stretch of surface was kept or dropped by its winding number alone, as for open
    /// meshes. Usually right, but look at the result: `open_edges` and `non_manifold_edges` tell whether it is still a solid.
    pub uncertain: bool,
}

/// `a` combined with every mesh in `others` at once; each comes with the matrix from its space to a's.
/// If inside and outside contradict each other even after self-intersections are resolved, the result is a best effort and `BoolReport::uncertain` says so.
/// Shape keys, loose edges and loose vertices are not carried over.
pub fn boolean(a: &Mesh, others: &[(&Mesh, Mat4)], op: BoolOp, opt: &BoolOptions) -> Result<Mesh> { boolean_report(a, others, op, opt).map(|r| r.0) }

pub fn boolean_report(a: &Mesh, others: &[(&Mesh, Mat4)], op: BoolOp, opt: &BoolOptions) -> Result<(Mesh, BoolReport)> {
    if opt.tolerance.is_some_and(|t| !t.is_finite() || t < 0.0) { return Err(xen_core::XenError::invalid("boolean tolerance must be zero or a positive length")); }
    let mut input = Vec::with_capacity(others.len() + 1); input.push((a, Mat4::IDENTITY)); input.extend_from_slice(others);
    // Enter the thread pool once: each parallel step started from outside it would cost a hand-over between threads.
    rayon::join(|| {
        let r = solve(&input, op, opt, false)?; let bad = |r: &BoolReport| r.open_edges + r.non_manifold_edges;
        if !r.2 || bad(&r.1) == 0 && !r.1.uncertain { return Ok((r.0, r.1)); }
        // Moving did not help: the better of the two, as it came or moved.
        let q = solve(&input, op, &BoolOptions { settle: false, ..opt.clone() }, false)?; Ok(if (q.1.uncertain, bad(&q.1)) < (r.1.uncertain, bad(&r.1)) { (q.0, q.1) } else { (r.0, r.1) })
    }, || ()).0
}

/// The third value tells whether faces were moved into one plane.
fn solve(input: &[(&Mesh, Mat4)], op: BoolOp, opt: &BoolOptions, unsure: bool) -> Result<(Mesh, BoolReport, bool)> {
    let (mut own, mut unsure) = (opt.self_intersect, unsure); lap("");
    loop {
        let mut w = world::World::new(input, opt.settle.then_some(op))?; lap("world, parts");
        let arr = arrange::arrange(&mut w, own); lap("pieces"); let open: Vec<usize> = (0..w.ops.len()).filter(|&i| !w.ops[i].closed).collect();
        if unsure { for o in &mut w.ops { o.closed = false; } }
        let keep = cells::classify(&w, &arr, op, !opt.hole_tolerant); lap("labels");
        // An operand that crosses itself where it is cut: resolve that too. If that does not settle it, go by winding numbers of whole patches.
        if !keep.sound { if own { unsure = true; own = opt.self_intersect; } else { own = true; } continue; }
        let mut r = build::build(&w, &arr, &keep.keep, opt)?; lap("assemble"); r.1.open_operands = open; r.1.self_crossing = !unsure && own && !opt.self_intersect; r.1.uncertain = unsure; return Ok((r.0, r.1, w.settled.is_some()));
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use xen_core::Vec3;
    fn cube(at: Vec3) -> Mesh { let p: Vec<Vec3> = (0..8).map(|i| at + Vec3::new((i & 1) as f32, (i >> 1 & 1) as f32, (i >> 2) as f32)).collect(); Mesh::from_polygons("c", p, &[], [[0u32, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]]).unwrap() }
    #[test]
    fn winding_numbers_alone_give_the_same_solids() {
        let a = cube(Vec3::ZERO);
        for at in [Vec3::new(0.3, 0.4, 0.5), Vec3::new(0.5, 0.0, 0.0), Vec3::new(0.25, 0.25, -0.5), Vec3::new(3.0, 0.0, 0.0)] { let b = cube(at); for op in [BoolOp::Union, BoolOp::Intersect, BoolOp::Difference] {
            let l = [(&a, Mat4::IDENTITY), (&b, Mat4::IDENTITY)]; let (x, p, _) = solve(&l, op, &BoolOptions::default(), false).unwrap(); let (y, q, _) = solve(&l, op, &BoolOptions::default(), true).unwrap();
            assert!(!p.uncertain && q.uncertain && q.open_edges == 0 && q.open_operands.is_empty(), "{at} {op:?} {q:?}"); assert!((x.volume() - y.volume()).abs() < 1e-6, "{at} {op:?}: {} {}", x.volume(), y.volume());
        } }
    }
}
