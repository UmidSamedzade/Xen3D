//! Fixed-capacity big integers for the exact fallbacks. The widest value needed is about 850 bits (see `geom`).
use std::cmp::Ordering;

pub const LIMBS: usize = 14;

#[derive(Clone, Copy)]
pub struct Big { pub neg: bool, pub n: u8, pub d: [u64; LIMBS] }

impl Big {
    pub const ZERO: Big = Big { neg: false, n: 0, d: [0; LIMBS] };
    pub fn new(v: i128) -> Big {
        let u = v.unsigned_abs(); let mut r = Big::ZERO; r.neg = v < 0; r.d[0] = u as u64; r.d[1] = (u >> 64) as u64;
        r.n = if r.d[1] != 0 { 2 } else { (r.d[0] != 0) as u8 }; r
    }
    pub fn from_limbs(neg: bool, l: &[u64]) -> Big { let mut r = Big::ZERO; r.d[..l.len()].copy_from_slice(l); r.n = l.len() as u8; r.neg = neg; r.trim(); r }
    fn trim(&mut self) { while self.n > 0 && self.d[self.n as usize - 1] == 0 { self.n -= 1; } if self.n == 0 { self.neg = false; } }
    pub fn sign(&self) -> i32 { if self.n == 0 { 0 } else if self.neg { -1 } else { 1 } }
    pub fn negated(mut self) -> Big { if self.n > 0 { self.neg = !self.neg; } self }
    pub fn mul(&self, o: &Big) -> Big {
        let (a, b) = (self.n as usize, o.n as usize); if a == 0 || b == 0 { return Big::ZERO; }
        debug_assert!(a + b <= LIMBS + 1, "big integer overflow");
        let mut r = Big::ZERO;
        for i in 0..a {
            let mut c = 0u128;
            for j in 0..b { if i + j >= LIMBS { break; } let t = self.d[i] as u128 * o.d[j] as u128 + r.d[i + j] as u128 + c; r.d[i + j] = t as u64; c = t >> 64; }
            if i + b < LIMBS { r.d[i + b] = c as u64; }
        }
        r.n = (a + b).min(LIMBS) as u8; r.neg = self.neg != o.neg; r.trim(); r
    }
    fn cmp_abs(&self, o: &Big) -> Ordering {
        if self.n != o.n { return self.n.cmp(&o.n); }
        for i in (0..self.n as usize).rev() { if self.d[i] != o.d[i] { return self.d[i].cmp(&o.d[i]); } }
        Ordering::Equal
    }
    pub fn add(&self, o: &Big) -> Big {
        if o.n == 0 { return *self; } if self.n == 0 { return *o; }
        if self.neg == o.neg {
            let m = self.n.max(o.n) as usize; let mut r = Big::ZERO; let mut c = false;
            for i in 0..m { let (x, c1) = self.d[i].overflowing_add(o.d[i]); let (x, c2) = x.overflowing_add(c as u64); r.d[i] = x; c = c1 | c2; }
            r.n = m as u8; if c { debug_assert!(m < LIMBS, "big integer overflow"); if m < LIMBS { r.d[m] = 1; r.n += 1; } }
            r.neg = self.neg; return r;
        }
        let (a, b) = match self.cmp_abs(o) { Ordering::Equal => return Big::ZERO, Ordering::Greater => (self, o), Ordering::Less => (o, self) };
        let mut r = Big::ZERO; let mut c = false;
        for i in 0..a.n as usize { let (x, c1) = a.d[i].overflowing_sub(b.d[i]); let (x, c2) = x.overflowing_sub(c as u64); r.d[i] = x; c = c1 | c2; }
        r.n = a.n; r.neg = a.neg; r.trim(); r
    }
    pub fn sub(&self, o: &Big) -> Big { self.add(&o.negated()) }
    pub fn cmp(&self, o: &Big) -> Ordering {
        match self.sign().cmp(&o.sign()) { Ordering::Equal => if self.neg { o.cmp_abs(self) } else { self.cmp_abs(o) }, x => x }
    }
    pub fn to_f64(self) -> f64 {
        let mut v = 0.0f64; let n = self.n as usize;
        for i in (n.saturating_sub(3)..n).rev() { v = v * 18446744073709551616.0 + self.d[i] as f64; }
        for _ in 0..n.saturating_sub(3) { v *= 18446744073709551616.0; }
        if self.neg { -v } else { v }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matches_i128() {
        let mut s = 0x1234_5678_9abc_def1u64; let mut r = || { s ^= s << 13; s ^= s >> 7; s ^= s << 17; s };
        for _ in 0..20000 {
            let (a, b) = ((r() as i64 >> (r() % 60)) as i128, (r() as i64 >> (r() % 60)) as i128); let (x, y) = (Big::new(a), Big::new(b));
            assert_eq!(x.mul(&y).cmp(&Big::new(a * b)), Ordering::Equal); assert_eq!(x.add(&y).cmp(&Big::new(a + b)), Ordering::Equal);
            assert_eq!(x.sub(&y).cmp(&Big::new(a - b)), Ordering::Equal); assert_eq!(x.cmp(&y), a.cmp(&b));
            // (a + b)^2 * c == (a^2 + 2ab + b^2) * c across many limbs
            let c = Big::new((r() as i128) << 60 | r() as i128); let q = x.add(&y); let c3 = c.mul(&c).mul(&c);
            let l = q.mul(&q).mul(&c3); let rr = x.mul(&x).add(&x.mul(&y).mul(&Big::new(2))).add(&y.mul(&y)).mul(&c3);
            assert_eq!(l.cmp(&rr), Ordering::Equal); let e = q.to_f64().powi(2) * c.to_f64().powi(3); assert!((l.to_f64() - e).abs() <= e.abs() * 1e-12);
        }
    }
}
