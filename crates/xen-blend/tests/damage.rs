//! Damaged and hostile files: always an error or a document, never a panic, a hang or unbounded memory.
use std::panic::{AssertUnwindSafe, catch_unwind};
use xen_blend::{document, file::BlendFile, load_bytes};

fn plain() -> Vec<u8> { zstd::decode_all(&include_bytes!("fixtures/scene.blend.bin")[..]).unwrap() }
struct Rng(u64);
impl Rng { fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 } }
fn survives(d: Vec<u8>, what: String) -> bool { catch_unwind(AssertUnwindSafe(|| load_bytes(d).is_ok())).unwrap_or_else(|_| panic!("panicked on {what}")) }

#[test]
fn cut_files_are_errors() {
    let (packed, d) = (include_bytes!("fixtures/scene.blend.bin").to_vec(), plain());
    for i in 0..60 { assert!(!survives(packed[..packed.len() * i / 60].to_vec(), format!("compressed, cut at {i}/60"))); assert!(!survives(d[..d.len() * i / 60].to_vec(), format!("cut at {i}/60"))); }
    for bytes in [&b""[..], b"BLENDER", b"BLENDER17-01v0502", b"BLENDER-v306", b"BLENDER_v279ENDB", b"BLENDER-V400ENDB", b"PNG and more bytes"] { assert!(!survives(bytes.to_vec(), format!("{bytes:?}"))); }
}

#[test]
fn changed_bytes_do_not_panic() {
    let d = plain(); let mut r = Rng(0x9E37_79B9_7F4A_7C15); let t = std::time::Instant::now(); let mut n = 0;
    // Block headers and small structs first: changes there reach the most code.
    let f = BlendFile::parse(d.clone()).unwrap(); let small: Vec<_> = f.blocks.iter().filter(|b| &b.code != b"DNA1" && b.len > 0).map(|b| (b.offset - 32, 32 + b.len.min(1500))).collect(); let dna = f.blocks.iter().find(|b| &b.code == b"DNA1").map(|b| (b.offset, b.len)).unwrap();
    while t.elapsed().as_secs() < 25 {
        let mut x = d.clone(); let seed = r.next();
        for _ in 0..1 + seed % 40 { let (o, l) = if r.next().is_multiple_of(50) { dna } else { small[r.next() as usize % small.len()] }; let p = o + r.next() as usize % l; match r.next() % 4 { 0 => x[p] = 0xFF, 1 => x[p] = 0, 2 => x[p] ^= 1 << (r.next() % 8), _ => x[p] = r.next() as u8 } }
        survives(x, format!("seed {seed}")); n += 1;
    }
    eprintln!("{n} damaged files"); assert!(n > 50, "only {n} files tried");
}

/// Points `field` of the datablock `name` at the datablock `to`.
fn point(f: &mut BlendFile, name: &str, field: &str, to: &str) {
    let find = |f: &BlendFile, n: &str| (0..f.blocks.len() as u32).find(|&i| f.blocks[i as usize].code[2..] == [0, 0] && f.view(i).unwrap().str("id.name") == n).unwrap();
    let (a, b) = (find(f, name), find(f, to)); let old = f.blocks[b as usize].old; let o = f.blocks[a as usize].offset + f.structs[f.blocks[a as usize].sdna as usize].field(field).unwrap().offset; f.data[o..o + 8].copy_from_slice(&old.to_le_bytes());
}
#[test]
fn loops_are_errors() {
    let mut f = BlendFile::parse(plain()).unwrap(); point(&mut f, "OBEmpty", "parent", "OBTarget"); point(&mut f, "OBTarget", "parent", "OBEmpty"); let e = document(&f).unwrap_err().to_string(); assert!(e.contains("loop"), "{e}");
    // A list whose last item leads back to the first.
    let mut f = BlendFile::parse(plain()).unwrap(); let s = f.struct_named("bNode").unwrap(); let next = f.structs[s as usize].field("next").unwrap().offset;
    let nodes: Vec<_> = f.blocks.iter().filter(|b| b.sdna == s).map(|b| (b.owner, b.old, b.offset)).collect(); let (a, b) = (nodes[0], *nodes.iter().rfind(|n| n.0 == nodes[0].0).unwrap()); f.data[b.2 + next..b.2 + next + 8].copy_from_slice(&a.1.to_le_bytes());
    let e = document(&f).unwrap_err().to_string(); assert!(e.contains("loops"), "{e}");
}
#[test]
fn small_files_cannot_ask_for_much_memory() {
    // 40 GB of zeros in a few kilobytes, and a mesh that claims two billion vertices.
    let mut z = zstd::stream::write::Encoder::new(vec![], 3).unwrap(); let zeros = vec![0u8; 1 << 20]; use std::io::Write; z.write_all(b"BLENDER17-01v0502").unwrap(); for _ in 0..3000 { z.write_all(&zeros).unwrap(); }
    let bomb = z.finish().unwrap(); assert!(bomb.len() < 1 << 20); let e = load_bytes(bomb).unwrap_err().to_string(); assert!(e.contains("unpacks to more than"), "{e}");
    let mut f = BlendFile::parse(plain()).unwrap(); let s = f.struct_named("Mesh").unwrap(); let o = f.structs[s as usize].field("totvert").unwrap().offset; let at: Vec<_> = f.blocks.iter().filter(|b| b.sdna == s).map(|b| b.offset + o).collect(); for a in at { f.data[a..a + 4].copy_from_slice(&i32::MAX.to_le_bytes()); }
    assert!(document(&f).is_err());
}
