//! The nodes, by subject. Each part answers for its node types and says whether a type is one of its own.
use crate::{field::*, run::*, value::*};
use xen_core::*;
pub mod attrs;
mod curve;
mod curve_ops;
//M mod files;
mod func;
pub mod inputs;
mod inst;
mod lists;
mod mesh;
mod mesh_ops;
mod points;
mod prims;
mod sample;
mod tex;
mod text;
mod topo;
mod volume;
mod zones;

pub fn exec(n: &mut N) -> Result<()> {
    let id = n.node.idname.as_str(); if n.node.mute && !matches!(id, "NodeGroupInput" | "NodeReroute") { return muted(n); }
    if flow(n, id)? || func::run(n, id)? || inputs::run(n, id)? || text::run(n, id)? || tex::run(n, id)? { return Ok(()); }
    // From here on lists and grids are values of their own.
    //M if attrs::run(n, id)? || prims::run(n, id)? || topo::run(n, id)? || sample::run(n, id)? || mesh::run(n, id)? || mesh_ops::run(n, id)? || inst::run(n, id)? || curve::run(n, id)? || curve_ops::run(n, id)? || points::run(n, id)? || volume::run(n, id)? || lists::run(n, id)? || zones::run(n, id)? || files::run(n, id)? { return Ok(()); }
    if attrs::run(n, id)? || prims::run(n, id)? || topo::run(n, id)? || sample::run(n, id)? || mesh::run(n, id)? || mesh_ops::run(n, id)? || inst::run(n, id)? || curve::run(n, id)? || curve_ops::run(n, id)? || points::run(n, id)? || volume::run(n, id)? || lists::run(n, id)? || zones::run(n, id)? { return Ok(()); }
    Err(XenError::unsupported(format!("the node type {id}")))
}

/// What an unlinked input stands for where that is not its value.
pub fn implicit(node: &Node, s: &Socket) -> Option<Fld> {
    if !s.hide_value { return None; }
    match (node.idname.as_str(), s.identifier.as_str()) {
        ("GeometryNodeSetCurveHandlePositions", "Position") => Some(inputs::handle(node.props.str("mode") != "RIGHT", false)), ("GeometryNodeExtrudeMesh", "Offset") => None, ("GeometryNodeSetInstanceTransform", _) => Some(attr("instance_transform", Ty::M)), ("GeometryNodeSetMeshNormal", _) => Some(inputs::normal(true)),
        (_, "Position" | "Source Position" | "Sample Position") => Some(position()), (k, "Vector") if k.starts_with("ShaderNodeTex") || k == "GeometryNodeImageTexture" => Some(position()), (_, "ID") => Some(inputs::id()), ("GeometryNodeTransferAttributes", _) => Some(inputs::id()),
        (_, "Corner Index" | "Vertex Index" | "Edge Index" | "Face Index" | "Point Index" | "Curve Index" | "Instance Index") => Some(index()), _ => None,
    }
}

/// A muted node passes on, for each output, the input nearest to it in type; a linked one goes before those in front of it.
fn muted(n: &mut N) -> Result<()> {
    let node = n.node; let plan = n.plan(); let id = node.idname.as_str(); let Some(o) = node.outputs.get(n.want) else { return Ok(()) }; let mut best: Option<(i32, bool, usize)> = None;
    let score = |a: &str, b: &str| -> i32 { if a == b { return 100; } let l: &[&str] = match b { "VALUE" => &["INT", "BOOLEAN", "RGBA", "VECTOR"], "INT" => &["BOOLEAN", "VALUE", "RGBA", "VECTOR"], "BOOLEAN" => &["INT", "VALUE", "RGBA", "VECTOR"], "VECTOR" => &["RGBA", "VALUE", "INT", "BOOLEAN", "ROTATION"], "RGBA" => &["VECTOR", "VALUE", "INT", "BOOLEAN"], "ROTATION" => &["VECTOR", "MATRIX", "VALUE"], "MATRIX" => &["ROTATION"], _ => &[] }; l.iter().position(|x| *x == a).map_or(0, |i| 50 - i as i32) };
    let switch = matches!(id, "GeometryNodeSwitch" | "GeometryNodeMenuSwitch" | "GeometryNodeIndexSwitch");
    if let Some(i) = if switch { node.inputs.iter().position(|s| s.identifier == "False" || s.identifier.starts_with("Item_")) } else { None } { best = Some((100, true, i)); }
    else if let Some(i) = node.inputs.iter().position(|s| s.identifier == o.identifier && matches!(id, "GeometryNodeRepeatOutput" | "GeometryNodeSimulationOutput" | "GeometryNodeBake") || id == "GeometryNodeCaptureAttribute" && s.identifier.replace("Value", "Attribute") == o.identifier) { best = Some((100, true, i)); }
    else if !id.starts_with("ShaderNodeTex") { for (i, s) in node.inputs.iter().enumerate() { let p = score(&s.kind, &o.kind); if p == 0 || !visible(node, i) { continue; } let l = !plan.from[n.i][i].is_empty(); if best.is_none_or(|b| p > b.0 || l && !b.1) { best = Some((p, l, i)); } } }
    let v = match best { Some((_, _, i)) => convert(n.val_at(i)?, &o.kind), None => default_of(&Socket { default: geonodes::zero(&o.kind), ..o.clone() }) }; n.out_at(n.want, v)
}
/// Whether the settings leave this input in use; the others may still carry values.
fn visible(n: &Node, i: usize) -> bool {
    let k = n.inputs[i].identifier.as_str(); match n.idname.as_str() {
        "ShaderNodeMix" => { let t = match n.props.str("data_type") { "FLOAT" => "Float", "VECTOR" => "Vector", "RGBA" => "Color", _ => "Rotation" }; if k.starts_with("Factor") { k == if t == "Vector" && n.props.str("factor_mode") == "NON_UNIFORM" { "Factor_Vector" } else { "Factor_Float" } } else { k.ends_with(t) } }
        "ShaderNodeMapRange" => (n.props.str("data_type") == "FLOAT_VECTOR") == (k.ends_with("FLOAT3") || k == "Vector"), "ShaderNodeMath" => k != "Value_002", "ShaderNodeVectorMath" => k != "Vector_002" && (k != "Scale" || n.props.str("operation") == "SCALE"), _ => true,
    }
}

/// Nodes that only direct where values go.
fn flow(n: &mut N, id: &str) -> Result<bool> {
    match id {
        "NodeReroute" => { let v = n.val_at(0)?; n.out_at(0, v)?; }
        "NodeGroupInput" => {
            let k = n.want; let fr = &n.r.frames[n.f]; let name = &n.node.outputs.get(k).ok_or_else(|| XenError::invalid("this input is missing"))?.identifier; let sock = fr.group.and_then(|g| g.inputs.iter().position(|s| &s.identifier == name)); let kind = &n.node.outputs[k].kind;
            let v = match (fr.caller, sock) { (Some((f, i)), Some(_)) => { let plan = n.r.frames[f].plan.clone(); match plan.nodes[i as usize].1.inputs.iter().position(|s| &s.identifier == name) { Some(q) => N { node: plan.nodes[i as usize].1, r: n.r, f, i: i as usize, want: 0, lift: None }.val_at(q)?, None => Val::None } } (None, Some(s)) => fr.given.get(s).cloned().unwrap_or_default(), _ => Val::None };
            n.out_at(k, convert(v, kind))?;
        }
        "GeometryNodeGroup" | "ShaderNodeGroup" => {
            let doc = n.r.host.doc(); let Some(g) = n.node.group.and_then(|g| doc.node_groups.get(g)) else { let k = &n.node.outputs[n.want].kind; let v = value_of(&PropValue::None, k); n.out_at(n.want, v)?; return Ok(true) };
            let g: &NodeGroup = g; let key = (n.f, n.i); let f = match n.r.subs.get(&key) { Some(f) => *f, None => { let path = format!("{}/{}", n.r.frames[n.f].path, n.plan().nodes[n.i].0); if path.matches('/').count() > 200 { return Err(XenError::invalid("node groups that contain themselves")); } let f = n.r.enter(&g.tree, Some(g), Some((n.f, n.i as u32)), vec![], path); n.r.subs.insert(key, f); f } };
            let Some(o) = group_output(&n.r.frames[f].plan) else { return Err(XenError::invalid(format!("node group '{}' has no Group Output", g.name))) }; let name = &n.node.outputs[n.want].identifier; let k = n.r.frames[f].plan.nodes[o as usize].1.inputs.iter().position(|s| &s.identifier == name);
            let v = match k { Some(k) => n.r.input(f, o as usize, k)?, None => Val::None }; n.out_at(n.want, v)?;
        }
        "GeometryNodeSwitch" => {
            let on = n.fld("Switch")?; let (a, b) = (n.at("False")?, n.at("True")?);
            if let (Op::Const(c), None) = (&on.op, &n.lift) { let v = n.val_at(if bool::get(c)[0] { b } else { a })?; n.out_at(0, v)?; } else { let (x, y) = (n.val_at(a)?, n.val_at(b)?); choose(n, map1(on, |b: bool| b as i32), vec![x, y])?; }
        }
        "GeometryNodeIndexSwitch" => {
            let at = n.fld("Index")?; let k: Vec<usize> = (0..n.node.inputs.len()).filter(|k| n.node.inputs[*k].identifier.starts_with("Item_")).collect();
            if let (Op::Const(c), None) = (&at.op, &n.lift) { let i = i32::get(c)[0]; let v = if i >= 0 && (i as usize) < k.len() { n.val_at(k[i as usize])? } else { value_of(&geonodes::zero(&n.node.outputs[0].kind), &n.node.outputs[0].kind) }; n.out_at(0, v)?; } else { let v = k.iter().map(|k| n.val_at(*k)).collect::<Result<Vec<_>>>()?; choose(n, at, v)?; }
        }
        "GeometryNodeMenuSwitch" => {
            let m = n.fld("Menu")?; let k: Vec<usize> = (0..n.node.inputs.len()).filter(|k| n.node.inputs[*k].identifier.starts_with("Item_")).collect(); let names: Vec<String> = k.iter().map(|k| n.node.inputs[*k].name.clone()).collect();
            if n.want > 0 { for (j, name) in names.iter().enumerate() { let name = name.clone(); let v = texts(vec![m.clone()], move |c, i| *at(<std::sync::Arc<str>>::get(c[0]), i) == *name); n.out_at(j + 1, v)?; } return Ok(true); }
            if let (Op::Const(Col::S(s)), None) = (&m.op, &n.lift) { let v = match names.iter().position(|x| **x == *s[0]) { Some(j) => n.val_at(k[j])?, None => { let z = &n.node.outputs[0].kind; value_of(&geonodes::zero(z), z) } }; n.out_at(0, v)?; }
            else { let v = k.iter().map(|k| n.val_at(*k)).collect::<Result<Vec<_>>>()?; let at_ = texts(vec![m], move |c, i| names.iter().position(|x| **x == *at(<std::sync::Arc<str>>::get(c[0]), i)).map_or(-1, |x| x as i32)); choose(n, at_, v)?; }
        }
        "NodeEnableOutput" => { let v = if n.bool("Enable")? { n.val("Value")? } else { let k = &n.node.outputs[0].kind; value_of(&geonodes::zero(k), k) }; n.out_at(0, v)?; }
        "NodeImplicitConversion" => { let v = n.val_at(0)?; n.out_at(0, v)?; }
        "NodeFrame" | "GeometryNodeViewer" => {}
        "GeometryNodeWarning" => { let on = n.bool("Show")?; if on { let m = n.text("Message")?; n.note(format!("{}: {m}", n.prop("warning_type"))); } n.out("Show", k(on))?; }
        _ => return Ok(false),
    }
    Ok(true)
}
/// The value whose number the field gives, element by element.
fn choose(n: &mut N, at_: Fld, v: Vec<Val>) -> Result<()> {
    let kind = &n.node.outputs[0].kind; let Some(ty) = ty_of(kind) else { return Err(XenError::invalid("a choice that differs between elements needs values, not geometry or datablocks")) };
    let mut args = vec![at_]; for (i, v) in v.into_iter().enumerate() { let _ = i; args.push(n.field_of(v, ty)); }
    let f = call(&[ty], args, move |c, len| { let w = width(c, len); let ix = i32::get(c[0]); let mut out = Col::zeros(ty, w); if ty == Ty::C { out = Col::C(vec![glam::Vec4::new(0.0, 0.0, 0.0, 1.0); w]); }
        for (j, s) in c[1..].iter().enumerate() { let hit: Vec<u32> = (0..w as u32).filter(|i| at(ix, *i as usize) == j as i32).collect(); if hit.is_empty() { continue; } let from = if s.len() == 1 { (*s).clone() } else { s.take(&hit) }; out.scatter(&hit, &from); } vec![out] }).remove(0); n.out_at(0, f)
}
