//! The latest evaluations, for callers that ask again although nothing changed: told by the pools' stamps, without copying the document.
use crate::{world::Frame, EvalOptions};
use std::{collections::BTreeMap, path::PathBuf, sync::{Arc, Mutex, MutexGuard}};
use xen_anim::Report;
use xen_core::*;

/// Everything an evaluation reads.
#[derive(PartialEq)]
pub struct Print { stamps: [u64; 13], frame: u32, render: bool, lenient: bool, sims: u64, scene: Scene, filepath: Option<PathBuf>, shapes: BTreeMap<Id<Arc<Mesh>>, ShapeValues>, held: xen_core::Held }
struct Kept { print: Print, frame: Frame, scene: Option<(EvalScene, Report)> }
/// Newest last. Two, so that looking at the render's version and the viewport's in turns costs nothing either.
static KEPT: Mutex<Vec<Kept>> = Mutex::new(vec![]);
const MOST: usize = 2;
fn kept() -> MutexGuard<'static, Vec<Kept>> { KEPT.lock().unwrap_or_else(|e| e.into_inner()) }
fn stamps(d: &Document) -> [u64; 13] { [d.objects.stamp(), d.meshes.stamp(), d.materials.stamp(), d.images.stamp(), d.lights.stamp(), d.cameras.stamp(), d.worlds.stamp(), d.armatures.stamp(), d.actions.stamp(), d.curves.stamp(), d.collections.stamp(), d.node_groups.stamp(), d.blocks.stamp()] }
fn find(k: &[Kept], d: &Document, o: &EvalOptions, lenient: bool) -> Option<usize> {
    let s = stamps(d); k.iter().position(|k| { let p = &k.print; p.stamps == s && p.frame == o.frame.to_bits() && p.render == o.render && p.lenient == lenient && p.sims == d.sims.stamp() && p.scene == d.scene && p.filepath == d.filepath && p.shapes == d.animated_shapes && p.held == d.held })
}
pub fn frame(d: &Document, o: &EvalOptions, lenient: bool) -> Option<Frame> { let k = kept(); find(&k, d, o, lenient).map(|i| k[i].frame.clone()) }
pub fn put_frame(d: &Document, o: &EvalOptions, lenient: bool, frame: &Frame) {
    let print = Print { stamps: stamps(d), frame: o.frame.to_bits(), render: o.render, lenient, sims: d.sims.stamp(), scene: d.scene.clone(), filepath: d.filepath.clone(), shapes: d.animated_shapes.clone(), held: d.held.clone() };
    let mut old = vec![]; let mut k = kept(); if let Some(i) = find(&k, d, o, lenient) { old.push(k.remove(i)); } while k.len() >= MOST { old.push(k.remove(0)); } k.push(Kept { print, frame: frame.clone(), scene: None }); drop(k); // `old` goes after the lock
}
pub fn scene(d: &Document, o: &EvalOptions, lenient: bool) -> Option<(EvalScene, Report)> { let k = kept(); find(&k, d, o, lenient).and_then(|i| k[i].scene.clone()) }
pub fn put_scene(d: &Document, o: &EvalOptions, lenient: bool, r: &(EvalScene, Report)) { let mut k = kept(); if let Some(i) = find(&k, d, o, lenient) { k[i].scene = Some(r.clone()); } }
pub fn clear() { let old = std::mem::take(&mut *kept()); drop(old); }
