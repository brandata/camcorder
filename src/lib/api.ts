// Typed wrappers around the Rust commands in src-tauri/src/lib.rs.
import { Channel, convertFileSrc, invoke } from '@tauri-apps/api/core'

export type Settings = {
  libraryDir: string
  backupDir: string | null
  stampStyle: string
  clockOffsetMinutes: number
  convertAfterImport: boolean
  workers: number
}

export type StampStyle = { id: string; key: string; name: string; description: string }

export type AppInfo = { settings: Settings; styles: StampStyle[]; ffmpegOk: boolean; version: string }

export type Clip = {
  id: number
  recordedAt: string // camera wall time, "2026-04-11T11:45:53"
  timeSource: 'camera' | 'file'
  durationMs: number | null
  format: string
  sourceName: string
  original: string
  video: string | null
  stamp: string | null
  thumb: string | null
  sidecars: string[]
}

export type Group = { id: number; name: string; clipIds: number[] }
export type Export = { id: number; name: string; path: string; clipCount: number; createdAt: string }
export type LibraryView = { root: string; clips: Clip[]; groups: Group[]; exports: Export[] }

export type Camera = { root: string; name: string; clipCount: number }
export type CardSummary = {
  total: number
  newClips: number
  newBytes: number
  first: string | null
  last: string | null
  uncertainTimes: number
  previouslyDeleted: number
}

export type BackupStatus = {
  available: boolean
  sameDrive: boolean
  pendingClips: number
  pendingFiles: number
  pendingBytes: number
  lastBackup: string | null
}
export type CheckRecord = { at: string; clips: number; problems: number; repaired: number }
export type Health = { clips: number; outdated: number; backup: BackupStatus | null; lastCheck: CheckRecord | null }

export type JobEvent =
  | { kind: 'stage'; name: string; total: number }
  | { kind: 'progress'; done: number; total: number; fraction: number; label: string }
  | { kind: 'warning'; message: string }
  | { kind: 'log'; message: string }

export type JobMsg =
  | { kind: 'event'; event: JobEvent }
  | { kind: 'done'; summary: string }
  | { kind: 'failed'; message: string; cancelled: boolean }

export const api = {
  appInfo: () => invoke<AppInfo>('app_info'),
  saveSettings: (settings: Settings) => invoke<void>('save_settings', { settings }),
  library: () => invoke<LibraryView>('library'),
  cameras: () => invoke<Camera[]>('cameras'),
  scanCard: (root: string) => invoke<CardSummary>('scan_card', { root }),
  startImport: (root: string, channel: Channel<JobMsg>) => invoke<void>('start_import', { root, channel }),
  startConvert: (restamp: boolean, channel: Channel<JobMsg>) => invoke<void>('start_convert', { restamp, channel }),
  startJoin: (clipIds: number[], name: string, channel: Channel<JobMsg>) =>
    invoke<void>('start_join', { clipIds, name, channel }),
  startBackup: (channel: Channel<JobMsg>) => invoke<void>('start_backup', { channel }),
  startCheck: (channel: Channel<JobMsg>) => invoke<void>('start_check', { channel }),
  /** null while a task is running. */
  health: () => invoke<Health | null>('health'),
  cancelJob: () => invoke<void>('cancel_job'),
  createGroup: (name: string, clipIds: number[]) => invoke<number>('create_group', { name, clipIds }),
  renameGroup: (id: number, name: string) => invoke<void>('rename_group', { id, name }),
  setGroupClips: (id: number, clipIds: number[]) => invoke<void>('set_group_clips', { id, clipIds }),
  deleteGroup: (id: number) => invoke<void>('delete_group', { id }),
  deleteClips: (clipIds: number[]) => invoke<{ deleted: number; failed: string[] }>('delete_clips', { clipIds }),
  previewStyle: (styleId: string) => invoke<string | null>('preview_style', { styleId }),
  reveal: (rel?: string) => invoke<void>('reveal', { rel: rel ?? null }),
}

/** URL the webview can load for a file inside the library. */
export function libraryUrl(root: string, rel: string): string {
  const sep = root.includes('\\') ? '\\' : '/'
  return convertFileSrc(root.replace(/[\\/]+$/, '') + sep + rel.split('/').join(sep))
}

export const fileUrl = (path: string) => convertFileSrc(path)
