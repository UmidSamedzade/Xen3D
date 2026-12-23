//! Layers written by OpenUSD (tools/usd_layer.py).
use xen_files::usd::{self, Layer, binary, text};
fn data(n: &str) -> Vec<u8> { std::fs::read(format!("{}/tests/data/{n}", env!("CARGO_MANIFEST_DIR"))).unwrap() }
fn lines(l: &Layer) -> Vec<String> { let mut v: Vec<_> = text::write(l).lines().filter(|l| !l.contains(" half")).map(String::from).collect(); v.sort(); v } // The text form sorts its properties.
#[test]
fn both_forms_hold_the_same() {
    let (a, b) = (usd::read(&data("k.usda")).unwrap(), usd::read(&data("k.usdc")).unwrap()); let w = lines(&a);
    for l in [&b, &usd::read(&binary::write(&a)).unwrap(), &usd::read(&binary::write(&b)).unwrap(), &usd::read(text::write(&b).as_bytes()).unwrap()] { let g = lines(l); for (x, y) in g.iter().zip(&w) { assert_eq!(x, y); } assert_eq!(g.len(), w.len()); }
    assert!(w.len() > 150);
}
/// What OpenUSD writes is what we write, but for blank space and half floats, which it rounds to six digits.
#[test]
fn the_text_is_openusds() {
    let t = String::from_utf8(data("k.usda")).unwrap().replace('\r', ""); let l = |s: &str| s.lines().filter(|l| !l.contains(" half")).map(|l| l.replace(' ', "")).collect::<String>().replace(",]", "]").replace(";)", ")"); let (a, b) = (l(&text::write(&usd::read(t.as_bytes()).unwrap())), l(&t));
    let i = a.bytes().zip(b.bytes()).position(|x| x.0 != x.1).unwrap_or(a.len().min(b.len())); assert_eq!(a[i..].chars().take(80).collect::<String>(), b[i..].chars().take(80).collect::<String>());
}
#[test]
fn damage_is_an_error() {
    for n in ["k.usda", "k.usdc"] {
        let d = data(n); let mut x = 77u64; for i in (0..d.len()).step_by(d.len() / 300) { let _ = usd::read(&d[..i]); let mut e = d.clone(); for _ in 0..4 { x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); let p = (x >> 33) as usize % e.len(); e[p] = (x >> 20) as u8; } let _ = usd::read(&e); }
    }
    assert!(usd::read(&data("k.usdc")[..2000]).is_err());
}
