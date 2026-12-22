//! Width, height and channel count from the first bytes of an image file.
pub fn of(d: &[u8]) -> Option<(u32, u32, u8)> {
    let be = |p: usize| Some(u32::from_be_bytes(d.get(p..p + 4)?.try_into().ok()?)); let b16 = |p: usize| Some(u16::from_be_bytes(d.get(p..p + 2)?.try_into().ok()?) as u32);
    if d.starts_with(b"\x89PNG\r\n\x1a\n") { return Some((be(16)?, be(20)?, match d.get(25)? { 0 => 1, 4 => 2, 2 => 3, 3 => 4, _ => 4 })); }
    if d.starts_with(&[0xFF, 0xD8]) {
        let mut p = 2;
        while *d.get(p)? == 0xFF {
            let m = *d.get(p + 1)?;
            if (0xC0..=0xCF).contains(&m) && ![0xC4, 0xC8, 0xCC].contains(&m) { return Some((b16(p + 7)?, b16(p + 5)?, *d.get(p + 9)?)); }
            p += 2 + b16(p + 2)?.max(2) as usize;
        }
    }
    None
}
