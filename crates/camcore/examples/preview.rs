//! `cargo run --example preview -- <clip> <style> <out.jpg>`
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let fonts = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/fonts");
    let tools = camcore::ffmpeg::Tools::locate().unwrap();
    let t = chrono::NaiveDate::from_ymd_opt(2026, 4, 11).unwrap().and_hms_opt(14, 56, 59).unwrap();
    camcore::convert::preview_frame(&tools, &fonts, a[0].as_ref(), t, &camcore::stamp::find(&a[1]), a[2].as_ref()).unwrap();
}
