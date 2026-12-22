//! Numbers behind `xen_data`; layout in wgsl/tables.wgsl, computed by examples/tables.rs.
const LEN: usize = crate::generated::TABLE_LEN as usize;
static BYTES: &[u8; LEN * 4] = include_bytes!("tables.bin");
static TABLES: [f32; LEN] = {
    let mut t = [0.0; LEN]; let mut i = 0;
    while i < LEN { t[i] = f32::from_le_bytes([BYTES[i * 4], BYTES[i * 4 + 1], BYTES[i * 4 + 2], BYTES[i * 4 + 3]]); i += 1; }
    t
};
/// Out of range reads give 0, as robust buffer access does on the GPU.
#[inline(always)]
pub fn data(i: u32) -> f32 { TABLES.get(i as usize).copied().unwrap_or(0.0) }
pub fn all() -> &'static [f32] { &TABLES }
