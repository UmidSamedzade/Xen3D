// Where each table starts in xen_data. src/tables.rs embeds the numbers; examples/tables.rs computes them.
const T_CIE: u32 = 0u;
const T_GGX_E: u32 = 243u;
const T_GGX_EAVG: u32 = 1267u;
const T_GLASS_E: u32 = 1299u;
const T_GLASS_EAVG: u32 = 5395u;
const T_INV_E: u32 = 5651u;
const T_INV_EAVG: u32 = 9747u;
const T_IOR_S: u32 = 10003u;
const T_SCHLICK_S: u32 = 14099u;
const T_SHEEN: u32 = 18195u;
const T_FILM: u32 = 21267u;
const TABLE_LEN: u32 = 24339u;
