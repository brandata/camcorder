//! cargo run --release -p camcore --example check -- <library> [backup]
use camcore::{backup, check, library::Library, Cancel, Event};
use std::path::PathBuf;

fn main() -> camcore::Result<()> {
    let mut args = std::env::args().skip(1).map(PathBuf::from);
    let lib = Library::open(&args.next().expect("library folder"))?;
    let bak = args.next();
    if let Some(b) = &bak {
        let t = std::time::Instant::now();
        println!("backup status: {:?} ({:?})", backup::status(&lib, b)?, t.elapsed());
    }
    let t = std::time::Instant::now();
    let r = check::check(&lib, bak.as_deref(), &|e| {
        if let Event::Warning { message } | Event::Stage { name: message, .. } = e {
            println!("  {message}")
        }
    }, &Cancel::new())?;
    println!("{r:#?}\nin {:?}", t.elapsed());
    Ok(())
}
