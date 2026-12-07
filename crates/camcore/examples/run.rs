//! End-to-end run without the UI: `cargo run --example run -- <card> <library> [backup]`.
use camcore::{backup, convert, formats, import, join, library::Library, stamp, Cancel, Event};
use std::path::PathBuf;

fn main() -> camcore::Result<()> {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let (card, root) = (&args[0], &args[1]);
    let fonts = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/fonts");
    let lib = Library::open(root)?;
    let tools = camcore::ffmpeg::Tools::locate()?;
    let last = std::sync::Mutex::new(String::new());
    let report = |e: Event| {
        let line = match &e {
            Event::Stage { name, total } => format!("== {name} ({total})"),
            Event::Progress { fraction, .. } => format!("   {:>3.0}%", fraction * 100.0),
            Event::Warning { message } => format!("!! {message}"),
            Event::Log { message } => message.clone(),
        };
        let mut l = last.lock().unwrap();
        if *l != line { println!("{line}"); *l = line; }
    };
    let cancel = Cancel::new();

    for c in formats::scan_all(card).iter().take(3) {
        println!("{} {} {:?}", c.video.display(), c.recorded_at, c.time_source);
    }
    let opts = import::ImportOptions::default();
    let summary = import::scan(&lib, card, &opts)?;
    println!("card: {} clips, {} new", summary.total, summary.new_clips);
    let imported = import::import(&lib, &summary.clips_to_import, &opts, &report, &cancel)?;
    println!("imported {} failed {:?}", imported.imported.len(), imported.failed);

    let style = stamp::find("camcorder");
    let t = std::time::Instant::now();
    let todo = lib.clips_to_convert(&style.key, false)?;
    let r = convert::convert_clips(&lib, &tools, &fonts, todo, &style, &Default::default(), &report, &cancel)?;
    println!("converted {} failed {:?} in {:.0?}", r.converted, r.failed, t.elapsed());

    let ids: Vec<i64> = lib.clips()?.iter().map(|c| c.id).collect();
    let out = join::join(&lib, &tools, &ids, "April 11, 2026", &report, &cancel)?;
    println!("joined → {}", out.display());

    if let Some(dest) = args.get(2) {
        let b = backup::backup(&lib, dest, &report, &cancel)?;
        println!("backup: copied {} up-to-date {} failed {:?}", b.copied, b.up_to_date, b.failed);
        let b = backup::backup(&lib, dest, &report, &cancel)?;
        println!("backup again: copied {} up-to-date {}", b.copied, b.up_to_date);
    }
    let again = import::scan(&lib, card, &opts)?;
    println!("rescan: {} new (expect 0)", again.new_clips);
    Ok(())
}
