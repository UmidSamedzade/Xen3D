//! Exact geometry. Input points are integers of at most 40 bits (plus sign) on a grid; every constructed point is an exact rational in
//! homogeneous form together with the floor of its coordinates at 2^-20 grid units. The floors decide almost every predicate; big integers decide the rest.
//!
//! Sizes: plane normals 84 bits, offsets 126, line-plane points 168/126, three-plane points 297/254, so a 2D orientation of three points takes 850.
use crate::big::Big;
use std::cmp::Ordering;

pub const BITS: i32 = 40;
pub const SUB: u32 = 20;
pub type V3 = [i64; 3];

#[derive(Clone, Copy, Debug)]
pub struct Plane { pub n: [i128; 3], pub nf: [f64; 3], pub p0: V3 }

pub fn sub(a: V3, b: V3) -> V3 { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
pub fn crossi(a: V3, b: V3) -> [i128; 3] {
    let m = |x: i64, y: i64| x as i128 * y as i128;
    [m(a[1], b[2]) - m(a[2], b[1]), m(a[2], b[0]) - m(a[0], b[2]), m(a[0], b[1]) - m(a[1], b[0])]
}
impl Plane {
    pub fn new(a: V3, b: V3, c: V3) -> Plane { Self::from_normal(crossi(sub(b, a), sub(c, a)), a) }
    pub fn from_normal(n: [i128; 3], p0: V3) -> Plane { Plane { n, nf: n.map(|x| x as f64), p0 } }
    /// The plane through line c-d along coordinate axis k.
    pub fn along(c: V3, d: V3, k: usize) -> Plane { let mut e = [0i64; 3]; e[k] = 1; Self::from_normal(crossi(sub(d, c), e), c) }
    pub fn axis(&self) -> usize { let a = self.n.map(|x| x.unsigned_abs()); if a[0] >= a[1] && a[0] >= a[2] { 0 } else if a[1] >= a[2] { 1 } else { 2 } }
    /// Projection axes (u, v) in which counter-clockwise about the normal stays counter-clockwise.
    pub fn uv(&self) -> (usize, usize) { let k = self.axis(); let (u, v) = ((k + 1) % 3, (k + 2) % 3); if self.n[k] > 0 { (u, v) } else { (v, u) } }
    /// n . (p - p0), exact.
    pub fn eval(&self, p: V3) -> i128 { let d = sub(p, self.p0); (0..3).map(|i| self.n[i] * d[i] as i128).sum() }
    pub fn side(&self, p: V3) -> i32 {
        let d = sub(p, self.p0); let t = [self.nf[0] * d[0] as f64, self.nf[1] * d[1] as f64, self.nf[2] * d[2] as f64];
        let s = t[0] + t[1] + t[2]; let e = (t[0].abs() + t[1].abs() + t[2].abs()) * 1e-15;
        if s > e { 1 } else if s < -e { -1 } else { self.eval(p).signum() as i32 }
    }
    fn offset(&self) -> i128 { (0..3).map(|i| self.n[i] * self.p0[i] as i128).sum() }
}

/// A constructed point: floor(coordinate * 2^SUB), and what gives the exact coordinates when they are asked for.
#[derive(Clone, Debug)]
pub struct Pt { pub key: V3, /// Per axis: the floor is the coordinate itself.
    on: [bool; 3], def: Def }
#[derive(Clone, Debug)]
enum Def { /// a + d * num / den, den > 0.
    Line { a: V3, d: V3, num: i128, den: i128 }, /// x, y, z, w (w > 0), sign and magnitude.
    Hom(Box<([bool; 3], [[u64; 5]; 4])>) }

/// An unevaluated sum of two doubles, about 106 bits.
#[derive(Clone, Copy)]
struct Dd(f64, f64);
impl Dd {
    fn new(v: i128) -> Dd { let h = v as f64; Dd(h, (v - h as i128) as f64) }
    fn sum(a: f64, b: f64) -> Dd { let s = a + b; let t = s - a; Dd(s, (a - (s - t)) + (b - t)) }
    /// a * b exactly, by Dekker's splitting: a fused multiply-add is a slow library call on a baseline CPU target. Operands stay under 2^170.
    fn prod(a: f64, b: f64) -> Dd { let split = |x: f64| { let c = 134217729.0 * x; let h = c - (c - x); (h, x - h) }; let p = a * b; let ((ah, al), (bh, bl)) = (split(a), split(b)); Dd(p, ((ah * bh - p) + ah * bl + al * bh) + al * bl) }
    fn mul(self, o: Dd) -> Dd { let Dd(p, e) = Dd::prod(self.0, o.0); let e = e + (self.0 * o.1 + self.1 * o.0); let s = p + e; Dd(s, e - (s - p)) }
    fn scale(self, k: f64) -> Dd { self.mul(Dd(k, 0.0)) }
    fn sub(self, o: Dd) -> Dd { let s = Dd::sum(self.0, -o.0); let e = s.1 + (self.1 - o.1); let r = s.0 + e; Dd(r, e - (r - s.0)) }
    fn div(self, o: Dd) -> Dd { let q = self.0 / o.0; let r = self.sub(o.scale(q)); let q2 = r.0 / o.0; let r = r.sub(o.scale(q2)); let q3 = r.0 / o.0; let s = q + q2; let e = q2 - (s - q) + q3; Dd(s + e, e - ((s + e) - s)) }
}
/// floor(x * 2^SUB / w) of big integers, w > 0, and whether nothing was left over.
fn floor_key(x: &Big, w: &Big) -> (i64, bool) {
    let wf = w.to_f64(); let x = x.mul(&Big::new(1 << SUB)); let mut q = (x.to_f64() / wf) as i128; let mut r = x.sub(&Big::new(q).mul(w));
    let c = (r.to_f64() / wf) as i128; q += c; r = r.sub(&Big::new(c).mul(w));
    while r.sign() < 0 { q -= 1; r = r.add(w); }
    while r.cmp(w) != Ordering::Less { q += 1; r = r.sub(w); }
    (q.clamp(i64::MIN as i128, i64::MAX as i128) as i64, r.sign() == 0)
}
impl Pt {
    fn from_hom(mut h: [Big; 4]) -> Pt {
        if h[3].neg { h = h.map(|x| x.negated()); }
        let key: [(i64, bool); 3] = std::array::from_fn(|i| floor_key(&h[i], &h[3]));
        Pt { key: key.map(|k| k.0), on: key.map(|k| k.1), def: Def::Hom(Box::new(([h[0].neg, h[1].neg, h[2].neg], h.map(|x| { debug_assert!(x.n <= 5); [x.d[0], x.d[1], x.d[2], x.d[3], x.d[4]] })))) }
    }
    /// Line a-b with a plane it crosses.
    pub fn line_plane(a: V3, b: V3, p: &Plane) -> Pt {
        let d = sub(b, a); let flat = match p.n { [_, 0, 0] => 0, [0, _, 0] => 1, [0, 0, _] => 2, _ => 3 };
        if flat < 3 {
            // A plane across an axis, the usual case: the fraction is one of coordinates and all fits 128 bits.
            let k = flat; let (mut den, mut num) = (d[k] as i128, (p.p0[k] - a[k]) as i128); if den < 0 { den = -den; num = -num; }
            let key: [(i64, bool); 3] = std::array::from_fn(|i| if i == k { (p.p0[i] << SUB, true) } else if d[i] == 0 { (a[i] << SUB, true) } else { let x = (d[i] as i128 * num) << SUB; let q = x.div_euclid(den); ((a[i] << SUB) + q as i64, q * den == x) });
            return Pt { key: key.map(|k| k.0), on: key.map(|k| k.1), def: Def::Line { a, d, num, den } };
        }
        let mut den: i128 = (0..3).map(|i| p.n[i] * d[i] as i128).sum(); let mut num = -p.eval(a); if den < 0 { den = -den; num = -num; }
        // Common factors of two are common; without them the exact fallbacks are shorter.
        let z = (den | num).trailing_zeros(); den >>= z; num >>= z;
        let def = Def::Line { a, d, num, den }; let mut t = None;
        let key: [(i64, bool); 3] = std::array::from_fn(|i| {
            if d[i] == 0 { return (a[i] << SUB, true); }
            // Offset from a, below 2^61 in magnitude, to about 40 bits after the point.
            let o = t.get_or_insert_with(|| Dd::new(num).div(Dd::new(den))).scale(d[i] as f64 * (1u64 << SUB) as f64); let f = o.0.floor(); let r = (o.0 - f) + o.1; let g = r.floor(); let r = r - g;
            if o.0.abs() < 4e18 && r > 1e-6 && r < 1.0 - 1e-6 { return ((a[i] << SUB) + f as i64 + g as i64, false); }
            let den = Big::new(den); floor_key(&Big::new(a[i] as i128).mul(&den).add(&Big::new(d[i] as i128).mul(&Big::new(num))), &den)
        });
        Pt { key: key.map(|k| k.0), on: key.map(|k| k.1), def }
    }
    /// Equality of two points with equal keys.
    pub fn same(&self, o: &Pt) -> bool {
        if let (Def::Line { a, d, num, den }, Def::Line { a: a2, d: d2, num: n2, den: e2 }) = (&self.def, &o.def) && a == a2 && d == d2 { return (num == n2 && den == e2) || Big::new(*num).mul(&Big::new(*e2)).cmp(&Big::new(*n2).mul(&Big::new(*den))) == Ordering::Equal; }
        cmp_lex(&P::N(self), &P::N(o)) == Ordering::Equal
    }
    pub fn three_planes(p: [&Plane; 3]) -> Pt {
        let n = p.map(|p| p.n.map(Big::new)); let d = p.map(|p| Big::new(p.offset()));
        let cr = |a: &[Big; 3], b: &[Big; 3]| -> [Big; 3] { std::array::from_fn(|i| { let (j, k) = ((i + 1) % 3, (i + 2) % 3); a[j].mul(&b[k]).sub(&a[k].mul(&b[j])) }) };
        let (c23, c31, c12) = (cr(&n[1], &n[2]), cr(&n[2], &n[0]), cr(&n[0], &n[1]));
        let w = n[0][0].mul(&c23[0]).add(&n[0][1].mul(&c23[1])).add(&n[0][2].mul(&c23[2]));
        let x = |i: usize| d[0].mul(&c23[i]).add(&d[1].mul(&c31[i])).add(&d[2].mul(&c12[i]));
        Self::from_hom([x(0), x(1), x(2), w])
    }
    fn big(&self, i: usize) -> Big {
        match &self.def { Def::Line { den, .. } if i == 3 => Big::new(*den), Def::Line { a, d, num, den } => Big::new(a[i] as i128).mul(&Big::new(*den)).add(&Big::new(d[i] as i128).mul(&Big::new(*num))), Def::Hom(h) => Big::from_limbs(i < 3 && h.0[i], &h.1[i]) }
    }
}

#[derive(Clone, Copy)]
pub enum P<'a> { O(V3), N(&'a Pt) }
impl P<'_> {
    pub fn key(&self, i: usize) -> i64 { match self { P::O(p) => p[i] << SUB, P::N(p) => p.key[i] } }
    pub fn keys(&self) -> V3 { [self.key(0), self.key(1), self.key(2)] }
    fn big(&self, i: usize) -> Big { match self { P::O(p) => Big::new(if i == 3 { 1 } else { p[i] as i128 }), P::N(p) => p.big(i) } }
    fn on(&self, i: usize) -> bool { match self { P::O(_) => true, P::N(p) => p.on[i] } }
}
pub fn cmp_axis(a: &P, b: &P, i: usize) -> Ordering {
    let o = a.key(i).cmp(&b.key(i)); if o != Ordering::Equal { return o; }
    match (a.on(i), b.on(i)) { (true, true) => return Ordering::Equal, (true, false) => return Ordering::Less, (false, true) => return Ordering::Greater, _ => {} }
    a.big(i).mul(&b.big(3)).cmp(&b.big(i).mul(&a.big(3)))
}
/// Lexicographic order; along any line it is monotone.
pub fn cmp_lex(a: &P, b: &P) -> Ordering { cmp_axis(a, b, 0).then_with(|| cmp_axis(a, b, 1)).then_with(|| cmp_axis(a, b, 2)) }
/// Sign of the turn a, b, c in the projection (u, v).
pub fn orient(a: &P, b: &P, c: &P, uv: (usize, usize)) -> i32 { orient_or(a, b, c, uv, || false) }
/// The same; `line` may say cheaply that the three are certainly on one line, and is asked when they nearly are.
pub fn orient_or(a: &P, b: &P, c: &P, (u, v): (usize, usize), line: impl Fn() -> bool) -> i32 {
    let (au, av) = (a.key(u), a.key(v)); let (bu, bv, cu, cv) = (b.key(u) - au, b.key(v) - av, c.key(u) - au, c.key(v) - av);
    let d = bu as i128 * cv as i128 - bv as i128 * cu as i128;
    if [a, b, c].iter().all(|p| p.on(u) && p.on(v)) { return d.signum() as i32; }
    let e = bu.unsigned_abs() as i128 + bv.unsigned_abs() as i128 + cu.unsigned_abs() as i128 + cv.unsigned_abs() as i128 + 2;
    if d > e { return 1; } if d < -e { return -1; } if line() { return 0; }
    let h = |p: &P| [p.big(u), p.big(v), p.big(3)]; let (a, b, c) = (h(a), h(b), h(c));
    let m = |x: &[Big; 3], y: &[Big; 3], i: usize, j: usize| x[i].mul(&y[j]).sub(&x[j].mul(&y[i]));
    a[2].mul(&m(&b, &c, 0, 1)).add(&a[0].mul(&m(&b, &c, 1, 2))).sub(&a[1].mul(&m(&b, &c, 0, 2))).sign()
}
/// Sign of a0*b1 - a1*b0 for plane-normal components.
pub fn cross_sign(a0: i128, a1: i128, b0: i128, b1: i128) -> i32 {
    if (a0 == b0 && a1 == b1) || (a0 == -b0 && a1 == -b1) { return 0; }
    let (x, y) = (a0 as f64 * b1 as f64, a1 as f64 * b0 as f64); let (d, e) = (x - y, (x.abs() + y.abs()) * 1e-15);
    if d > e { 1 } else if d < -e { -1 } else { Big::new(a0).mul(&Big::new(b1)).cmp(&Big::new(a1).mul(&Big::new(b0))) as i32 }
}
pub fn dot_sign(a: [i128; 3], b: [i128; 3]) -> i32 {
    let t: [f64; 3] = std::array::from_fn(|i| a[i] as f64 * b[i] as f64); let (d, e) = (t[0] + t[1] + t[2], (t[0].abs() + t[1].abs() + t[2].abs()) * 1e-15);
    if d > e { 1 } else if d < -e { -1 } else { (0..3).fold(Big::ZERO, |s, i| s.add(&Big::new(a[i]).mul(&Big::new(b[i])))).sign() }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn points_agree_whichever_way_they_are_built() {
        let m = (1i64 << BITS) - 7; let mut s = 88172645463325252u64; let mut r = || { s ^= s << 13; s ^= s >> 7; s ^= s << 17; (s as i64) % m };
        for _ in 0..3000 {
            let mut v = || [r(), r(), r()]; let (a, b, c) = (v(), v(), v()); let (p, q) = (Plane::new(a, b, c), Plane::new(a, b, v())); let s = Plane::new(v(), v(), v());
            if [&p, &q, &s].iter().any(|p| p.n == [0; 3]) { continue; }
            // Planes p and q meet in line a-b, so both constructions give the same point.
            let x = Pt::line_plane(a, b, &s); if x.key.iter().any(|k| k.unsigned_abs() > 1 << 61) { continue; }
            let y = Pt::three_planes([&p, &s, &q]);
            assert_eq!(x.key, y.key); assert_eq!(cmp_lex(&P::N(&x), &P::N(&y)), Ordering::Equal);
            for uv in [(0, 1), (1, 2), (2, 0)] { assert_eq!(orient(&P::O(a), &P::O(b), &P::N(&y), uv), 0); }
            let k = P::N(&x); let t = Pt::line_plane(a, c, &s); if t.key.iter().all(|k| k.unsigned_abs() < 1 << 61) { assert_eq!(orient(&k, &P::N(&t), &P::O(a), p.uv()), -orient(&P::N(&t), &k, &P::O(a), p.uv())); }
        }
    }
}
