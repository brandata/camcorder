//! Tauri shell: turns UI requests into `camcore` calls. No video logic lives here.

mod settings;

use camcore::{
    backup, check, convert, delete, detect, import, join,
    ffmpeg::Tools,
    library::{Clip, Export, Group, Library},
    stamp::{self, StampStyle},
    Cancel, Event,
};
use serde::Serialize;
use settings::Settings;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{ipc::Channel, AppHandle, Manager, State};

struct App {
    settings: Mutex<Settings>,
    settings_path: PathBuf,
    fonts: PathBuf,
    cache: PathBuf,
    tools: Option<Tools>,
    job: Mutex<Option<Cancel>>,
}

type CmdResult<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

impl App {
    fn settings(&self) -> Settings {
        self.settings.lock().unwrap().clone()
    }
    fn library(&self) -> CmdResult<Library> {
        Library::open(&self.settings().library_dir).map_err(err)
    }
    fn tools(&self) -> CmdResult<Tools> {
        self.tools.clone().ok_or_else(|| "ffmpeg is missing from this installation.".to_string())
    }
}

// ---- state for the UI ----------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AppInfo {
    settings: Settings,
    styles: Vec<StampStyle>,
    ffmpeg_ok: bool,
    version: String,
}

#[tauri::command]
fn app_info(app: State<App>, handle: AppHandle) -> AppInfo {
    AppInfo {
        settings: app.settings(),
        styles: stamp::presets(),
        ffmpeg_ok: app.tools.is_some(),
        version: handle.package_info().version.to_string(),
    }
}

#[tauri::command]
fn save_settings(app: State<App>, handle: AppHandle, settings: Settings) -> CmdResult<()> {
    settings.save(&app.settings_path).map_err(err)?;
    allow_library(&handle, &settings);
    *app.settings.lock().unwrap() = settings;
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LibraryView {
    root: PathBuf,
    clips: Vec<Clip>,
    groups: Vec<Group>,
    exports: Vec<Export>,
}

#[tauri::command]
fn library(app: State<App>) -> CmdResult<LibraryView> {
    let lib = app.library()?;
    Ok(LibraryView {
        root: lib.root().to_path_buf(),
        clips: lib.clips().map_err(err)?,
        groups: lib.groups().map_err(err)?,
        exports: lib.exports().map_err(err)?,
    })
}

// ---- camera --------------------------------------------------------------

#[tauri::command]
async fn cameras() -> Vec<detect::Camera> {
    tauri::async_runtime::spawn_blocking(detect::find_cameras).await.unwrap_or_default()
}

#[tauri::command]
async fn scan_card(app: State<'_, App>, root: PathBuf) -> CmdResult<import::CardSummary> {
    let lib = app.library()?;
    let opts = import::ImportOptions { clock_offset_minutes: app.settings().clock_offset_minutes };
    tauri::async_runtime::spawn_blocking(move || import::scan(&lib, &root, &opts))
        .await
        .map_err(err)?
        .map_err(err)
}

// ---- jobs ----------------------------------------------------------------

/// Messages on a job's channel: camcore progress, then exactly one Done or Failed.
#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum JobMsg {
    Event { event: Event },
    Done { summary: String },
    Failed { message: String, cancelled: bool },
}

/// Run `work` on a background thread as the one active job.
fn spawn_job(
    handle: &AppHandle,
    channel: Channel<JobMsg>,
    work: impl FnOnce(&camcore::Reporter, &Cancel) -> camcore::Result<String> + Send + 'static,
) -> CmdResult<()> {
    let app = handle.state::<App>();
    let mut slot = app.job.lock().unwrap();
    if slot.is_some() {
        return Err("Another task is still running.".into());
    }
    let cancel = Cancel::new();
    *slot = Some(cancel.clone());
    drop(slot);
    let handle = handle.clone();
    std::thread::spawn(move || {
        let ch = channel.clone();
        // Hashing and copying report every megabyte: thousands of events a
        // second, more than the window can draw, so the bar would trail far
        // behind. Pass progress on at most ~10 times a second.
        let last = Mutex::new(None::<std::time::Instant>);
        let report = move |e: Event| {
            if matches!(e, Event::Progress { .. }) {
                let mut last = last.lock().unwrap();
                let now = std::time::Instant::now();
                if last.is_some_and(|t| now.duration_since(t) < std::time::Duration::from_millis(100)) {
                    return;
                }
                *last = Some(now);
            }
            let _ = ch.send(JobMsg::Event { event: e });
        };
        let msg = match work(&report, &cancel) {
            Ok(summary) => JobMsg::Done { summary },
            Err(camcore::Error::Cancelled) => JobMsg::Failed { message: "Stopped.".into(), cancelled: true },
            Err(e) => JobMsg::Failed { message: e.to_string(), cancelled: false },
        };
        handle.state::<App>().job.lock().unwrap().take();
        let _ = channel.send(msg);
    });
    Ok(())
}

#[tauri::command]
fn cancel_job(app: State<App>) {
    if let Some(c) = app.job.lock().unwrap().as_ref() {
        c.cancel();
    }
}

fn plural(n: usize, word: &str) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}

fn convert_pending(
    app_settings: &Settings,
    lib: &Library,
    tools: Option<&Tools>,
    fonts: &PathBuf,
    restamp: bool,
    report: &camcore::Reporter,
    cancel: &Cancel,
) -> camcore::Result<convert::ConvertResult> {
    let tools = tools.ok_or(camcore::Error::FfmpegMissing)?;
    let style = stamp::find(&app_settings.stamp_style);
    let todo = lib.clips_to_convert(&style.key, restamp)?;
    let settings = convert::ConvertSettings { workers: app_settings.workers.max(1), ..Default::default() };
    convert::convert_clips(lib, tools, fonts, todo, &style, &settings, report, cancel)
}

#[tauri::command]
fn start_import(app: State<App>, handle: AppHandle, root: PathBuf, channel: Channel<JobMsg>) -> CmdResult<()> {
    let s = app.settings();
    let (tools, fonts) = (app.tools.clone(), app.fonts.clone());
    spawn_job(&handle, channel, move |report, cancel| {
        let lib = Library::open(&s.library_dir)?;
        let opts = import::ImportOptions { clock_offset_minutes: s.clock_offset_minutes };
        let card = import::scan(&lib, &root, &opts)?;
        let imp = import::import(&lib, &card.clips_to_import, &opts, report, cancel)?;
        let mut summary = format!("Imported {}.", plural(imp.imported.len(), "clip"));
        if !imp.failed.is_empty() {
            summary.push_str(&format!(" {} could not be copied.", plural(imp.failed.len(), "clip")));
        }
        if s.convert_after_import {
            let c = convert_pending(&s, &lib, tools.as_ref(), &fonts, false, report, cancel)?;
            summary.push_str(&format!(" Date-stamped {}.", plural(c.converted, "video")));
            if !c.failed.is_empty() {
                summary.push_str(&format!(" {} failed.", plural(c.failed.len(), "video")));
            }
        }
        Ok(summary)
    })
}

#[tauri::command]
fn start_convert(app: State<App>, handle: AppHandle, restamp: bool, channel: Channel<JobMsg>) -> CmdResult<()> {
    let s = app.settings();
    let (tools, fonts) = (app.tools.clone(), app.fonts.clone());
    spawn_job(&handle, channel, move |report, cancel| {
        let lib = Library::open(&s.library_dir)?;
        let c = convert_pending(&s, &lib, tools.as_ref(), &fonts, restamp, report, cancel)?;
        let mut summary = if c.converted == 0 && c.failed.is_empty() {
            "Everything is already up to date.".to_string()
        } else {
            format!("Date-stamped {}.", plural(c.converted, "video"))
        };
        if !c.failed.is_empty() {
            summary.push_str(&format!(" {} failed.", plural(c.failed.len(), "video")));
        }
        Ok(summary)
    })
}

#[tauri::command]
fn start_join(app: State<App>, handle: AppHandle, clip_ids: Vec<i64>, name: String, channel: Channel<JobMsg>) -> CmdResult<()> {
    let s = app.settings();
    let tools = app.tools()?;
    spawn_job(&handle, channel, move |report, cancel| {
        let lib = Library::open(&s.library_dir)?;
        let out = join::join(&lib, &tools, &clip_ids, &name, report, cancel)?;
        Ok(format!("Saved “{}”.", out.file_name().unwrap_or_default().to_string_lossy()))
    })
}

#[tauri::command]
fn start_backup(app: State<App>, handle: AppHandle, channel: Channel<JobMsg>) -> CmdResult<()> {
    let s = app.settings();
    let dest = s.backup_dir.clone().ok_or("Choose a backup folder in Settings first.")?;
    spawn_job(&handle, channel, move |report, cancel| {
        let lib = Library::open(&s.library_dir)?;
        let b = backup::backup(&lib, &dest, report, cancel)?;
        let mut summary = if b.copied == 0 {
            "Backup is already up to date.".to_string()
        } else {
            format!("Backed up {} ({:.1} GB).", plural(b.copied, "file"), b.bytes as f64 / 1e9)
        };
        if !b.failed.is_empty() {
            summary.push_str(&format!(" {} could not be copied.", plural(b.failed.len(), "file")));
        }
        Ok(summary)
    })
}

#[tauri::command]
fn start_check(app: State<App>, handle: AppHandle, channel: Channel<JobMsg>) -> CmdResult<()> {
    let s = app.settings();
    spawn_job(&handle, channel, move |report, cancel| {
        let lib = Library::open(&s.library_dir)?;
        let r = check::check(&lib, s.backup_dir.as_deref(), report, cancel)?;
        let mut parts = vec![if r.problems() == 0 && r.repaired.is_empty() {
            format!("All {} are fine.", plural(r.clips, "clip"))
        } else {
            format!("{} of {} are fine.", r.ok, plural(r.clips, "clip"))
        }];
        if !r.repaired.is_empty() {
            parts.push(format!("Repaired {} from the backup.", plural(r.repaired.len(), "clip")));
        }
        if !r.damaged.is_empty() {
            parts.push(format!("{} could not be repaired (details below).", plural(r.damaged.len(), "clip")));
        }
        match r.backup_checked {
            Some(n) if r.backup_damaged.is_empty() && r.backup_repaired.is_empty() => {
                parts.push(format!("The backup’s {} copies are fine too.", n))
            }
            Some(_) => {
                if !r.backup_repaired.is_empty() {
                    parts.push(format!("Fixed {} in the backup.", plural(r.backup_repaired.len(), "copy")));
                }
            }
            None if s.backup_dir.is_some() => parts.push("The backup drive isn’t connected, so it wasn’t checked.".into()),
            None => {}
        }
        if r.videos_missing > 0 {
            parts.push(format!(
                "{} stamped {} missing; use “Add stamps” to make them again.",
                r.videos_missing,
                if r.videos_missing == 1 { "video was" } else { "videos were" }
            ));
        }
        Ok(parts.join(" "))
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Health {
    clips: usize,
    /// Stamped videos made with another style or an older version of this one.
    outdated: usize,
    backup: Option<backup::BackupStatus>,
    last_check: Option<check::CheckRecord>,
}

/// Backup drive and library-check state, polled by the UI. Skipped (None)
/// while a task runs, so polling never competes with it for the disk.
#[tauri::command]
async fn health(app: State<'_, App>) -> CmdResult<Option<Health>> {
    if app.job.lock().unwrap().is_some() {
        return Ok(None);
    }
    let s = app.settings();
    tauri::async_runtime::spawn_blocking(move || -> camcore::Result<Option<Health>> {
        let lib = Library::open(&s.library_dir)?;
        let key = stamp::find(&s.stamp_style).key;
        Ok(Some(Health {
            clips: lib.clips()?.len(),
            outdated: lib.clips()?.iter().filter(|c| c.video.is_some() && c.stamp.as_deref() != Some(key.as_str())).count(),
            backup: s.backup_dir.as_deref().map(|d| backup::status(&lib, d)).transpose()?,
            last_check: check::last_check(&lib),
        }))
    })
    .await
    .map_err(err)?
    .map_err(err)
}

// ---- groups --------------------------------------------------------------

#[tauri::command]
fn create_group(app: State<App>, name: String, clip_ids: Vec<i64>) -> CmdResult<i64> {
    app.library()?.create_group(name.trim(), &clip_ids).map_err(err)
}

#[tauri::command]
fn rename_group(app: State<App>, id: i64, name: String) -> CmdResult<()> {
    app.library()?.rename_group(id, name.trim()).map_err(err)
}

#[tauri::command]
fn set_group_clips(app: State<App>, id: i64, clip_ids: Vec<i64>) -> CmdResult<()> {
    app.library()?.set_group_clips(id, &clip_ids).map_err(err)
}

#[tauri::command]
fn delete_group(app: State<App>, id: i64) -> CmdResult<()> {
    app.library()?.delete_group(id).map_err(err)
}

// ---- delete --------------------------------------------------------------

#[tauri::command]
fn delete_clips(app: State<App>, clip_ids: Vec<i64>) -> CmdResult<delete::DeleteResult> {
    // Holding the job slot stops a job starting (and touching these clips) mid-delete.
    let slot = app.job.lock().unwrap();
    if slot.is_some() {
        return Err("Wait for the current task to finish before deleting clips.".into());
    }
    let lib = app.library()?;
    let r = delete::delete_clips(&lib, &clip_ids).map_err(err);
    drop(slot);
    r
}

// ---- misc ----------------------------------------------------------------

/// Render one frame of the newest clip in `style_id`; returns the JPEG path.
#[tauri::command]
async fn preview_style(app: State<'_, App>, style_id: String) -> CmdResult<Option<PathBuf>> {
    let lib = app.library()?;
    let Some(clip) = lib.clips().map_err(err)?.into_iter().last() else { return Ok(None) };
    let input = lib.abs(&clip.original);
    let (tools, fonts) = (app.tools()?, app.fonts.clone());
    let style = stamp::find(&style_id);
    let out = app.cache.join(format!("preview-{}-{}.jpg", clip.id, style.key));
    if out.is_file() {
        return Ok(Some(out));
    }
    let o = out.clone();
    tauri::async_runtime::spawn_blocking(move || {
        convert::preview_frame(&tools, &fonts, &input, clip.recorded_at, &style, &o)
    })
    .await
    .map_err(err)?
    .map_err(err)?;
    Ok(Some(out))
}

#[tauri::command]
fn reveal(app: State<App>, handle: AppHandle, rel: Option<String>) -> CmdResult<()> {
    use tauri_plugin_opener::OpenerExt;
    let root = app.settings().library_dir;
    let path = rel.map(|r| root.join(r)).unwrap_or(root);
    std::fs::create_dir_all(path.parent().unwrap_or(&path)).ok();
    handle.opener().reveal_item_in_dir(&path).map_err(err)
}

fn allow_library(handle: &AppHandle, s: &Settings) {
    let _ = std::fs::create_dir_all(&s.library_dir);
    let _ = handle.asset_protocol_scope().allow_directory(&s.library_dir, true);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            #[cfg(desktop)]
            app.handle().plugin(tauri_plugin_updater::Builder::new().build())?;
            let paths = app.path();
            let settings_path = paths.app_config_dir()?.join("settings.json");
            let settings = Settings::load(&settings_path);
            let fonts = paths.resource_dir()?.join("fonts");
            let cache = paths.app_cache_dir()?;
            allow_library(app.handle(), &settings);
            let _ = app.asset_protocol_scope().allow_directory(&cache, true);
            app.manage(App {
                settings: Mutex::new(settings),
                settings_path,
                fonts,
                cache,
                tools: Tools::locate().ok(),
                job: Mutex::new(None),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            app_info,
            save_settings,
            library,
            cameras,
            scan_card,
            start_import,
            start_convert,
            start_join,
            start_backup,
            start_check,
            health,
            cancel_job,
            create_group,
            rename_group,
            set_group_clips,
            delete_group,
            delete_clips,
            preview_style,
            reveal,
        ])
        .run(tauri::generate_context!())
        .expect("error while running the app");
}
