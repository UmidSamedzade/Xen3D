//! Node-tree construction shared by the importers.
use std::{collections::HashMap, path::Path};
use xen_core::{CustomProps, DataRef, Document, Id, Image, NodeTree, PropBag, PropValue, Result};

/// Adds a node at a position and returns its name.
pub(crate) fn node(t: &mut NodeTree, idname: &str, location: [f32; 2]) -> Result<String> {
    let n = t.add(idname, None)?;
    if let Some(x) = t.nodes.get_mut(&n) { x.location = location; }
    Ok(n)
}
pub(crate) fn set_input(t: &mut NodeTree, node: &str, key: &str, v: impl Into<PropValue>) -> Result<()> {
    match t.nodes.get_mut(node) { Some(n) => n.set_input(key, v), None => Err(xen_core::XenError::not_found(format!("node '{node}'"))) }
}
pub(crate) fn set_prop(t: &mut NodeTree, node: &str, key: &str, v: impl Into<PropValue>) {
    if let Some(n) = t.nodes.get_mut(node) { n.props.set_raw(key, v); }
}
/// An image referenced by a file, shared by path and not decoded until needed.
pub(crate) fn image_reference(doc: &mut Document, seen: &mut HashMap<String, Id<Image>>, path: &Path) -> Id<Image> {
    let key = path.to_string_lossy().into_owned();
    if let Some(&id) = seen.get(&key) { return id; }
    if let Some(id) = doc.images.iter().find(|i| i.1.filepath == key).map(|i| i.0) { seen.insert(key, id); return id; }
    let file = path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "image".into());
    let name = xen_core::unique_name(&file, |s| doc.images.iter().any(|i| i.1.name == s));
    let id = doc.images.insert(Image { name, filepath: key.clone(), source: "FILE".into(), width: 0, height: 0, colorspace: "sRGB".into(), alpha_mode: "STRAIGHT".into(), file_channels: 4, pixels: None, packed: None, props: PropBag::new("types/Image"), custom: CustomProps::new() });
    seen.insert(key, id);
    id
}
pub(crate) fn image_value(id: Id<Image>) -> PropValue { PropValue::Ref(DataRef::Image(id)) }
