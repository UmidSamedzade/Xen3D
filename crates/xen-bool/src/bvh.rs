//! Bounding-box trees over triangle subsets, and the dual traversal that finds candidate pairs.
use rayon::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bb { pub lo: [f32; 3], pub hi: [f32; 3] }
impl Bb {
    pub const EMPTY: Bb = Bb { lo: [f32::INFINITY; 3], hi: [f32::NEG_INFINITY; 3] };
    #[inline] pub fn grow(&mut self, o: &Bb) { for i in 0..3 { self.lo[i] = self.lo[i].min(o.lo[i]); self.hi[i] = self.hi[i].max(o.hi[i]); } }
    #[inline] pub fn hit(&self, o: &Bb) -> bool { self.lo[0] <= o.hi[0] && o.lo[0] <= self.hi[0] && self.lo[1] <= o.hi[1] && o.lo[1] <= self.hi[1] && self.lo[2] <= o.hi[2] && o.lo[2] <= self.hi[2] }
}
#[derive(Clone, Copy)]
struct Node { bb: Bb, /// Leaf: first item; else the index of the right child (the left one follows its parent).
    at: u32, /// 0: inner node.
    count: u32 }
pub struct Bvh { nodes: Vec<Node>, items: Vec<(Bb, u32)> }
const LEAF: usize = 4;

impl Bvh {
    /// Items along a Morton curve, halved again and again: far cheaper than choosing splits, and meshes are coherent enough for it.
    pub fn new(items: Vec<(Bb, u32)>) -> Bvh {
        if items.is_empty() { return Bvh { nodes: vec![], items }; }
        let mut c = Bb::EMPTY; let mid = |b: &Bb| -> [f32; 3] { std::array::from_fn(|i| b.lo[i] + b.hi[i]) }; for (b, _) in &items { let m = mid(b); c.grow(&Bb { lo: m, hi: m }); }
        let e = (0..3).map(|i| c.hi[i] - c.lo[i]).fold(0.0f32, f32::max); let k = if e > 0.0 && e.is_finite() { 1023.0 / e } else { 0.0 };
        let spread = |x: f32| { let mut x = x as u64 & 1023; x = (x | x << 16) & 0x30000ff; x = (x | x << 8) & 0x300f00f; x = (x | x << 4) & 0x30c30c3; (x | x << 2) & 0x9249249 };
        let mut key: Vec<u64> = items.iter().enumerate().map(|(i, (b, _))| { let m = mid(b); let s = |a: usize| spread((m[a] - c.lo[a]) * k); (s(0) << 2 | s(1) << 1 | s(2)) << 32 | i as u64 }).collect();
        if key.len() < 512 { key.sort_unstable(); } else {
            let mut tmp = vec![0u64; key.len()];
            for sh in [32, 42, 52] { let mut n = [0u32; 1025]; for x in &key { n[(x >> sh & 1023) as usize + 1] += 1; } for i in 0..1024 { n[i + 1] += n[i]; } for &x in &key { let d = &mut n[(x >> sh & 1023) as usize]; tmp[*d as usize] = x; *d += 1; } std::mem::swap(&mut key, &mut tmp); }
        }
        let items: Vec<(Bb, u32)> = key.iter().map(|&k| items[k as u32 as usize]).collect();
        fn size(n: usize) -> usize { if n <= LEAF { 1 } else { 1 + size(n / 2) + size(n - n / 2) } }
        fn build(it: &[(Bb, u32)], base: u32, out: &mut [Node], first: u32) -> Bb {
            if it.len() <= LEAF { let mut bb = Bb::EMPTY; for (b, _) in it { bb.grow(b); } out[0] = Node { bb, at: base, count: it.len() as u32 }; return bb; }
            let m = it.len() / 2; let ls = size(m); let (head, rest) = out.split_at_mut(1); let (l, r) = rest.split_at_mut(ls); let right = first + 1 + ls as u32;
            let go = |l: &mut [Node], r: &mut [Node]| if it.len() > 8192 { rayon::join(|| build(&it[..m], base, l, first + 1), || build(&it[m..], base + m as u32, r, right)) } else { (build(&it[..m], base, l, first + 1), build(&it[m..], base + m as u32, r, right)) };
            let (mut bb, b) = go(l, r); bb.grow(&b); head[0] = Node { bb, at: right, count: 0 }; bb
        }
        let mut nodes = vec![Node { bb: Bb::EMPTY, at: 0, count: 0 }; size(items.len())]; build(&items, 0, &mut nodes, 0); Bvh { nodes, items }
    }
    /// Pairs (item of self, item of o) whose boxes meet, in an order that does not depend on the threads.
    pub fn pairs(&self, o: &Bvh, out: &mut Vec<(u32, u32)>) {
        if self.nodes.is_empty() || o.nodes.is_empty() { return; }
        // Open the top levels first, then share the subtrees out.
        let mut front = vec![(0u32, 0u32)];
        if self.items.len() + o.items.len() > 4096 {
            while front.len() < 256 { let mut nx = Vec::with_capacity(front.len() * 2); let mut opened = false; for &(a, b) in &front { opened |= self.open(o, a, b, &mut |x, y| nx.push((x, y))); } front = nx; if !opened { break; } }
            let parts: Vec<Vec<(u32, u32)>> = front.par_iter().map(|&(a, b)| { let mut v = vec![]; self.walk(o, a, b, &mut v); v }).collect();
            for p in parts { out.extend(p); }
        } else { self.walk(o, 0, 0, out); }
    }
    /// Replaces a node pair by its meeting children; false (and the pair itself) when both are leaves.
    fn open(&self, o: &Bvh, a: u32, b: u32, f: &mut impl FnMut(u32, u32)) -> bool {
        let (x, y) = (&self.nodes[a as usize], &o.nodes[b as usize]); if !x.bb.hit(&y.bb) { return true; }
        let size = |b: &Bb| (0..3).map(|i| b.hi[i] - b.lo[i]).fold(0.0, f32::max);
        if x.count > 0 && y.count > 0 { f(a, b); return false; }
        if y.count > 0 || (x.count == 0 && size(&x.bb) >= size(&y.bb)) { for c in [a + 1, x.at] { if self.nodes[c as usize].bb.hit(&y.bb) { f(c, b); } } } else { for c in [b + 1, y.at] { if o.nodes[c as usize].bb.hit(&x.bb) { f(a, c); } } }
        true
    }
    fn walk(&self, o: &Bvh, a: u32, b: u32, out: &mut Vec<(u32, u32)>) {
        let mut st = vec![(a, b)];
        while let Some((a, b)) = st.pop() {
            let (x, y) = (&self.nodes[a as usize], &o.nodes[b as usize]);
            if x.count > 0 && y.count > 0 {
                for i in &self.items[x.at as usize..(x.at + x.count) as usize] { if i.0.hit(&y.bb) { for j in &o.items[y.at as usize..(y.at + y.count) as usize] { if i.0.hit(&j.0) { out.push((i.1, j.1)); } } } }
            } else { self.open(o, a, b, &mut |x, y| st.push((x, y))); }
        }
    }
    /// Pairs within one tree, each once.
    pub fn self_pairs(&self, out: &mut Vec<(u32, u32)>) {
        if self.nodes.is_empty() { return; }
        let mut inner = vec![]; let mut st = vec![0u32];
        while let Some(n) = st.pop() { let x = &self.nodes[n as usize]; inner.push(n); if x.count == 0 { st.push(n + 1); st.push(x.at); } }
        let parts: Vec<Vec<(u32, u32)>> = inner.par_iter().with_min_len(64).map(|&n| {
            let x = &self.nodes[n as usize]; let mut v = vec![];
            if x.count == 0 { if self.nodes[n as usize + 1].bb.hit(&self.nodes[x.at as usize].bb) { self.walk(self, n + 1, x.at, &mut v); } }
            else { let l = &self.items[x.at as usize..(x.at + x.count) as usize]; for (k, i) in l.iter().enumerate() { for j in &l[k + 1..] { if i.0.hit(&j.0) { v.push((i.1, j.1)); } } } }
            v
        }).collect();
        for p in parts { out.extend(p); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_the_same_pairs_as_brute_force() {
        let mut s = 7u32; let mut r = move || { s = s.wrapping_mul(1664525).wrapping_add(1013904223); (s >> 8) as f32 / (1 << 24) as f32 };
        let mut set = |n: usize| -> Vec<(Bb, u32)> { (0..n as u32).map(|i| { let lo = [r(), r(), r()]; (Bb { lo, hi: std::array::from_fn(|k| lo[k] + r() * 0.05) }, i) }).collect() };
        let (a, b) = (set(3000), set(2500));
        let mut want: Vec<_> = a.iter().flat_map(|x| b.iter().filter(|y| x.0.hit(&y.0)).map(|y| (x.1, y.1))).collect(); want.sort();
        let (ta, tb) = (Bvh::new(a.clone()), Bvh::new(b)); let mut got = vec![]; ta.pairs(&tb, &mut got); got.sort(); assert_eq!(got, want);
        let mut want: Vec<_> = a.iter().enumerate().flat_map(|(i, x)| a[i + 1..].iter().filter(|y| x.0.hit(&y.0)).map(|y| (x.1, y.1))).collect(); want.sort();
        let mut got = vec![]; ta.self_pairs(&mut got); let mut got: Vec<_> = got.into_iter().map(|(a, b)| (a.min(b), a.max(b))).collect(); got.sort(); assert_eq!(got, want);
    }
}
