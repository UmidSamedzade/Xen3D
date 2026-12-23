//! RNA data paths: `pose.bones["x"].constraints["IK"].influence`, `key_blocks["a"].value`, `nodes["n"].inputs[0].default_value`, `["prop"]`.
use std::sync::LazyLock;
use xen_core::*;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Tok { Attr(String), Key(String), Index(usize) }

pub fn parse(path: &str) -> Result<Vec<Tok>> {
    let bad = |m: &str| Err(XenError::invalid(format!("data path '{path}': {m}")));
    let c: Vec<char> = path.chars().collect(); let (mut i, mut o) = (0, vec![]);
    while i < c.len() {
        if c[i] == '[' {
            i += 1;
            if let Some(&q @ ('"' | '\'')) = c.get(i) {
                let mut s = String::new(); i += 1;
                loop { match c.get(i) { None => return bad("a quoted name does not end"), Some(&x) if x == q => break, Some('\\') if i + 1 < c.len() => { i += 1; s.push(match c[i] { 'n' => '\n', 't' => '\t', x => x }); } Some(&x) => s.push(x) } i += 1; }
                i += 1; o.push(Tok::Key(s));
            } else {
                let st = i; while c.get(i).is_some_and(|x| x.is_ascii_digit()) { i += 1; }
                match c[st..i].iter().collect::<String>().parse() { Ok(n) => o.push(Tok::Index(n)), Err(_) => return bad("expected a number or a quoted name after '['") }
            }
            if c.get(i) != Some(&']') { return bad("missing ']'"); } i += 1;
        } else {
            if c[i] == '.' { if o.is_empty() { return bad("starts with '.'"); } i += 1; } else if !o.is_empty() { return bad("expected '.' or '['"); }
            let st = i; while c.get(i).is_some_and(|x| x.is_alphanumeric() || *x == '_') { i += 1; }
            if st == i { return bad("a name is missing"); } o.push(Tok::Attr(c[st..i].iter().collect()));
        }
    }
    if o.is_empty() { return bad("it is empty"); }
    // `location.x` is another way to write `location[0]`; a quaternion's first component is w.
    if let [.., Tok::Attr(of), Tok::Attr(c)] = &o[..] {
        let names: &[&str] = if matches!(of.as_str(), "rotation_quaternion" | "rotation_axis_angle") { &["wxyz"] } else { &["xyzw", "rgba"] };
        let mut l = c.chars(); if let (Some(l), None) = (l.next(), l.next()) && let Some(i) = names.iter().find_map(|n| n.find(l)) { let k = o.len() - 1; o[k] = Tok::Index(i); }
    }
    Ok(o)
}
pub fn format(t: &[Tok]) -> String {
    let mut s = String::new();
    for x in t { match x { Tok::Attr(a) => { if !s.is_empty() { s.push('.'); } s.push_str(a); } Tok::Key(k) => { s.push_str("[\""); s.push_str(&k.replace('\\', "\\\\").replace('"', "\\\"")); s.push_str("\"]"); } Tok::Index(i) => { s.push_str(&format!("[{i}]")); } } }
    s
}

static DEFAULT_BONE: LazyLock<PoseBone> = LazyLock::new(new_pose_bone);
/// A pose bone as Blender makes it: quaternion rotation, "types/PoseBone" properties.
pub fn new_pose_bone() -> PoseBone { PoseBone::default() }
/// The pose bone, or the defaults when it was never touched.
pub fn pose_bone<'a>(o: &'a Object, name: &str) -> &'a PoseBone { o.pose.get(name).unwrap_or(&DEFAULT_BONE) }
/// Reads a pose bone's property, with Blender's default where the bag has no schema.
pub fn bone_prop<'a>(p: &'a PoseBone, key: &str) -> Option<&'a PropValue> { p.props.get(key).or_else(|| schema::default_of("types/PoseBone", key)) }

pub fn mode_name(m: RotationMode) -> &'static str { match m { RotationMode::Quaternion => "QUATERNION", RotationMode::AxisAngle => "AXIS_ANGLE", RotationMode::Xyz => "XYZ", RotationMode::Xzy => "XZY", RotationMode::Yxz => "YXZ", RotationMode::Yzx => "YZX", RotationMode::Zxy => "ZXY", RotationMode::Zyx => "ZYX" } }
pub fn mode_from(s: &str) -> Option<RotationMode> { match s { "QUATERNION" => Some(RotationMode::Quaternion), "AXIS_ANGLE" => Some(RotationMode::AxisAngle), s => crate::math::euler_order(s) } }

/// One datablock that properties can be read from.
#[derive(Clone, Copy)]
pub enum Block<'a> { Object(&'a Object), Mesh(&'a Mesh), Material(&'a Material), Image(&'a Image), Light(&'a Light), Camera(&'a Camera), World(&'a World), Armature(&'a Armature), Action(&'a Action), Curve(&'a Curve), Collection(&'a Collection), NodeGroup(&'a NodeGroup), Block(&'a xen_core::Block), Scene(&'a Scene) }
pub enum BlockMut<'a> { Object(&'a mut Object), Mesh(&'a mut Mesh), Material(&'a mut Material), Image(&'a mut Image), Light(&'a mut Light), Camera(&'a mut Camera), World(&'a mut World), Armature(&'a mut Armature), Action(&'a mut Action), Curve(&'a mut Curve), Collection(&'a mut Collection), NodeGroup(&'a mut NodeGroup), Block(&'a mut xen_core::Block), Scene(&'a mut Scene) }

/// Where a path ends: a typed place in the datablock.
pub enum Slot<'a> { F(&'a f32), I(&'a u32), B(&'a bool), NotB(&'a bool), S(&'a String), V3(&'a Vec3), Q(&'a Quat), A4(&'a [f32; 4]), Mode(&'a RotationMode), M4(&'a Mat4), Id(&'a Option<Id<Object>>), Value(&'a PropValue), Bag(&'a PropBag, String), Custom(&'a CustomProps, String), StopF(&'a ColorRamp, usize), StopC(&'a ColorRamp, usize) }
pub enum SlotMut<'a> { F(&'a mut f32), I(&'a mut u32), B(&'a mut bool), NotB(&'a mut bool), S(&'a mut String), V3(&'a mut Vec3), Q(&'a mut Quat), A4(&'a mut [f32; 4]), Mode(&'a mut RotationMode), M4(&'a mut Mat4), Id(&'a mut Option<Id<Object>>), Value(&'a mut PropValue), Bag(&'a mut PropBag, String), Custom(&'a mut CustomProps, String), StopF(&'a mut ColorRamp, usize), StopC(&'a mut ColorRamp, usize) }

type Out<T> = std::result::Result<T, String>;
fn named<'t>(t: &'t [Tok], names: impl Iterator<Item = &'t str> + Clone, what: &str) -> Out<usize> {
    match t.first() {
        Some(Tok::Key(k)) => names.clone().position(|n| n == k).ok_or_else(|| format!("no {what} '{k}'{}", schema::nearest(k, names).map(|n| format!(" (did you mean '{n}'?)")).unwrap_or_default())),
        Some(Tok::Index(i)) => { let n = names.count(); if *i < n { Ok(*i) } else { Err(format!("{what} {i} of {n}")) } }
        _ => Err(format!("expected [\"name\"] or [number] for a {what}")),
    }
}
/// The settings group that a path enters, by the longest name that is there ("settings.effector_weights"), and what is left of the path.
fn group<'t, 'n>(k: &str, t: &'t [Tok], names: impl Iterator<Item = &'n String> + Clone) -> Option<(String, &'t [Tok])> {
    let mut path = k.to_string(); let mut best = None; let mut n = 1; loop { if names.clone().any(|x| *x == path) { best = Some((path.clone(), &t[n..])); } let Some(Tok::Attr(a)) = t.get(n) else { break }; path.push('.'); path.push_str(a); n += 1; } best
}
fn attr(t: &[Tok]) -> Out<&str> { match t.first() { Some(Tok::Attr(a)) => Ok(a), Some(_) => Err("expected a property name".into()), None => Err("the path ends too early".into()) } }

// The same walk for shared and exclusive references.
macro_rules! resolver { ($mod:ident, $Block:ident, $Slot:ident, $get:ident, $iter:ident, $values:ident, $bone:expr, [$($m:tt)*], [$($r:tt)*]) => {
    mod $mod {
        use super::*;
        fn end<'a>(t: &[Tok], s: $Slot<'a>) -> Out<$Slot<'a>> { if t.is_empty() { Ok(s) } else { Err(format!("nothing below '{}'", format(t))) } }
        fn custom<'a>(c: &'a $($m)* CustomProps, t: &[Tok]) -> Out<$Slot<'a>> { match t { [Tok::Key(k)] => Ok($Slot::Custom(c, k.clone())), _ => Err("nothing below a custom property".into()) } }
        fn bag<'a>(b: &'a $($m)* PropBag, t: &[Tok]) -> Out<$Slot<'a>> {
            let k = attr(t)?;
            if t.len() > 1 { return Err(format!("nothing below '{k}'")); }
            if b.values.contains_key(k) || schema::prop(&b.schema, k).is_some() { Ok($Slot::Bag(b, k.into())) } else { Err(format!("{} has no property '{k}'{}", b.schema.rsplit('/').next().unwrap_or(""), schema::suggest(&b.schema, k))) }
        }
        fn trs<'a>(x: &'a $($m)* Trs, t: &[Tok], delta: bool) -> Out<Option<$Slot<'a>>> {
            let k = attr(t)?; let k = if delta { match k.strip_prefix("delta_") { Some(k) => k, None => return Ok(None) } } else { k };
            Ok(Some(match k { "location" => $Slot::V3($($r)* x.location), "scale" => $Slot::V3($($r)* x.scale), "rotation_euler" => $Slot::V3($($r)* x.euler), "rotation_quaternion" => $Slot::Q($($r)* x.quat), "rotation_axis_angle" => $Slot::A4($($r)* x.axis_angle), "rotation_mode" => $Slot::Mode($($r)* x.mode), _ => return Ok(None) }))
        }
        fn constraint<'a>(v: &'a $($m)* [Constraint], t: &[Tok]) -> Out<$Slot<'a>> {
            let i = named(t, v.iter().map(|c| c.name.as_str()), "constraint")?; let c = $($r)* v[i]; let t = &t[1..];
            match attr(t)? {
                "influence" => end(&t[1..], $Slot::F($($r)* c.influence)), "mute" => end(&t[1..], $Slot::B($($r)* c.mute)), "enabled" => end(&t[1..], $Slot::NotB($($r)* c.mute)), "name" => end(&t[1..], $Slot::S($($r)* c.name)),
                "targets" => { let n = c.targets.len(); let Some(Tok::Index(i)) = t.get(1) else { return Err("expected targets[number]".into()) }; let Some(x) = c.targets.$get(*i) else { return Err(format!("target {i} of {n}")) };
                    match attr(&t[2..])? { "weight" => end(&t[3..], $Slot::F($($r)* x.weight)), "subtarget" => end(&t[3..], $Slot::S($($r)* x.bone)), "target" => end(&t[3..], $Slot::Id($($r)* x.object)), k => Err(format!("a constraint target has no property '{k}'")) } }
                _ => bag($($r)* c.props, t),
            }
        }
        fn modifier<'a>(v: &'a $($m)* [Modifier], t: &[Tok]) -> Out<$Slot<'a>> {
            let i = named(t, v.iter().map(|c| c.name.as_str()), "modifier")?; let c = $($r)* v[i]; let t = &t[1..];
            // Geometry-node inputs: md["Socket_2"] or md.properties.inputs.Socket_2.value
            if let Some(Tok::Key(k)) = t.first() { return end(&t[1..], $Slot::Bag($($r)* c.props, k.clone())); }
            match attr(t)? {
                "show_viewport" => end(&t[1..], $Slot::B($($r)* c.show_viewport)), "show_render" => end(&t[1..], $Slot::B($($r)* c.show_render)), "name" => end(&t[1..], $Slot::S($($r)* c.name)),
                "properties" => match &t[1..] { [Tok::Attr(i), Tok::Attr(k), Tok::Attr(v)] if i == "inputs" && v == "value" => Ok($Slot::Bag($($r)* c.props, k.clone())), _ => Err("expected properties.inputs.<socket>.value".into()) },
                k => match group(k, t, c.nested.keys()) { Some((g, t)) => bag($($r)* *c.nested.$get(&g).ok_or("")?, t), None => bag($($r)* c.props, t) },
            }
        }
        fn tree<'a>(v: &'a $($m)* NodeTree, t: &[Tok]) -> Out<$Slot<'a>> {
            let t = if matches!(t.first(), Some(Tok::Attr(a)) if a == "node_tree") { &t[1..] } else { t };
            if attr(t)? != "nodes" { return Err(format!("a node tree has no '{}'", attr(t)?)); }
            let i = named(&t[1..], v.nodes.keys().map(|k| k.as_str()), "node")?; let n = $($r)* v.nodes[i]; let t = &t[2..];
            match attr(t)? {
                w @ ("inputs" | "outputs") => {
                    let v = if w == "inputs" { $($r)* n.inputs } else { $($r)* n.outputs };
                    let i = match t.get(1) { Some(Tok::Key(k)) if !v.iter().any(|s| s.name == *k) => v.iter().position(|s| s.identifier == *k).ok_or_else(|| format!("no socket '{k}'"))?, _ => named(&t[1..], v.iter().map(|s| s.name.as_str()), "socket")? };
                    if attr(&t[2..])? != "default_value" { return Err("a socket has 'default_value'".into()); } end(&t[3..], $Slot::Value($($r)* v[i].default))
                }
                "mute" => end(&t[1..], $Slot::B($($r)* n.mute)),
                "color_ramp" => match (n.props.values.$get("color_ramp"), &t[1..]) {
                    (Some(PropValue::Ramp(r)), [Tok::Attr(e), Tok::Index(i), Tok::Attr(p)]) if e == "elements" && *i < r.stops.len() => match p.as_str() { "position" => Ok($Slot::StopF(r, *i)), "color" => Ok($Slot::StopC(r, *i)), p => Err(format!("a colour stop has no '{p}'")) },
                    _ => Err("expected color_ramp.elements[number].position or .color".into()),
                },
                _ => bag($($r)* n.props, t),
            }
        }
        /// `t` without the trailing array index.
        pub fn walk<'a>(b: $Block<'a>, t: &[Tok]) -> Out<$Slot<'a>> {
            if let Some(Tok::Key(_)) = t.first() { return custom(match b { $Block::Object(x) => $($r)* x.custom, $Block::Mesh(x) => $($r)* x.custom, $Block::Material(x) => $($r)* x.custom, $Block::Image(x) => $($r)* x.custom, $Block::Light(x) => $($r)* x.custom, $Block::Camera(x) => $($r)* x.custom, $Block::World(x) => $($r)* x.custom, $Block::Armature(x) => $($r)* x.custom, $Block::Action(x) => $($r)* x.custom, $Block::Curve(x) => $($r)* x.custom, $Block::Collection(x) => $($r)* x.custom, $Block::NodeGroup(x) => $($r)* x.custom, $Block::Scene(x) => $($r)* x.custom, $Block::Block(x) => $($r)* x.custom }, t); }
            let k = attr(t)?; let r = &t[1..];
            match b {
                $Block::Object(o) => match k {
                    "modifiers" => modifier($($r)* o.modifiers, r), "constraints" => constraint($($r)* o.constraints, r), "matrix_parent_inverse" => end(r, $Slot::M4($($r)* o.parent_inverse)), "name" => end(r, $Slot::S($($r)* o.name)),
                    "pose" => {
                        if attr(r)? != "bones" { return Err("expected pose.bones[\"name\"]".into()); }
                        let Some(Tok::Key(n)) = r.get(1) else { return Err("expected pose.bones[\"name\"]".into()) }; let t = &r[2..]; let p = ($bone)(o, n);
                        if let Some(Tok::Key(_)) = t.first() { return custom($($r)* p.custom, t); }
                        if attr(t)? == "constraints" { return constraint($($r)* p.constraints, &t[1..]); }
                        if trs($($r)* p.trs, t, false)?.is_some() { return end(&t[1..], trs($($r)* p.trs, t, false)?.ok_or("")?); }
                        bag($($r)* p.props, t)
                    }
                    _ => { if trs($($r)* o.trs, t, false)?.is_some() { return end(r, trs($($r)* o.trs, t, false)?.ok_or("")?); } if trs($($r)* o.delta, t, true)?.is_some() { return end(r, trs($($r)* o.delta, t, true)?.ok_or("")?); } if let Some((g, t)) = group(k, t, o.nested.keys()) { return bag($($r)* *o.nested.$get(&g).ok_or("")?, t); } bag($($r)* o.props, t) }
                },
                $Block::Mesh(m) => {
                    let (k, r) = if k == "shape_keys" { (attr(r)?, &r[1..]) } else { (k, r) }; let Some(s) = $($r)* m.shape_keys else { return Err("the mesh has no shape keys".into()) };
                    match k {
                        "eval_time" => end(r, $Slot::F($($r)* s.eval_time)), "use_relative" => end(r, $Slot::B($($r)* s.relative)),
                        "key_blocks" => { let i = named(r, s.keys.iter().map(|k| k.name.as_str()), "shape key")?; let x = $($r)* s.keys[i]; match attr(&r[1..])? { "value" => end(&r[2..], $Slot::F($($r)* x.value)), "mute" => end(&r[2..], $Slot::B($($r)* x.mute)), "slider_min" => end(&r[2..], $Slot::F($($r)* x.slider_min)), "slider_max" => end(&r[2..], $Slot::F($($r)* x.slider_max)), k => Err(format!("a shape key has no property '{k}'")) } }
                        k => Err(format!("a mesh has no animatable property '{k}'")),
                    }
                }
                $Block::Material(m) => if k == "nodes" || k == "node_tree" { tree($($r)* m.tree, t) } else { bag($($r)* m.props, t) },
                $Block::World(m) => if k == "nodes" || k == "node_tree" { tree($($r)* m.tree, t) } else { bag($($r)* m.props, t) },
                $Block::Light(m) => if k == "nodes" || k == "node_tree" { tree($($r)* m.tree, t) } else { bag($($r)* m.props, t) },
                $Block::NodeGroup(m) => tree($($r)* m.tree, t), $Block::Block(m) => if t.len() > 1 && ["effector_weights", "force_field_1", "force_field_2", "boids", "fluid", "display", "render"].contains(&k) { Ok($Slot::Bag($($r)* m.props, t.iter().map(|t| attr(std::slice::from_ref(t))).collect::<Out<Vec<_>>>()?.join("."))) } else { bag($($r)* m.props, t) },
                $Block::Camera(m) => if k == "dof" { bag($($r)* m.dof, r) } else { bag($($r)* m.props, t) },
                $Block::Armature(m) => if k == "bones" {
                    let i = named(r, m.bones.iter().map(|b| b.name.as_str()), "bone")?; let x = $($r)* m.bones[i]; let t = &r[1..]; if let Some(Tok::Key(_)) = t.first() { return custom($($r)* x.custom, t); }
                    match attr(t)? { "use_deform" => end(&t[1..], $Slot::B($($r)* x.use_deform)), "use_inherit_rotation" => end(&t[1..], $Slot::B($($r)* x.use_inherit_rotation)), "use_local_location" => end(&t[1..], $Slot::B($($r)* x.use_local_location)), "inherit_scale" => end(&t[1..], $Slot::S($($r)* x.inherit_scale)), "head_radius" => end(&t[1..], $Slot::F($($r)* x.head_radius)), "tail_radius" => end(&t[1..], $Slot::F($($r)* x.tail_radius)), "envelope_distance" => end(&t[1..], $Slot::F($($r)* x.envelope_distance)), _ => bag($($r)* x.props, t) }
                } else { bag($($r)* m.props, t) },
                $Block::Curve(m) => bag($($r)* m.props, t), $Block::Image(m) => bag($($r)* m.props, t),
                $Block::Collection(m) => match k { "hide_render" => end(r, $Slot::B($($r)* m.hide_render)), "hide_viewport" => end(r, $Slot::B($($r)* m.hide_viewport)), k => Err(format!("a collection has no property '{k}'")) },
                $Block::Action(_) => Err("an action has only custom properties here".into()),
                $Block::Scene(s) => {
                    if let Some((g, t)) = group(k, t, s.nested.keys()) { return bag($($r)* *s.nested.$get(&g).ok_or("")?, t); }
                    let (n, t) = match k { "render" => match r { [Tok::Attr(a), rest @ ..] if a == "bake" || a == "image_settings" => (if a == "bake" { "BakeSettings" } else { "ImageFormatSettings" }, rest), _ => ("RenderSettings", r) }, "cycles" => ("CyclesRenderSettings", r), "eevee" => ("EEVEE", r), "view_settings" => ("ColorManagedViewSettings", r), "unit_settings" => ("UnitSettings", r), "display" => ("SceneDisplay", r), _ => ("Scene", t) };
                    bag(s.settings.$get(n).ok_or("the scene has no such settings")?, t)
                }
            }
        }
    }
} }
resolver!(shared, Block, Slot, get, iter, values, |o, n: &str| pose_bone(o, n), [], [&]);
resolver!(exclusive, BlockMut, SlotMut, get_mut, iter_mut, values_mut, |o: &'a mut Object, n: &str| o.pose.entry(n.to_string()).or_insert_with(new_pose_bone), [mut], [&mut]);

/// The place a path without a trailing index leads to.
pub fn slot<'a>(b: Block<'a>, t: &[Tok]) -> std::result::Result<Slot<'a>, String> { shared::walk(b, t) }
/// The value at a path. `t` may end with an index into a vector.
pub fn read(b: Block, t: &[Tok]) -> std::result::Result<PropValue, String> {
    let (t, idx) = split(t); let f = |x: f32| PropValue::Float(x as f64); let v = |x: &[f32]| PropValue::Floats(x.iter().map(|x| *x as f64).collect());
    let r = match shared::walk(b, t)? {
        Slot::F(x) => f(*x), Slot::I(x) => PropValue::Int(*x as i64), Slot::B(x) => PropValue::Bool(*x), Slot::NotB(x) => PropValue::Bool(!*x), Slot::S(x) => PropValue::Str(x.clone()), Slot::V3(x) => v(&x.to_array()), Slot::Q(x) => v(&[x.w, x.x, x.y, x.z]), Slot::A4(x) => v(x),
        Slot::Mode(x) => PropValue::Str(mode_name(*x).into()), Slot::M4(x) => PropValue::Floats(crate::math::mat_to_rows(&x.as_dmat4())), Slot::Id(x) => x.map(|i| PropValue::Ref(DataRef::Object(i))).unwrap_or_default(), Slot::Value(x) => x.clone(),
        Slot::Bag(x, k) => x.get(&k).cloned().unwrap_or_default(), Slot::Custom(x, k) => x.get(&k).cloned().ok_or_else(|| format!("no custom property '{k}'{}", schema::nearest(&k, x.keys().map(|s| s.as_str())).map(|n| format!(" (did you mean '{n}'?)")).unwrap_or_default()))?,
        Slot::StopF(r, i) => f(r.stops[i].position), Slot::StopC(r, i) => v(&r.stops[i].color),
    };
    match (idx, r) { (None, r) => Ok(r), (Some(i), PropValue::Floats(v)) => v.get(i).map(|x| PropValue::Float(*x)).ok_or_else(|| format!("index {i} of {} values", v.len())), (Some(0), r) => Ok(r), (Some(i), _) => Err(format!("index {i} on a single value")) }
}
/// Splits off a trailing array index, unless it picks an item of a collection.
fn split(t: &[Tok]) -> (&[Tok], Option<usize>) { match t { [a @ .., Tok::Index(i)] if !a.is_empty() => (a, Some(*i)), _ => (t, None) } }

/// Writes a whole value, or one component when the path ends with an index.
pub fn write(b: BlockMut, t: &[Tok], v: &PropValue) -> std::result::Result<(), String> {
    let (t, idx) = split(t); let slot = exclusive::walk(b, t)?;
    let num = || v.as_f64().ok_or_else(|| "expected a number".to_string());
    fn comps(d: &mut [f32], idx: Option<usize>, v: &PropValue) -> std::result::Result<(), String> {
        let n = d.len();
        match (idx, v) {
            (Some(i), v) => { *d.get_mut(i).ok_or_else(|| format!("index {i} of {n} values"))? = v.as_f64().ok_or("expected a number")? as f32; }
            (None, PropValue::Floats(x)) if x.len() == n => for (a, b) in d.iter_mut().zip(x) { *a = *b as f32; },
            _ => return Err(format!("expected {n} numbers, or an index")),
        }
        Ok(())
    }
    fn value(d: &mut PropValue, idx: Option<usize>, v: &PropValue) -> std::result::Result<(), String> {
        match (idx, &mut *d) {
            (Some(i), PropValue::Floats(a)) => { let n = a.len(); *a.get_mut(i).ok_or_else(|| format!("index {i} of {n} values"))? = v.as_f64().ok_or("expected a number")?; }
            (Some(i), _) if i > 0 => return Err(format!("index {i} on a single value")),
            // A property keeps its type.
            (_, PropValue::Int(a)) if matches!(v, PropValue::Float(_) | PropValue::Bool(_)) => *a = v.as_f64().unwrap_or(0.0) as i64,
            (_, PropValue::Bool(a)) if v.as_f64().is_some() => *a = v.as_f64() != Some(0.0),
            (_, PropValue::Float(a)) if v.as_f64().is_some() => *a = v.as_f64().unwrap_or(0.0),
            _ => *d = v.clone(),
        }
        Ok(())
    }
    match slot {
        SlotMut::F(x) => *x = num()? as f32, SlotMut::I(x) => *x = num()? as u32, SlotMut::B(x) => *x = num()? != 0.0, SlotMut::NotB(x) => *x = num()? == 0.0, SlotMut::S(x) => *x = v.as_str().ok_or("expected a string")?.into(),
        SlotMut::V3(x) => { let mut a = x.to_array(); comps(&mut a, idx, v)?; *x = a.into(); } SlotMut::Q(x) => { let mut a = [x.w, x.x, x.y, x.z]; comps(&mut a, idx, v)?; *x = Quat::from_xyzw(a[1], a[2], a[3], a[0]); } SlotMut::A4(x) => comps(x, idx, v)?,
        SlotMut::Mode(x) => *x = v.as_str().and_then(mode_from).ok_or("expected a rotation mode such as 'XYZ' or 'QUATERNION'")?,
        SlotMut::M4(x) => *x = v.as_floats().and_then(crate::math::mat_from_rows).ok_or("expected 16 numbers")?.as_mat4(), SlotMut::Id(x) => *x = match v { PropValue::None => None, PropValue::Ref(DataRef::Object(i)) => Some(*i), _ => return Err("expected an object".into()) },
        SlotMut::Value(x) => value(x, idx, v)?,
        SlotMut::Custom(c, k) => match c.get_mut(&k) { Some(x) => value(x, idx, v)?, None if idx.is_none() => { c.insert(k, v.clone()); } None => return Err(format!("no custom property '{k}'")) },
        SlotMut::Bag(b, k) => {
            // Animated numbers land in enums as their position, in ints truncated, in bools as non-zero.
            let def = schema::prop(&b.schema, &k);
            if let (Some(d), Some(n), None) = (def, v.as_f64(), idx) && d.kind == "ENUM" && !d.items.is_empty() && !matches!(v, PropValue::Str(_)) { let s = d.items.get(n as usize).ok_or_else(|| format!("'{k}' has no choice {n}"))?.clone(); b.set_raw(&k, s); return Ok(()); }
            if def.is_none() || matches!(v, PropValue::Ref(_) | PropValue::None) { let mut x = b.get(&k).cloned().unwrap_or_default(); value(&mut x, idx, v)?; b.set_raw(&k, x); return Ok(()); }
            let x = match idx { Some(_) => { let mut x = b.get(&k).cloned().unwrap_or_default(); value(&mut x, idx, v)?; x } None if def.is_some_and(|d| d.kind == "BOOLEAN") => v.as_f64().map(|n| PropValue::Bool(n != 0.0)).unwrap_or_else(|| v.clone()), None => v.clone() };
            b.set(&k, x).map_err(|e| e.to_string())?;
        }
        SlotMut::StopF(r, i) => r.stops[i].position = num()? as f32, SlotMut::StopC(r, i) => comps(&mut r.stops[i].color, idx, v)?,
    }
    Ok(())
}

/// The datablock a reference names; None is the scene.
pub fn block(d: &Document, id: Option<DataRef>) -> Option<Block<'_>> {
    Some(match id {
        None | Some(DataRef::Scene) => Block::Scene(&d.scene), Some(DataRef::Object(i)) => Block::Object(d.objects.get(i)?), Some(DataRef::Mesh(i)) => Block::Mesh(d.meshes.get(i)?), Some(DataRef::Material(i)) => Block::Material(d.materials.get(i)?), Some(DataRef::Image(i)) => Block::Image(d.images.get(i)?),
        Some(DataRef::Light(i)) => Block::Light(d.lights.get(i)?), Some(DataRef::Camera(i)) => Block::Camera(d.cameras.get(i)?), Some(DataRef::World(i)) => Block::World(d.worlds.get(i)?), Some(DataRef::Armature(i)) => Block::Armature(d.armatures.get(i)?), Some(DataRef::Action(i)) => Block::Action(d.actions.get(i)?),
        Some(DataRef::Curve(i)) => Block::Curve(d.curves.get(i)?), Some(DataRef::Collection(i)) => Block::Collection(d.collections.get(i)?), Some(DataRef::NodeGroup(i)) => Block::NodeGroup(d.node_groups.get(i)?), Some(DataRef::Block(i)) => Block::Block(d.blocks.get(i)?),
    })
}
pub fn block_mut(d: &mut Document, id: Option<DataRef>) -> Option<BlockMut<'_>> {
    Some(match id {
        None | Some(DataRef::Scene) => BlockMut::Scene(&mut d.scene), Some(DataRef::Object(i)) => BlockMut::Object(d.objects.get_mut(i)?), Some(DataRef::Mesh(i)) => BlockMut::Mesh(d.mesh_mut(i)?), Some(DataRef::Material(i)) => BlockMut::Material(d.materials.get_mut(i)?), Some(DataRef::Image(i)) => BlockMut::Image(d.images.get_mut(i)?),
        Some(DataRef::Light(i)) => BlockMut::Light(d.lights.get_mut(i)?), Some(DataRef::Camera(i)) => BlockMut::Camera(d.cameras.get_mut(i)?), Some(DataRef::World(i)) => BlockMut::World(d.worlds.get_mut(i)?), Some(DataRef::Armature(i)) => BlockMut::Armature(d.armatures.get_mut(i)?), Some(DataRef::Action(i)) => BlockMut::Action(d.actions.get_mut(i)?),
        Some(DataRef::Curve(i)) => BlockMut::Curve(d.curves.get_mut(i)?), Some(DataRef::Collection(i)) => BlockMut::Collection(d.collections.get_mut(i)?), Some(DataRef::NodeGroup(i)) => BlockMut::NodeGroup(d.node_groups.get_mut(i)?), Some(DataRef::Block(i)) => BlockMut::Block(d.blocks.get_mut(i)?),
    })
}
/// `data.` on an object means its data.
pub fn data_ref(o: &Object) -> Option<DataRef> { match o.data { ObjectData::Empty => None, ObjectData::Mesh(i) => Some(DataRef::Mesh(i)), ObjectData::Curve(i) => Some(DataRef::Curve(i)), ObjectData::Light(i) => Some(DataRef::Light(i)), ObjectData::Camera(i) => Some(DataRef::Camera(i)), ObjectData::Armature(i) => Some(DataRef::Armature(i)), ObjectData::Block(i) => Some(DataRef::Block(i)) } }
fn redirect<'t>(d: &Document, id: Option<DataRef>, t: &'t [Tok]) -> (Option<DataRef>, &'t [Tok]) {
    if let (Some(DataRef::Object(i)), [Tok::Attr(a), rest @ ..]) = (id, t) && a == "data" && let Some(r) = d.objects.get(i).and_then(data_ref) { return (Some(r), rest); }
    (id, t)
}
fn fail(path: &str, m: String) -> XenError { XenError::not_found(format!("data path '{path}': {m}")) }
/// Reads `path` (which may end with an index) of a datablock; `id` None is the scene.
pub fn get(d: &Document, id: Option<DataRef>, path: &str) -> Result<PropValue> {
    let t = parse(path)?; let (id, t) = redirect(d, id, &t); let b = block(d, id).ok_or_else(|| fail(path, "its datablock was deleted".into()))?; read(b, t).map_err(|m| fail(path, m))
}
/// Writes `path` of a datablock. Numbers convert to the property's type.
pub fn set(d: &mut Document, id: Option<DataRef>, path: &str, v: &PropValue) -> Result<()> {
    let t = parse(path)?; let (id, t) = redirect(d, id, &t); let b = block_mut(d, id).ok_or_else(|| fail(path, "its datablock was deleted".into()))?; write(b, t, v).map_err(|m| fail(path, m))
}
/// Is there such a property? Errors say what is wrong with the path.
pub fn check(d: &Document, id: Option<DataRef>, path: &str) -> Result<()> { get(d, id, path).map(|_| ()) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn components_by_letter() {
        for (a, b) in [("location.x", "location[0]"), ("pose.bones[\"b\"].rotation_quaternion.w", "pose.bones[\"b\"].rotation_quaternion[0]"), ("rotation_quaternion.z", "rotation_quaternion[3]"), ("color.a", "color[3]"), ("scale.w", "scale[3]")] { assert_eq!(parse(a).unwrap(), parse(b).unwrap(), "{a}"); }
        assert_eq!(parse("x").unwrap(), vec![Tok::Attr("x".into())]);
    }
    #[test]
    fn paths_read_back_what_they_write() {
        let mut d = Document::new(); let mut m = Mesh::from_polygons("m", vec![Vec3::ZERO, Vec3::X, Vec3::Y], &[], [[0u32, 1, 2]]).unwrap();
        let key = |n: &str| ShapeKey { name: n.into(), value: 0.0, slider_min: 0.0, slider_max: 1.0, mute: false, relative_to: 0, vertex_group: String::new(), positions: m.positions.clone() }; let keys = vec![key("Basis"), key("a \"b\"")];
        m.shape_keys = Some(ShapeKeys { relative: true, eval_time: 0.0, keys, anim: Default::default() }); let me = d.add_mesh(m); let o = d.add_object("o", ObjectData::Mesh(me)); let mat = d.new_material("mat");
        let ob = d.objects.get_mut(o).unwrap(); ob.custom.insert("n".into(), PropValue::Int(3)); ob.modifiers.push(Modifier::new("Sub", "SUBSURF").unwrap());
        ob.constraints.push(Constraint { name: "Arm".into(), kind: "ARMATURE".into(), mute: false, influence: 1.0, props: PropBag::new("constraints/ARMATURE"), targets: vec![ConstraintTarget { object: None, bone: String::new(), weight: 1.0 }] });
        let (o, mat) = (Some(DataRef::Object(o)), Some(DataRef::Material(mat))); let f = PropValue::Float;
        for (id, p, v) in [(o, "location[1]", f(2.5)), (o, "rotation_quaternion[0]", f(0.5)), (o, "delta_scale[2]", f(3.0)), (o, "pose.bones[\"x.L\"].rotation_euler[2]", f(0.25)), (o, "pose.bones[\"x.L\"][\"grip\"]", f(0.75)), (o, "constraints[\"Arm\"].targets[0].weight", f(0.5)), (o, "constraints[\"Arm\"].influence", f(0.25)), (o, "modifiers[\"Sub\"].levels", PropValue::Int(4)), (o, "modifiers[\"Sub\"].show_render", PropValue::Bool(false)), (o, "hide_render", PropValue::Bool(true)),
            (o, "data.shape_keys.key_blocks[\"a \\\"b\\\"\"].value", f(0.5)), (o, "data.key_blocks[1].value", f(0.25)), (o, "[\"n\"]", PropValue::Int(7)), (mat, "nodes[\"Principled BSDF\"].inputs[\"Base Color\"].default_value[2]", f(0.125)), (mat, "node_tree.nodes[\"Principled BSDF\"].inputs[2].default_value", f(0.5)), (None, "render.resolution_x", PropValue::Int(640)), (None, "frame_end", PropValue::Int(9))] {
            set(&mut d, id, p, &v).unwrap_or_else(|e| panic!("{e}")); assert_eq!(get(&d, id, p).unwrap(), v, "{p}");
        }
        set(&mut d, o, "[\"n\"]", &f(2.9)).unwrap(); assert_eq!(get(&d, o, "[\"n\"]").unwrap(), PropValue::Int(2));
        set(&mut d, o, "hide_render", &f(0.0)).unwrap(); assert_eq!(get(&d, o, "hide_render").unwrap(), PropValue::Bool(false));
        for p in ["", ".x", "location[3]", "locaton", "pose.bones", "modifiers[\"Sob\"].levels", "[\"zz\"]", "a[", "a[\"x", "data.key_blocks[9].value", "location.w", "location.q"] { assert!(get(&d, o, p).is_err(), "{p}"); }
        assert!(get(&d, o, "modifiers[\"Sob\"].levels").unwrap_err().to_string().contains("did you mean 'Sub'"));
    }
    #[test]
    fn format_is_the_inverse_of_parse() { for p in ["pose.bones[\"a\\\\b\"].location[0]", "[\"x\"]", "a.b[3].c"] { assert_eq!(format(&parse(p).unwrap()), p); } }
}
