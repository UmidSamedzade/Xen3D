//! Argument parsing and the error type every command returns.
use std::collections::VecDeque;
use xen_core::XenError;

/// What went wrong and the exit code it gets: 1 problems found, 2 wrong usage, 3 the job failed.
#[derive(Debug)]
pub struct Fail { pub code: i32, pub msg: String }
pub type Res<T = ()> = Result<T, Fail>;
impl Fail {
    pub fn usage(m: impl Into<String>) -> Self { Self { code: 2, msg: m.into() } }
    pub fn job(m: impl Into<String>) -> Self { Self { code: 3, msg: m.into() } }
}
impl From<XenError> for Fail { fn from(e: XenError) -> Self { Self::job(e.to_string()) } }
impl From<std::io::Error> for Fail { fn from(e: std::io::Error) -> Self { Self::job(e.to_string()) } }

/// Options may come anywhere; each command takes the ones it knows, then `finish` rejects the rest.
pub struct Args { items: VecDeque<String>, pub rest: Vec<String>, command: &'static str }
impl Args {
    pub fn new(command: &'static str, args: Vec<String>) -> Self {
        let mut items = VecDeque::from(args);
        let rest = match items.iter().position(|a| a == "--") { Some(i) => { let mut r = items.split_off(i); r.pop_front(); r.into() } None => vec![] };
        Self { items, rest, command }
    }
    fn position(&self, names: &[&str]) -> Option<(usize, Option<String>)> {
        self.items.iter().enumerate().find_map(|(i, a)| names.iter().find_map(|n| {
            if a == n { Some((i, None)) } else { a.strip_prefix(n).and_then(|r| r.strip_prefix('=')).map(|v| (i, Some(v.to_string()))) }
        }))
    }
    pub fn flag(&mut self, name: &str) -> bool {
        match self.position(&[name]) { Some((i, None)) => { self.items.remove(i); true } _ => false }
    }
    pub fn value(&mut self, name: &str) -> Res<Option<String>> {
        let Some((i, inline)) = self.position(&[name]) else { return Ok(None) };
        self.items.remove(i);
        match inline {
            Some(v) => Ok(Some(v)),
            None => self.items.remove(i).map(Some).ok_or_else(|| Fail::usage(format!("{name} needs a value; see `xen {} --help`", self.command))),
        }
    }
    /// Every value of an option that may be repeated.
    pub fn values(&mut self, name: &str) -> Res<Vec<String>> { let mut l = vec![]; while let Some(v) = self.value(name)? { l.push(v); } Ok(l) }
    pub fn parsed<T: std::str::FromStr>(&mut self, name: &str) -> Res<Option<T>> {
        match self.value(name)? {
            None => Ok(None),
            Some(v) => v.parse().map(Some).map_err(|_| Fail::usage(format!("{name} '{v}' is not a valid number"))),
        }
    }
    /// The remaining positionals; unknown options are an error, with the nearest known one named by --help.
    pub fn finish(self) -> Res<Vec<String>> {
        if let Some(bad) = self.items.iter().find(|a| a.starts_with('-') && a.len() > 1) {
            return Err(Fail::usage(format!("`xen {}` has no option '{bad}'; run `xen {} --help`", self.command, self.command)));
        }
        Ok(self.items.into())
    }
}

/// "1600x1152" or "1600" (then the height is 72 % of it).
pub fn size(s: &str) -> Res<(u32, u32)> {
    let bad = || Fail::usage(format!("size '{s}' is not WIDTH or WIDTHxHEIGHT, e.g. 1600x1152"));
    let (w, h) = match s.split_once(['x', 'X']) {
        Some((w, h)) => (w.parse().map_err(|_| bad())?, h.parse().map_err(|_| bad())?),
        None => { let w: u32 = s.parse().map_err(|_| bad())?; (w, (w as u64 * 18 / 25) as u32) }
    };
    if w == 0 || h == 0 || w > 16384 || h > 16384 { return Err(bad()); }
    Ok((w, h))
}
