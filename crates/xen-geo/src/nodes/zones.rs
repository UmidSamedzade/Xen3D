//! Zones (repeat, for each element, simulation), closures and bundles.
use super::{attrs::{on, write, Comp, COMPS}, mesh::{of_domain, pieces}};
use crate::{field::*, geo::*, join::{join, Carry, Piece}, run::*, value::*};
use std::sync::Arc;
use xen_core::{geonodes::{items, zero, Item}, *};

fn blank(kind: &str) -> Val { value_of(&zero(kind), kind) }
fn single(v: &Val, ty: Ty) -> Result<Col> { let p = Part::Plain; Ok(match v { Val::Fld(f) => cast(&Eval::plain(&p, 1).full(f)?, ty), _ => Col::zeros(ty, 1) }) }
fn count(v: &Val) -> Result<i32> { Ok(i32::get(&single(v, Ty::I)?).first().copied().unwrap_or(0)) }
fn number(i: usize) -> Val { Val::Fld(konst(Col::I(vec![i as i32]))) }
/// The input node of the zone that ends here.
fn start(n: &N) -> Result<u32> { n.plan().zone_input(n.i).ok_or_else(|| XenError::invalid("the zone has no input node; pair one with it (pair_with_output)")) }
fn is_item(s: &Socket) -> bool { s.kind != "CUSTOM" }

fn repeat(n: &mut N) -> Result<()> {
    let z = start(n)?; let (f, i) = (n.f, n.i); let times = count(&n.r.input(f, z as usize, 0)?)?; let m = n.node.inputs.iter().filter(|s| is_item(s)).count();
    let mut state = (0..m).map(|k| n.r.input(f, z as usize, k + 1)).collect::<Result<Vec<_>>>()?;
    for step in 0..times.max(0) as usize { let mut given = vec![number(step)]; given.append(&mut state); let s = n.r.enter_zone(f, z, given, &step.to_string()); state = (0..m).map(|k| n.r.input(s, i, k)).collect::<Result<_>>()?; n.r.leave(s); }
    for (k, v) in state.into_iter().enumerate() { n.out_at(k, v)?; } Ok(())
}

/// Fields that travel on in time are stored on the geometry before them, or else as one value.
fn settle(node: &Node, state: &mut [Val], first: usize) -> Result<()> {
    let list = items(node, "state_items"); let mut last: Option<usize> = None;
    for k in 0..state.len() {
        if matches!(state[k], Val::Geo(_)) { last = Some(k); continue; } let Val::Fld(f) = &state[k] else { continue }; if matches!(f.op, Op::Const(_)) { continue; } let f = f.clone(); let ty = f.ty;
        let Some(g) = last else { state[k] = Val::Fld(konst(single(&Val::Fld(f), ty)?)); continue }; let dom = list.get(k).and_then(|i| i.extra.get("attribute_domain")).map_or("POINT", |v| v); let dom = Dom::parse(dom)?; let name = anonymous();
        if let Val::Geo(a) = &mut state[g] { let a = Arc::make_mut(a); for c in COMPS { write(a, c, dom, &name, "", &konst(Col::B(vec![true])), &f, None)?; } } state[k] = Val::Fld(attr(&name, ty)); let _ = first;
    } Ok(())
}
fn simulation(n: &mut N) -> Result<()> {
    let z = start(n)?; let (f, i) = (n.f, n.i); let m = n.node.inputs.iter().filter(|s| is_item(s)).count() - 1; let path = format!("{}/{}", n.r.frames[f].path, n.plan().nodes[i].0); let host = n.r.host;
    let state = match host.sim_state(&path) {
        Sim::Done(v) => v,
        prev => { let (delta, before) = match prev { Sim::Before(v) => (1.0 / super::inputs::rate(host), v), _ => (0.0, (0..m).map(|k| n.r.input(f, z as usize, k)).collect::<Result<_>>()?) };
            let mut given = vec![Val::Fld(k(delta))]; given.extend(before.iter().cloned()); let s = n.r.enter_zone(f, z, given, "now"); let skip = bool::get(&single(&n.r.input(s, i, 0)?, Ty::B)?).first() == Some(&true);
            let mut v = if skip { before } else { (0..m).map(|k| n.r.input(s, i, k + 1)).collect::<Result<Vec<_>>>()? }; n.r.leave(s); settle(n.node, &mut v, 0)?; host.keep_sim(&path, v.clone()); v }
    };
    for k in 0..m { let v = state.get(k).cloned().unwrap_or_default(); let v = convert(v, &n.node.outputs[k].kind); n.out_at(k, v)?; } Ok(())
}

/// One point, edge or face of a mesh as a mesh of its own; a face begins with its first corner. An edge keeps what its faces hold (from `row` of `carried`).
fn alone(m: &Mesh, d: Dom, i: u32, carried: &Attrs, row: u32, at_points: &Attrs) -> Mesh {
    let at = i as usize; let (vs, es, fs, cs): (Vec<u32>, Vec<u32>, Vec<u32>, Vec<u32>) = match d { Dom::Point => (vec![i], vec![], vec![], vec![]), Dom::Edge => (m.edges[at].to_vec(), vec![i], vec![], vec![]), _ => { let r = m.face(at); (m.corner_vert[r.clone()].to_vec(), m.corner_edge[r.clone()].to_vec(), vec![i], (r.start as u32..r.end as u32).collect()) } }; let n = vs.len() as u32;
    let mut o = Mesh { name: m.name.clone(), positions: gather(&m.positions, &vs), edges: match d { Dom::Point => vec![], Dom::Edge => vec![[0, 1]], _ => (0..n).map(|k| [k, (k + 1) % n]).collect() }, materials: m.materials.clone(), uv_maps: m.uv_maps.clone(), active_uv: m.active_uv, active_render_uv: m.active_render_uv, active_color: m.active_color.clone(), vertex_groups: m.vertex_groups.clone(), ..Default::default() };
    if !cs.is_empty() { o.face_offsets = vec![0, n]; o.corner_vert = (0..n).collect(); o.corner_edge = (0..n).collect(); } if !m.weights.is_empty() { o.weights = vs.iter().map(|v| m.weights[*v as usize].clone()).collect(); }
    for (k, a) in &m.attributes { let l = match a.domain { Domain::Point => &vs, Domain::Edge => &es, Domain::Face => &fs, Domain::Corner => &cs }; if !l.is_empty() { o.attributes.insert(k.clone(), Attribute { domain: a.domain, data: a.data.gather(l) }); } else if d == Dom::Edge && a.domain == Domain::Face && let Some(c) = carried.get(k) { o.attributes.insert(k.clone(), Attribute { domain: Domain::Edge, data: c.data.gather(&[row]) }); } else if d == Dom::Edge && let Some(c) = at_points.get(k) { o.attributes.insert(k.clone(), Attribute { domain: Domain::Point, data: c.data.gather(&vs) }); } } o
}

fn each(n: &mut N) -> Result<()> {
    let z = start(n)? as usize; let (f, i) = (n.f, n.i); let d = n.dom()?; let input = n.plan().nodes[z].1; let Val::Geo(g) = n.r.input(f, z, 0)? else { return Ok(()) }; let mut g = Arc::unwrap_or_clone(g);
    let field = |n: &mut N, k: usize| -> Result<Fld> { let v = n.r.input(f, z, k)?; let ty = ty_of(&input.inputs[k].kind).unwrap_or(Ty::F); let r = n.field_of(v, ty); n.lift = None; Ok(r) };
    let sel = field(n, 1)?; let extra: Vec<usize> = (2..input.inputs.len()).filter(|k| is_item(&input.inputs[*k])).collect(); let fields: Vec<Option<Fld>> = extra.iter().map(|k| if ty_of(&input.inputs[*k].kind).is_some() { field(n, *k).map(Some) } else { Ok(None) }).collect::<Result<_>>()?;
    let element = input.outputs.iter().position(|s| s.identifier == "Element"); let wants = element.is_some_and(|k| n.plan().uses.contains_key(&(z as u32, k as u32)));
    let at = |p: &str| -> Vec<usize> { (0..n.node.inputs.len()).filter(|k| n.node.inputs[*k].identifier.starts_with(p) && is_item(&n.node.inputs[*k])).collect() }; let (mains, gens) = (at("Main_"), at("Generation_")); let made = items(n.node, "generation_items");
    // What an item of a generated geometry belongs to: the geometry before it.
    let kind = |k: &usize| n.node.inputs[*k].kind.clone(); let mut owner = vec![None; gens.len()]; let mut last = None; for (j, k) in gens.iter().enumerate() { if kind(k) == "GEOMETRY" { last = Some(j); } owner[j] = last; }
    let names: Vec<String> = gens.iter().map(|_| anonymous()).collect(); let main_names: Vec<String> = mains.iter().map(|_| anonymous()).collect(); let mut parts: Vec<Vec<Piece>> = gens.iter().map(|_| vec![]).collect(); let mut carry: Carry = vec![]; let mut done = 0usize;
    for c in COMPS {
        let Some((ids, cols, carried)) = on(&g, c, d, |e| { let ids = e.picked(&sel)?; let cols = fields.iter().map(|f| f.as_ref().map(|f| e.full(f)).transpose()).collect::<Result<Vec<_>>>()?; Ok((ids.clone(), cols, if gens.is_empty() && !wants { Default::default() } else { of_domain(e.part, d, &ids) })) })? else { continue };
        let elements: Vec<Geo> = if wants && let (Comp::Mesh, Some(m)) = (c, &g.mesh) {
            // What corners hold goes to the ends of an edge.
            let v = MeshV::new(m); let at_points: Attrs = if d == Dom::Edge { m.attributes.iter().filter(|x| x.1.domain == Domain::Corner).map(|(k, a)| (k.clone(), Attribute { domain: Domain::Point, data: data_of(v.adapt(&col_of(&a.data), Dom::Corner, Dom::Point), super::inst::kind_of(&a.data)) })).collect() } else { Default::default() };
            ids.iter().enumerate().map(|(k, x)| Geo::of_mesh(alone(m, d, *x, &carried, k as u32, &at_points))).collect() } else if wants { let l: Vec<(i32, Vec<u32>)> = ids.iter().enumerate().map(|(k, x)| (k as i32, vec![*x])).collect(); let mut o = vec![Geo::default(); l.len()]; for (k, g) in pieces(&g, c, d, l) { o[k as usize] = g; } o } else { vec![] };
        for (k, a) in carried { if c == Comp::Points && k == "radius" { continue; } let new = col_of(&a.data); match carry.iter_mut().find(|x| x.0 == k) { Some((_, x)) => { let ty = x.ty(); x.append(&cast(&new, ty)); } None => { let mut x = Col::zeros(new.ty(), done); x.append(&new); carry.push((k, x)); } } }
        let mut elements = elements.into_iter(); let mut results: Vec<Option<Col>> = mains.iter().map(|_| None).collect();
        for (j, x) in ids.iter().enumerate() {
            let mut given: Vec<Val> = input.outputs.iter().map(|s| blank(&s.kind)).collect(); given[0] = number(*x as usize); if let (Some(k), Some(g)) = (element, elements.next()) { given[k] = Val::from(g); }
            for (q, k) in extra.iter().enumerate() { let id = &input.inputs[*k].identifier; let v = match &cols[q] { Some(c) => Val::Fld(konst(c.at(*x as usize))), None => n.r.input(f, z, *k)? }; if let Some(o) = input.outputs.iter().position(|s| &s.identifier == id) { given[o] = v; } }
            let s = n.r.enter_zone(f, z as u32, given, &x.to_string());
            for (q, k) in mains.iter().enumerate() { let ty = ty_of(&kind(k)).unwrap_or(Ty::F); let v = single(&n.r.input(s, i, *k)?, ty)?; match &mut results[q] { Some(c) => c.append(&v), r => *r = Some(v) } }
            let mut out = gens.iter().map(|k| n.r.input(s, i, *k)).collect::<Result<Vec<_>>>()?;
            for q in 0..gens.len() { let (Some(o), Some(ty)) = (owner[q], ty_of(&kind(&gens[q]))) else { continue }; if o == q { continue; } let v = std::mem::take(&mut out[q]); let v = n.field_of(v, ty); n.lift = None; let dom = Dom::parse(made.get(q).and_then(|i| i.extra.get("domain")).map_or("POINT", |v| v))?;
                if let Val::Geo(g) = &mut out[o] { let mut h = std::mem::take(g); let name = &names[q]; h = h.each_real(&mut |g| { for c in COMPS { write(g, c, dom, name, "", &konst(Col::B(vec![true])), &v, None)?; } Ok(()) })?; *g = h; } }
            for (q, v) in out.into_iter().enumerate() { if owner[q] == Some(q) && let Val::Geo(g) = v { parts[q].push(Piece { g, m: Mat4::IDENTITY, from: Some((done + j) as u32) }); } }
            n.r.leave(s);
        }
        done += ids.len();
        for (q, r) in results.into_iter().enumerate() { let Some(r) = r else { continue }; let ty = r.ty(); let ids = ids.clone(); write(&mut g, c, d, &main_names[q], "", &konst(Col::B(vec![true])), &whole1(ty, move |e| { let mut o = Col::zeros(ty, e.n); o.scatter(&ids, &r); Ok(o) }), None)?; }
    }
    let to = |n: &N, id: &str| n.node.outputs.iter().position(|s| s.identifier == id); n.out_at(0, g)?;
    for (q, k) in mains.iter().enumerate() { if let Some(o) = to(n, &n.node.inputs[*k].identifier) { let ty = ty_of(&kind(k)).unwrap_or(Ty::F); n.out_at(o, attr(&main_names[q], ty))?; } }
    for (q, k) in gens.iter().enumerate() { let Some(o) = to(n, &n.node.inputs[*k].identifier) else { continue }; if owner[q] == Some(q) { let g = join(std::mem::take(&mut parts[q]), &carry)?; n.out_at(o, g)?; } else if let Some(ty) = ty_of(&kind(k)) { let v = if owner[q].is_some() { attr(&names[q], ty) } else { konst(Col::zeros(ty, 1)) }; n.out_at(o, v)?; } }
    Ok(())
}

/// Runs a closure: values by name in, values by name out.
pub fn call_closure(n: &mut N, c: &Closure, give: &dyn Fn(&str) -> Option<Val>, want: &[Item], tag: &str) -> Result<Vec<Option<Val>>> {
    let plan = n.r.frames[c.frame].plan.clone(); let end = plan.nodes[c.output as usize].1; let (ins, outs) = (items(end, "input_items"), items(end, "output_items")); let ask = |r: &mut Run, f: usize| -> Result<Vec<Option<Val>>> { want.iter().map(|w| outs.iter().position(|o| o.name == w.name).map(|k| Ok(convert(r.input(f, c.output as usize, k)?, geonodes::socket_kind(&w.ty)))).transpose()).collect() };
    let Some(z) = plan.zone_input(c.output as usize) else { return ask(n.r, c.frame) }; let given = ins.iter().map(|i| { let kind = geonodes::socket_kind(&i.ty); give(&i.name).map_or_else(|| blank(kind), |v| convert(v, kind)) }).collect(); let f = n.r.enter_zone(c.frame, z, given, tag); let r = ask(n.r, f)?; n.r.leave(f); Ok(r)
}

fn find<'b>(b: &'b Bundle, path: &str) -> Option<&'b Val> { match path.split_once('/') { None => b.get(path), Some((a, rest)) => match b.get(a)? { Val::Bundle(b) => find(b, rest), _ => None } } }
fn put(b: &mut Bundle, path: &str, v: Val) { match path.split_once('/') { None => { b.insert(path.into(), v); } Some((a, rest)) => { let e = b.entry(a.into()).or_default(); if !matches!(e, Val::Bundle(_)) { *e = Val::Bundle(Default::default()); } if let Val::Bundle(x) = e { put(Arc::make_mut(x), rest, v); } } } }
fn take(b: &mut Bundle, path: &str) { match path.split_once('/') { None => { b.shift_remove(path); } Some((a, rest)) => if let Some(Val::Bundle(x)) = b.get_mut(a) { take(Arc::make_mut(x), rest); } } }
/// Whether a stored value can come out of a socket of this kind.
fn fits(v: &Val, kind: &str) -> bool { match v { Val::Fld(_) => ty_of(kind).is_some(), Val::Geo(_) => kind == "GEOMETRY", Val::Bundle(_) => kind == "BUNDLE", Val::Closure(_) => kind == "CLOSURE", Val::None => false, Val::List(_) | Val::Grid(_) => true, _ => ty_of(kind).is_none() && !matches!(kind, "GEOMETRY" | "BUNDLE" | "CLOSURE") } }

pub fn run(n: &mut N, id: &str) -> Result<bool> {
    let bundle = |n: &mut N| -> Result<Bundle> { Ok(match n.val("Bundle")? { Val::Bundle(b) => Arc::unwrap_or_clone(b), _ => Bundle::default() }) };
    match id {
        "GeometryNodeRepeatOutput" => repeat(n)?, "GeometryNodeSimulationOutput" => simulation(n)?, "GeometryNodeForeachGeometryElementOutput" => each(n)?,
        // Only reached from outside of the zone, where there is no step to speak of.
        "GeometryNodeRepeatInput" | "GeometryNodeSimulationInput" | "GeometryNodeForeachGeometryElementInput" | "NodeClosureInput" => { let k = n.want; let v = blank(&n.node.outputs[k].kind); n.out_at(k, v)?; }
        "NodeClosureOutput" => { n.r.hold(n.f); let c = Val::Closure(Arc::new(Closure { frame: n.f, output: n.i as u32 })); n.out_at(0, c)?; }
        "NodeEvaluateClosure" => {
            let c = n.val("Closure")?; let (ins, outs) = (items(n.node, "input_items"), items(n.node, "output_items")); let vals = (0..ins.len()).map(|k| n.val_at(k + 1)).collect::<Result<Vec<_>>>()?; let give = |name: &str| ins.iter().position(|i| i.name == name).map(|k| vals[k].clone());
            let r = match c { Val::Closure(c) => { let tag = format!("c{}", n.i); call_closure(n, &c, &give, &outs, &tag)? } _ => outs.iter().map(|o| give(&o.name).map(|v| convert(v, geonodes::socket_kind(&o.ty)))).collect() }; for (k, v) in r.into_iter().enumerate() { let v = v.unwrap_or_else(|| blank(&n.node.outputs[k].kind)); n.out_at(k, v)?; }
        }
        "NodeCombineBundle" => { let mut b = Bundle::default(); for k in 0..n.node.inputs.len() { if is_item(&n.node.inputs[k]) { let v = n.val_at(k)?; b.insert(n.node.inputs[k].name.clone(), v); } } n.out_at(0, Val::Bundle(Arc::new(b)))?; }
        "NodeSeparateBundle" => { let b = bundle(n)?; for k in 0..n.node.outputs.len() { let s = &n.node.outputs[k]; if is_item(s) { let v = b.get(&s.name).filter(|v| fits(v, &s.kind)).map_or_else(|| blank(&s.kind), |v| convert(v.clone(), &s.kind)); n.out_at(k, v)?; } } }
        "NodeJoinBundle" => { let mut b = Bundle::default(); for v in n.vals("Bundle")?.into_iter().rev() { if let Val::Bundle(x) = v { for (k, v) in x.iter() { b.insert(k.clone(), v.clone()); } } } n.out_at(0, Val::Bundle(Arc::new(b)))?; }
        "NodeStoreBundleItem" => { let (mut b, p) = (bundle(n)?, n.text("Path")?); let v = n.val("Item")?; if !p.is_empty() { put(&mut b, &p, v); } n.out_at(0, Val::Bundle(Arc::new(b)))?; }
        "NodeGetBundleItem" => { let (mut b, p, gone) = (bundle(n)?, n.text("Path")?, n.bool("Remove")?); let kind = n.node.outputs.iter().find(|s| s.identifier == "Item").map_or("VALUE", |s| s.kind.as_str()); let v = find(&b, &p).filter(|v| fits(v, kind)).cloned(); let there = v.is_some(); if gone && there { take(&mut b, &p); } n.out("Item", v.map_or_else(|| blank(kind), |v| convert(v, kind)))?; n.out("Exists", k(there))?; n.out("Bundle", Val::Bundle(Arc::new(b)))?; }
        _ => return Ok(false),
    } Ok(true)
}
