//! LZ4 blocks, from the public description of the format (lz4.org, lz4_Block_format).
use xen_core::{Result, XenError};

fn bad() -> XenError { XenError::invalid("damaged LZ4 data") }
/// `size` bytes at most.
pub fn unpack(d: &[u8], size: usize) -> Result<Vec<u8>> {
    let mut o: Vec<u8> = Vec::with_capacity(size); let mut p = 0;
    let long = |p: &mut usize, n: usize| -> Result<usize> { let mut n = n; if n == 15 { loop { let b = *d.get(*p).ok_or_else(bad)?; *p += 1; n += b as usize; if b != 255 { break; } } } Ok(n) };
    while p < d.len() {
        let t = d[p]; p += 1; let n = long(&mut p, (t >> 4) as usize)?; let e = p.checked_add(n).filter(|e| *e <= d.len() && o.len() + n <= size).ok_or_else(bad)?; o.extend_from_slice(&d[p..e]); p = e;
        if p == d.len() { break; }
        let back = u16::from_le_bytes([d[p], *d.get(p + 1).ok_or_else(bad)?]) as usize; p += 2; let n = long(&mut p, (t & 15) as usize)? + 4;
        if back == 0 || back > o.len() || o.len() + n > size { return Err(bad()); }
        let from = o.len() - back; if back >= n { o.extend_from_within(from..from + n); } else { for i in from..from + n { let b = o[i]; o.push(b); } }
    }
    Ok(o)
}
pub fn pack(d: &[u8]) -> Vec<u8> {
    let mut o = Vec::with_capacity(d.len() / 2 + 16); let mut table = vec![0u32; 1 << 14]; let at = |i: usize| u32::from_le_bytes([d[i], d[i + 1], d[i + 2], d[i + 3]]); let hash = |v: u32| (v.wrapping_mul(2654435761) >> 18) as usize;
    let long = |o: &mut Vec<u8>, mut n: usize| if n >= 15 { n -= 15; while n >= 255 { o.push(255); n -= 255; } o.push(n as u8); };
    let (mut start, mut i, mut miss) = (0, 0, 0usize); let limit = d.len().saturating_sub(12); // The last match starts 12 bytes before the end at the latest and leaves 5 bytes.
    while i < limit {
        let v = at(i); let h = hash(v); let c = table[h] as usize; table[h] = i as u32 + 1;
        if c == 0 || i + 1 - c > 65535 || at(c - 1) != v { miss += 1; i += 1 + (miss >> 6); continue; }
        let mut c = c - 1; while i > start && c > 0 && d[i - 1] == d[c - 1] { i -= 1; c -= 1; }
        let mut n = 4; while i + n < d.len() - 5 && d[i + n] == d[c + n] { n += 1; }
        let lit = i - start; o.push(((lit.min(15) << 4) | (n - 4).min(15)) as u8); long(&mut o, lit); o.extend_from_slice(&d[start..i]); o.extend_from_slice(&((i - c) as u16).to_le_bytes()); long(&mut o, n - 4);
        i += n; start = i; miss = 0;
    }
    let lit = d.len() - start; o.push((lit.min(15) << 4) as u8); long(&mut o, lit); o.extend_from_slice(&d[start..]); o
}

#[cfg(test)]
mod tests {
    #[test]
    fn what_is_packed_is_unpacked() {
        for n in [0usize, 1, 5, 12, 13, 14, 100, 70000, 400000] {
            for kind in 0..3 { let d: Vec<u8> = (0..n).map(|i| match kind { 0 => 7, 1 => (i * i % 251) as u8, _ => ((i as u32).wrapping_mul(2654435761) >> 24) as u8 }).collect(); let p = super::pack(&d); assert_eq!(super::unpack(&p, n).unwrap(), d, "{n} {kind}"); if kind == 0 && n > 1000 { assert!(p.len() < n / 100); } }
        }
        // From the format's description: a run made by an overlapping match.
        assert_eq!(super::unpack(&[0x12, b'a', 1, 0, 0x10, b'b'], 100).unwrap(), b"aaaaaaab"); assert!(super::unpack(&[0x12, b'a', 2, 0], 100).is_err()); assert!(super::unpack(&[0xF0, 255], 100).is_err());
    }
}
