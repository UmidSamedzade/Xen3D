//! Light linking: which objects a lamp or glowing object lights, and which throw its shadows.
use std::{collections::{BTreeSet, HashMap, HashSet}, sync::Arc};
use xen_core::*;

type Set = Arc<BTreeSet<Id<Object>>>;
/// The members that a collection includes; when all it holds are excluded, everything else.
fn members(doc: &Document, c: Id<Collection>) -> Set {
    let (mut yes, mut no) = (BTreeSet::new(), HashSet::new()); let mut todo = vec![(c, true)]; let mut seen = HashSet::new();
    while let Some((c, keep)) = todo.pop() {
        if !seen.insert((c, keep)) { continue; } let Some(g) = doc.collections.get(c) else { continue }; let out: Vec<String> = g.custom.get("_xen:link_exclude").and_then(|v| v.as_str()).and_then(|v| serde_json::from_str(v).ok()).unwrap_or_default();
        for o in &g.objects { if keep && !doc.objects.get(*o).is_some_and(|x| out.contains(&x.name)) { yes.insert(*o); } else { no.insert(*o); } } for d in &g.children { todo.push((*d, keep && !doc.collections.get(*d).is_some_and(|x| out.contains(&x.name)))); }
    }
    Arc::new(if yes.is_empty() && !no.is_empty() { doc.objects.ids().into_iter().filter(|o| !no.contains(o)).collect() } else { yes.into_iter().filter(|o| !no.contains(o)).collect() })
}
/// Fills in `More::receivers` and `More::blockers`.
pub fn fill(s: &mut EvalScene) {
    let doc = s.doc.clone(); let mut made: HashMap<Id<Collection>, Set> = HashMap::new();
    let mut set = |o: Id<Object>, k: &str| -> Option<Set> { let Some(PropValue::Ref(DataRef::Collection(c))) = doc.objects.get(o)?.props.get(k) else { return None }; doc.collections.get(*c)?; Some(made.entry(*c).or_insert_with(|| members(&doc, *c)).clone()) };
    for (o, m) in s.instances.iter_mut().map(|i| (i.object, &mut i.more)).chain(s.lights.iter_mut().map(|l| (l.object, &mut l.more))) { m.receivers = set(o, "light_linking.receiver_collection"); m.blockers = set(o, "light_linking.blocker_collection"); }
}
