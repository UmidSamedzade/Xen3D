//! Lists: rows of values without a geometry.
use super::zones::call_closure;
use crate::{field::*, run::*, value::*};
use std::sync::Arc;
use xen_core::{geonodes::items, *};

const MOST: i32 = 1 << 30;
fn size(n: &mut N) -> Result<usize> { let c = n.i32("Count")?; if c > MOST { return Err(XenError::invalid("more than a billion items")); } Ok(c.max(0) as usize) }
fn all(f: &Fld, n: usize) -> Result<Col> { let p = Part::Plain; if n == 0 { return Ok(Col::zeros(f.ty, 0)); } Eval::plain(&p, n).full(f) }
/// A list has no turn at places it lacks, where geometry has zeros.
fn whole_turns(c: Col) -> Col { match c { Col::Q(v) => Col::Q(v.into_iter().map(|q| if q.length_squared() == 0.0 { glam::Quat::IDENTITY } else { q }).collect()), c => c } }
fn list(c: Col) -> Val { Val::List(Arc::new(List::Col(c))) }
fn taken(l: &List, ix: &[u32]) -> Val { Val::List(Arc::new(match l { List::Col(c) => List::Col(c.take(ix)), List::Items(v) => List::Items(ix.iter().map(|i| v[*i as usize].clone()).collect()) })) }

pub fn run(n: &mut N, id: &str) -> Result<bool> {
    match id {
        "GeometryNodeFieldToList" => { let c = size(n)?; for k in 0..n.node.outputs.len() { let s = &n.node.outputs[k]; if s.kind == "CUSTOM" { continue; } let v = if ty_of(&s.kind).is_some() { let f = n.fld_at(k + 1)?; n.lift = None; list(all(&f, c)?) } else { let v = n.val_at(k + 1)?; Val::List(Arc::new(List::Items(vec![v; c]))) }; n.out_at(k, v)?; } }
        "GeometryNodeClosureToList" => {
            let c = size(n)?; let what = items(n.node, "list_items"); let Val::Closure(f) = n.val("Closure")? else { for k in 0..what.len() { let v = match ty_of(&n.node.outputs[k].kind) { Some(t) => list(Col::zeros(t, c)), None => Val::List(Arc::new(List::Items(vec![Val::None; c]))) }; n.out_at(k, v)?; } return Ok(true) };
            // Plain values come from one run over all numbers at once, everything else from a run each.
            let plain = n.node.outputs.iter().filter(|s| s.kind != "CUSTOM").all(|s| ty_of(&s.kind).is_some());
            if plain { let r = call_closure(n, &f, &|k| (k == "Index").then(|| Val::Fld(index())), &what, "l")?; for (k, v) in r.into_iter().enumerate() { let ty = ty_of(&n.node.outputs[k].kind).unwrap_or(Ty::F); let v = match v { Some(Val::Fld(f)) => all(&f, c)?, _ => Col::zeros(ty, c) }; n.out_at(k, list(v))?; } }
            else { let mut o: Vec<Vec<Val>> = vec![vec![]; what.len()]; for i in 0..c { let r = call_closure(n, &f, &|k| (k == "Index").then(|| Val::Fld(konst(Col::I(vec![i as i32])))), &what, &format!("l{i}"))?; for (o, v) in o.iter_mut().zip(r) { o.push(v.unwrap_or_default()); } }
                for (k, v) in o.into_iter().enumerate() { let v = match ty_of(&n.node.outputs[k].kind) { Some(t) => { let mut c = Col::zeros(t, 0); for x in &v { if let Val::Fld(f) = x { c.append(&all(f, 1)?); } else { c.append(&Col::zeros(t, 1)); } } list(c) } None => Val::List(Arc::new(List::Items(v))) }; n.out_at(k, v)?; } }
        }
        "GeometryNodeListLength" => { let l = n.list("List")?; n.out_at(0, k(l.len() as i32))?; }
        "GeometryNodeListGetItem" => { let l = n.list("List")?; match &*l { List::Col(_) => { let i = n.fld("Index")?; let ty = match &*l { List::Col(c) => c.ty(), _ => Ty::F }; let r = call(&[ty], vec![i], move |c, _| vec![match &*l { List::Col(v) => whole_turns(v.take_or_zero(&i32::get(c[0]).iter().map(|i| if (*i as i64) < v.len() as i64 { *i } else { -1 }).collect::<Vec<_>>())), _ => Col::zeros(ty, 1) }]).remove(0); n.out_at(0, r)?; } List::Items(v) => { let i = n.i32("Index")?; let kind = n.node.outputs[0].kind.clone(); let v = usize::try_from(i).ok().and_then(|i| v.get(i)).cloned().unwrap_or_default(); n.out_at(0, convert(v, &kind))?; } } }
        "GeometryNodeFilterList" => { let l = n.list("List")?; let s = n.fld("Selection")?; n.lift = None; let s = all(&s, l.len())?; let s = bool::get(&s); let ix = |on: bool| -> Vec<u32> { (0..l.len() as u32).filter(|i| s[*i as usize] == on).collect() }; n.out_at(0, taken(&l, &ix(true)))?; n.out_at(1, taken(&l, &ix(false)))?; }
        "GeometryNodeSortList" => {
            let l = n.list("List")?; let (s, g, w) = (n.fld("Selection")?, n.fld("Group ID")?, n.fld("Sort Weight")?); n.lift = None; let c = l.len(); let (s, g, w) = (all(&s, c)?, all(&g, c)?, all(&w, c)?); let (s, g, w) = (bool::get(&s), i32::get(&g), f32::get(&w));
            let slots: Vec<u32> = (0..c as u32).filter(|i| s[*i as usize]).collect(); let mut o = slots.clone(); rayon::prelude::ParallelSliceMut::par_sort_by(&mut o[..], |a, b| { let (a, b) = (*a as usize, *b as usize); g[a].cmp(&g[b]).then(w[a].total_cmp(&w[b])) }); let mut ix: Vec<u32> = (0..c as u32).collect(); for (at, from) in slots.iter().zip(&o) { ix[*at as usize] = *from; } n.out_at(0, taken(&l, &ix))?;
        }
        _ => return Ok(false),
    } Ok(true)
}
