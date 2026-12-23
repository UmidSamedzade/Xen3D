//! What an Alembic file holds: abccat IN.abc
fn main() -> Result<(), Box<dyn std::error::Error>> { let f = xen_files::abc::ogawa::read(std::fs::read(std::env::args().nth(1).ok_or("abccat IN.abc")?)?)?; print!("{}", xen_files::abc::ogawa::describe(&f)); Ok(()) }
