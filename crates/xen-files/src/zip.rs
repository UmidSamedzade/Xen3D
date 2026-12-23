//! Zip archives: stored and deflated members, which is all that .usdz and .3mf use.
use rayon::prelude::*;
use std::io::Read;
use xen_core::{Result, XenError};

fn bad(m: &str) -> XenError { XenError::invalid(format!("damaged zip archive: {m}")) }
pub fn read(d: &[u8]) -> Result<Vec<(String, Vec<u8>)>> {
    let u16 = |p: usize| d.get(p..p + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize).ok_or_else(|| bad("it ends too early")); let u32 = |p: usize| d.get(p..p + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize).ok_or_else(|| bad("it ends too early"));
    let end = (d.len().saturating_sub(65557)..d.len().saturating_sub(21)).rev().find(|p| d[*p..].starts_with(b"PK\x05\x06")).ok_or_else(|| bad("it has no directory"))?;
    let (n, mut p) = (u16(end + 10)?, u32(end + 16)?); let mut o = vec![]; let mut room: u64 = 8 << 30;
    for _ in 0..n {
        if u32(p)? != 0x0201_4B50 { return Err(bad("its directory is broken")); } let (how, size, full, name, extra, note, at) = (u16(p + 10)?, u32(p + 20)?, u32(p + 24)?, u16(p + 28)?, u16(p + 30)?, u16(p + 32)?, u32(p + 42)?);
        let title = String::from_utf8_lossy(d.get(p + 46..p + 46 + name).ok_or_else(|| bad("it ends too early"))?).into_owned(); p += 46 + name + extra + note; if title.ends_with('/') { continue; }
        if size == u32::MAX as usize || full == u32::MAX as usize { return Err(XenError::unsupported("zip archives with members over 4 GB")); }
        let from = at + 30 + u16(at + 26)? + u16(at + 28)?; let raw = d.get(from..from.saturating_add(size)).ok_or_else(|| bad("a member lies outside it"))?; room = room.checked_sub(full as u64).ok_or_else(|| bad("it unpacks to more than 8 GB"))?;
        let v = match how { 0 => raw.to_vec(), 8 => { let mut v = Vec::with_capacity(full.min(raw.len() * 1032)); flate2::read::DeflateDecoder::new(raw).take(full as u64 + 1).read_to_end(&mut v).map_err(|e| bad(&e.to_string()))?; if v.len() != full { return Err(bad("a member has the wrong size")); } v } h => return Err(XenError::unsupported(format!("zip compression method {h}"))) };
        o.push((title, v));
    }
    Ok(o)
}
/// Pieces are packed side by side, each ending on a whole byte, and the last closes the stream.
fn deflate(d: &[u8]) -> Vec<u8> {
    use flate2::{Compress, Compression, FlushCompress, Status}; const PIECE: usize = 1 << 20; let n = d.len().div_ceil(PIECE).max(1);
    (0..n).into_par_iter().flat_map_iter(|i| { let x = &d[(i * PIECE).min(d.len())..((i + 1) * PIECE).min(d.len())]; let how = if i + 1 == n { FlushCompress::Finish } else { FlushCompress::Sync }; let mut c = Compress::new(Compression::default(), false); let mut o = Vec::with_capacity(x.len() / 2 + 1024); loop { let at = c.total_in() as usize; let s = c.compress_vec(&x[at..], &mut o, how); if matches!(s, Ok(Status::StreamEnd)) || i + 1 < n && c.total_in() as usize == x.len() && o.len() < o.capacity() { break; } o.reserve(o.capacity().max(4096)); } o }).collect()
}
/// `align`: where the bytes of each member start (.usdz asks for 64), which goes with storing them as they are.
pub fn write(files: &[(String, Vec<u8>)], align: usize) -> Result<Vec<u8>> {
    let (mut o, mut dir): (Vec<u8>, Vec<u8>) = (vec![], vec![]);
    for (name, d) in files {
        let mut c = flate2::Crc::new(); c.update(d); let packed = if align > 1 { None } else { Some(deflate(d)).filter(|p| p.len() < d.len()) }; let how: u16 = if packed.is_some() { 8 } else { 0 }; let body = packed.as_ref().unwrap_or(d); let at = o.len();
        let (Ok(size), Ok(full), Ok(place)) = (u32::try_from(body.len()), u32::try_from(d.len()), u32::try_from(at)) else { return Err(XenError::unsupported("zip archives over 4 GB")) };
        // Padding lies in an extra field, whose own head takes four bytes.
        let start = at + 30 + name.len(); let mut pad = if align > 1 { (align - start % align) % align } else { 0 }; if pad > 0 && pad < 4 { pad += align; }
        let common = |v: &mut Vec<u8>, extra: usize| { v.extend(20u16.to_le_bytes()); v.extend(0u16.to_le_bytes()); v.extend(how.to_le_bytes()); v.extend(0u16.to_le_bytes()); v.extend(0x21u16.to_le_bytes()); v.extend(c.sum().to_le_bytes()); v.extend(size.to_le_bytes()); v.extend(full.to_le_bytes()); v.extend((name.len() as u16).to_le_bytes()); v.extend((extra as u16).to_le_bytes()); };
        o.extend(b"PK\x03\x04"); common(&mut o, pad); o.extend(name.as_bytes()); if pad > 0 { o.extend(0x1986u16.to_le_bytes()); o.extend((pad as u16 - 4).to_le_bytes()); o.resize(o.len() + pad - 4, 0); } o.extend(body);
        dir.extend(b"PK\x01\x02"); dir.extend(20u16.to_le_bytes()); common(&mut dir, 0); dir.extend([0; 10]); dir.extend(place.to_le_bytes()); dir.extend(name.as_bytes());
    }
    let at = u32::try_from(o.len()).map_err(|_| XenError::unsupported("zip archives over 4 GB"))?; let n = files.len() as u16; o.extend(&dir); o.extend(b"PK\x05\x06\0\0\0\0"); o.extend(n.to_le_bytes()); o.extend(n.to_le_bytes()); o.extend((dir.len() as u32).to_le_bytes()); o.extend(at.to_le_bytes()); o.extend([0, 0]); Ok(o)
}

#[cfg(test)]
mod tests {
    #[test]
    fn members_come_back() {
        let f = vec![("a.usdc".to_string(), vec![1u8; 100]), ("tex/b.png".into(), (0..200u8).collect()), ("c".into(), vec![]), ("long".into(), (0..5_000_001u32).map(|i| (i.wrapping_mul(2654435761) >> 28) as u8).collect())];
        for align in [1, 64] { let z = super::write(&f, align).unwrap(); assert_eq!(super::read(&z).unwrap(), f); if align == 64 { let i = z.windows(100).position(|w| w == [1u8; 100]).unwrap(); assert_eq!(i % 64, 0); } assert!(super::read(&z[..z.len() / 2]).is_err()); }
    }
}
