//! XML as a tree, names without their prefixes.
use quick_xml::events::{BytesStart, Event};
use xen_core::{Result, XenError};

#[derive(Clone, Debug, Default)]
pub struct El { pub tag: String, pub attrs: Vec<(String, String)>, pub kids: Vec<El>, pub text: String }
impl El { pub fn get(&self, k: &str) -> Option<&str> { self.attrs.iter().find(|a| a.0 == k).map(|a| a.1.as_str()) } pub fn all<'a>(&'a self, tag: &'a str) -> impl Iterator<Item = &'a El> { self.kids.iter().filter(move |k| k.tag == tag) } pub fn child(&self, tag: &str) -> Option<&El> { self.kids.iter().find(|k| k.tag == tag) } }
fn bad(e: impl std::fmt::Display) -> XenError { XenError::invalid(format!("damaged XML: {e}")) }
fn el(e: &BytesStart) -> Result<El> { let name = |b: &[u8]| String::from_utf8_lossy(b).into_owned(); let mut attrs = vec![]; for a in e.attributes() { let a = a.map_err(bad)?; let raw = String::from_utf8_lossy(&a.value); attrs.push((name(a.key.local_name().as_ref()), quick_xml::escape::unescape(&raw).map(|s| s.into_owned()).unwrap_or_else(|_| raw.into_owned()))); } Ok(El { tag: name(e.local_name().as_ref()), attrs, ..Default::default() }) }
pub fn parse(d: &[u8]) -> Result<El> {
    let mut r = quick_xml::Reader::from_reader(d); r.config_mut().check_end_names = true; let mut stack = vec![El::default()];
    loop { match r.read_event().map_err(bad)? {
        Event::Start(e) => { if stack.len() > 500 { return Err(bad("nested too deeply")); } stack.push(el(&e)?); } Event::Empty(e) => { let x = el(&e)?; if let Some(t) = stack.last_mut() { t.kids.push(x); } }
        Event::End(_) => { let x = stack.pop().ok_or_else(|| bad("an end without a start"))?; stack.last_mut().ok_or_else(|| bad("an end without a start"))?.kids.push(x); } Event::Text(t) => { let s = String::from_utf8_lossy(&t).into_owned(); if let Some(x) = stack.last_mut() { x.text.push_str(&s); } } Event::CData(t) => { let s = String::from_utf8_lossy(&t).into_owned(); if let Some(x) = stack.last_mut() { x.text.push_str(&s); } }
        Event::Eof => break, _ => {} } }
    if stack.len() != 1 { return Err(bad("it ends too early")); } stack.pop().and_then(|mut t| if t.kids.is_empty() { None } else { Some(t.kids.swap_remove(0)) }).ok_or_else(|| bad("it is empty"))
}
