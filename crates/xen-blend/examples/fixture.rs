//! fixture scrub FILE         blanks the folder names of this computer that Blender writes into a file (recent folders, its own path)
//! fixture pack FACTS OUT     facts of tools/facts.py (FACTS.json, FACTS.bin) as one compressed file for tests/blender.rs
use serde_json::{Value as J, json};
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    match a[0].as_str() {
        "scrub" => {
            let raw = std::fs::read(&a[1]).unwrap(); let mut d = if raw.starts_with(&[0x28, 0xB5, 0x2F, 0xFD]) { zstd::decode_all(&raw[..]).unwrap() } else { raw };
            // Drive paths, and account names outside them.
            let user = std::env::var("USERNAME").unwrap_or_default().into_bytes(); let mut n = 0; let mut i = 0;
            while i + 3 < d.len() {
                let drive = d[i].is_ascii_alphabetic() && d[i + 1] == b':' && (d[i + 2] == b'\\' || d[i + 2] == b'/') && (i == 0 || !d[i - 1].is_ascii_alphanumeric()) && d[i + 3].is_ascii_graphic();
                let name = !user.is_empty() && d[i..].len() >= user.len() && d[i..i + user.len()].eq_ignore_ascii_case(&user);
                if drive || name { let mut k = i; while k < d.len() && d[k] != 0 { d[k] = 0; k += 1; } n += 1; i = k; } else { i += 1; }
            }
            std::fs::write(&a[1], zstd::encode_all(&d[..], 19).unwrap()).unwrap(); println!("{n} paths blanked, {} bytes", std::fs::metadata(&a[1]).unwrap().len());
        }
        "pack" => {
            let j: J = serde_json::from_slice(&std::fs::read(format!("{}.json", a[1])).unwrap()).unwrap(); let b = std::fs::read(format!("{}.bin", a[1])).unwrap(); let mut f = j["facts"].clone(); f.as_object_mut().unwrap().remove("load_seconds");
            let arrays: serde_json::Map<String, J> = j["arrays"].as_object().unwrap().iter().map(|(k, v)| { let (o, n) = (v[0].as_u64().unwrap() as usize, v[1].as_u64().unwrap() as usize); let d = &b[o..o + n];
                (k.clone(), if v[2] == "f4" { json!({"f": d.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c) as f64).collect::<Vec<_>>()}) } else { json!({"b": d}) }) }).collect();
            std::fs::write(&a[2], zstd::encode_all(serde_json::to_vec(&json!({"facts": f, "arrays": arrays})).unwrap().as_slice(), 19).unwrap()).unwrap(); println!("{} bytes", std::fs::metadata(&a[2]).unwrap().len());
        }
        x => panic!("unknown command {x}"),
    }
}
