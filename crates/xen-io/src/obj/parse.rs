//! Parallel line parser: the file is cut at line ends into pieces that are parsed independently, then stitched.
use rayon::prelude::*;
use xen_core::{Result, Vec3, XenError};

#[derive(Debug)]
pub(super) enum Event<'a> { Object(&'a [u8]), Group(&'a [u8]), Material(&'a [u8]), Smooth(u32), Library(&'a [u8]) }

#[derive(Clone, Copy)]
pub(super) struct Face { pub start: u32, pub len: u32, /// Elements seen in this piece before the face, for negative indices.
    pub before: [u32; 3] }

#[derive(Default)]
pub(super) struct Piece<'a> {
    pub v: Vec<Vec3>,
    /// (local vertex, encoded sRGB colour) from "v x y z r g b".
    pub colors: Vec<(u32, [f32; 3])>,
    pub vt: Vec<[f32; 2]>,
    pub vn: Vec<Vec3>,
    /// Raw (v, vt, vn) as written: 1-based, negative relative, 0 absent.
    pub corners: Vec<[i32; 3]>,
    pub faces: Vec<Face>,
    /// Polyline segments as raw vertex numbers, with the local vertex count before them.
    pub lines: Vec<(i32, i32, u32)>,
    /// (faces before, line segments before, event)
    pub events: Vec<(u32, u32, Event<'a>)>,
    pub line_count: usize,
}

pub(crate) fn trim(mut s: &[u8]) -> &[u8] {
    while let [b' ' | b'\t' | b'\r', rest @ ..] = s { s = rest; }
    while let [rest @ .., b' ' | b'\t' | b'\r'] = s { s = rest; }
    s
}
pub(crate) struct Words<'a>(pub &'a [u8]);
impl<'a> Iterator for Words<'a> {
    type Item = &'a [u8];
    #[inline]
    fn next(&mut self) -> Option<&'a [u8]> {
        let s = self.0;
        let a = s.iter().position(|&c| !matches!(c, b' ' | b'\t' | b'\r'))?;
        let b = s[a..].iter().position(|&c| matches!(c, b' ' | b'\t' | b'\r')).map_or(s.len(), |i| a + i);
        self.0 = &s[b..];
        Some(&s[a..b])
    }
}
pub(crate) fn number(w: &[u8]) -> Option<f32> {
    let v: f32 = std::str::from_utf8(w).ok()?.parse().ok()?;
    // Non-finite values would poison every later computation.
    Some(if v.is_finite() { v } else { 0.0 })
}
fn index(w: &[u8]) -> Option<i32> {
    let (neg, d) = match w.first() { Some(b'-') => (true, &w[1..]), _ => (false, w) };
    if d.is_empty() { return None; }
    let mut n: i32 = 0;
    for &c in d { if !c.is_ascii_digit() { return None; } n = n.checked_mul(10)?.checked_add((c - b'0') as i32)?; }
    Some(if neg { -n } else { n })
}

/// Errors carry the line number within the piece.
fn parse_piece(data: &[u8]) -> Result<Piece<'_>, (usize, String)> {
    let mut p = Piece::default();
    let mut pos = 0;
    let mut joined: Vec<u8>;
    while pos < data.len() {
        let end = memchr::memchr(b'\n', &data[pos..]).map_or(data.len(), |i| pos + i);
        let mut line = trim(&data[pos..end]);
        pos = end + 1;
        p.line_count += 1;
        let at = p.line_count;
        // A trailing backslash continues the statement on the next line (only used by face and line lists).
        if line.last() == Some(&b'\\') {
            joined = line[..line.len() - 1].to_vec();
            while pos < data.len() {
                let end = memchr::memchr(b'\n', &data[pos..]).map_or(data.len(), |i| pos + i);
                let next = trim(&data[pos..end]);
                pos = end + 1;
                p.line_count += 1;
                joined.push(b' ');
                if next.last() == Some(&b'\\') { joined.extend_from_slice(&next[..next.len() - 1]); } else { joined.extend_from_slice(next); break; }
            }
            if let Some(rest) = joined.strip_prefix(b"f ") { face(&mut p, rest).map_err(|e| (at, e))?; }
            else if let Some(rest) = joined.strip_prefix(b"l ") { polyline(&mut p, rest).map_err(|e| (at, e))?; }
            else { return Err((at, "line continuation is only supported for faces and lines".into())); }
            continue;
        }
        if line.is_empty() || line[0] == b'#' { continue; }
        if line.starts_with(b"\xef\xbb\xbf") { line = &line[3..]; }
        let mut words = Words(line);
        let Some(key) = words.next() else { continue };
        let rest = words.0;
        match key {
            b"v" => {
                let mut f = [0.0f32; 7];
                let mut n = 0;
                for w in Words(rest).take(7) { f[n] = std::str::from_utf8(w).ok().and_then(|x| x.parse().ok()).filter(|x: &f32| n > 2 || x.is_finite()).ok_or_else(|| (at, format!("'{}' is not a finite number", String::from_utf8_lossy(w))))?; if !f[n].is_finite() { f[n] = 0.0; } n += 1; }
                if n < 3 { return Err((at, "a vertex needs 3 coordinates".into())); }
                if n >= 6 { p.colors.push((p.v.len() as u32, [f[3], f[4], f[5]])); }
                p.v.push(Vec3::new(f[0], f[1], f[2]));
            }
            b"vn" => {
                let mut w = Words(rest);
                let mut f = [0.0f32; 3];
                for x in &mut f { *x = w.next().and_then(number).ok_or_else(|| (at, "a normal needs 3 numbers".to_string()))?; }
                p.vn.push(Vec3::from_array(f));
            }
            b"vt" => {
                let mut w = Words(rest);
                let u = w.next().and_then(number).ok_or_else(|| (at, "a texture coordinate needs a number".to_string()))?;
                let v = match w.next() { Some(w) => number(w).ok_or_else(|| (at, "bad texture coordinate".to_string()))?, None => 0.0 };
                p.vt.push([u, v]);
            }
            b"f" => face(&mut p, rest).map_err(|e| (at, e))?,
            b"l" => polyline(&mut p, rest).map_err(|e| (at, e))?,
            b"o" | b"g" | b"usemtl" | b"s" | b"mtllib" => {
                let rest = trim(rest);
                let e = match key {
                    b"o" => Event::Object(rest), b"g" => Event::Group(rest), b"usemtl" => Event::Material(rest), b"mtllib" => Event::Library(rest),
                    _ => Event::Smooth(if rest == b"off" { 0 } else { index(Words(rest).next().unwrap_or(b"1")).unwrap_or(1).unsigned_abs() }),
                };
                p.events.push((p.faces.len() as u32, p.lines.len() as u32, e));
            }
            b"cstype" | b"curv" | b"curv2" | b"surf" => return Err((at, format!("OBJ free-form curves and surfaces ('{}') are not supported by Xen3D", String::from_utf8_lossy(key)))),
            _ => {}
        }
    }
    Ok(p)
}

fn face(p: &mut Piece<'_>, rest: &[u8]) -> std::result::Result<(), String> {
    let start = p.corners.len() as u32;
    for w in Words(rest) {
        let mut c = [0i32; 3];
        for (k, part) in w.split(|&b| b == b'/').enumerate() {
            if k > 2 { return Err(format!("bad face corner '{}'", String::from_utf8_lossy(w))); }
            if part.is_empty() && k > 0 { continue; }
            c[k] = index(part).filter(|&i| i != 0).ok_or_else(|| format!("bad face index '{}'", String::from_utf8_lossy(w)))?;
        }
        p.corners.push(c);
    }
    let len = p.corners.len() as u32 - start;
    if len == 0 { return Err("a face without vertices".into()); }
    p.faces.push(Face { start, len, before: [p.v.len() as u32, p.vt.len() as u32, p.vn.len() as u32] });
    Ok(())
}

fn polyline(p: &mut Piece<'_>, rest: &[u8]) -> std::result::Result<(), String> {
    let mut prev = None;
    for w in Words(rest) {
        let i = w.split(|&b| b == b'/').next().and_then(index).filter(|&i| i != 0).ok_or_else(|| format!("bad line index '{}'", String::from_utf8_lossy(w)))?;
        if let Some(a) = prev { p.lines.push((a, i, p.v.len() as u32)); }
        prev = Some(i);
    }
    Ok(())
}

pub(super) fn parse(data: &[u8]) -> Result<Vec<Piece<'_>>> {
    let want = (data.len() / (256 * 1024)).clamp(1, rayon::current_num_threads() * 4);
    let mut cuts = vec![0];
    for i in 1..want {
        let mut at = data.len() * i / want;
        // Cut after a line end that does not continue the statement.
        loop {
            match memchr::memchr(b'\n', &data[at..]) {
                Some(n) => { at += n + 1; if trim(&data[..at - 1]).last() != Some(&b'\\') { break; } }
                None => { at = data.len(); break; }
            }
        }
        if at > *cuts.last().unwrap_or(&0) { cuts.push(at); }
    }
    cuts.push(data.len());
    let pieces: Vec<_> = cuts.par_windows(2).map(|w| parse_piece(&data[w[0]..w[1]])).collect();
    let mut out = Vec::with_capacity(pieces.len());
    let mut lines = 0;
    for p in pieces {
        match p {
            Ok(p) => { lines += p.line_count; out.push(p); }
            Err((at, msg)) => return Err(XenError::invalid(format!("line {}: {msg}", lines + at))),
        }
    }
    Ok(out)
}
