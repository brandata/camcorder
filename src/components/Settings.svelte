<script lang="ts">
  import { onMount } from 'svelte'
  import { ask, open } from '@tauri-apps/plugin-dialog'
  import { api, fileUrl, type AppInfo, type Settings } from '../lib/api'
  import { job } from '../lib/job.svelte'
  import { bytes, plural, shortDate } from '../lib/format'
  import { health, ago } from '../lib/health.svelte'
  import { updates } from '../lib/updates.svelte'
  import JobPanel from './JobPanel.svelte'

  let { info = $bindable() }: { info: AppInfo } = $props()

  let previews = $state<Record<string, string | null>>({})
  let stampedOther = $state(0)
  let saved = $state(false)
  let savedTimer: ReturnType<typeof setTimeout> | undefined

  const s = $derived(info.settings)
  let offsetHours = $state(0)
  let offsetMinutes = $state(0)
  $effect.pre(() => {
    const m = info.settings.clockOffsetMinutes
    offsetHours = Math.trunc(m / 60)
    offsetMinutes = m % 60
  })

  async function save(patch: Partial<Settings>) {
    const next = { ...info.settings, ...patch }
    await api.saveSettings(next)
    info = { ...info, settings: next }
    saved = true
    clearTimeout(savedTimer)
    savedTimer = setTimeout(() => (saved = false), 1500)
    if ('stampStyle' in patch || 'libraryDir' in patch) countOther()
    if ('backupDir' in patch || 'libraryDir' in patch) health.refresh()
  }

  const backup = $derived(health.data?.backup ?? null)
  const lastCheck = $derived(health.data?.lastCheck ?? null)

  async function checkNow() {
    job.dismiss()
    await job.run('Checking library', (ch) => api.startCheck(ch))
    health.refresh()
  }

  async function countOther() {
    try {
      const lib = await api.library()
      const key = info.styles.find((st) => st.id === info.settings.stampStyle)?.key
      stampedOther = lib.clips.filter((c) => c.video && c.stamp !== key).length
    } catch {
      stampedOther = 0
    }
  }

  async function chooseDir(title: string): Promise<string | null> {
    const d = await open({ directory: true, title })
    return typeof d === 'string' ? d : null
  }

  async function changeLibrary() {
    const d = await chooseDir('Choose where your videos are kept')
    if (!d) return
    const ok = await ask(
      `Use “${d}” for your videos?\n\nExisting videos are not moved. If this folder already has a library from this app, it will be opened.`,
      { title: 'Change library folder' },
    )
    if (ok) await save({ libraryDir: d })
  }

  async function chooseBackup() {
    const d = await chooseDir('Choose a backup folder (ideally on a different drive)')
    if (d) await save({ backupDir: d })
  }

  async function restamp() {
    job.dismiss()
    await job.run('Re-stamping', (ch) => api.startConvert(true, ch))
    countOther()
  }

  async function backupNow() {
    job.dismiss()
    await job.run('Backing up', (ch) => api.startBackup(ch))
    health.refresh()
  }

  function saveOffset() {
    const total = Math.round(offsetHours) * 60 + Math.round(offsetMinutes)
    if (total !== info.settings.clockOffsetMinutes) save({ clockOffsetMinutes: total })
  }

  onMount(async () => {
    countOther()
    if (!info.ffmpegOk) return
    for (const st of info.styles) {
      try {
        const p = await api.previewStyle(st.id)
        previews[st.id] = p ? fileUrl(p) : null
      } catch {
        previews[st.id] = null
      }
    }
  })
</script>

<div class="page">
  <header class="row">
    <h1>Settings</h1>
    <div class="spacer"></div>
    {#if saved}<span class="saved small">Saved</span>{/if}
  </header>

  <JobPanel />

  <section class="card">
    <h3>Date stamp style</h3>
    <p class="muted small">Used for new imports. Previews use one of your own clips once you’ve imported some.</p>
    <div class="styles">
      {#each info.styles as st (st.id)}
        <button class="style" class:active={s.stampStyle === st.id} onclick={() => save({ stampStyle: st.id })}>
          <div class="preview">
            {#if previews[st.id]}<img src={previews[st.id]} alt="" />{:else}<span class="muted small">{previews[st.id] === undefined && info.ffmpegOk ? '…' : 'No preview yet'}</span>{/if}
          </div>
          <b>{st.name}</b>
          <span class="muted small">{st.description}</span>
        </button>
      {/each}
    </div>
    {#if stampedOther > 0}
      <div class="row">
        <p class="small">{plural(stampedOther, 'video')} in your library use a different or older stamp.</p>
        <button onclick={restamp} disabled={job.running}>Re-stamp them in this style</button>
      </div>
    {/if}
    <label class="row check">
      <input type="checkbox" checked={s.convertAfterImport} onchange={(e) => save({ convertAfterImport: e.currentTarget.checked })} />
      Add date stamps straight after importing
    </label>
  </section>

  <section class="card">
    <h3>Camera clock</h3>
    <p class="muted small">If the camera’s clock was set wrong (or never changed for daylight saving), shift the times of the next import. Already imported clips are not changed.</p>
    <div class="row">
      <label class="row">Shift by <input type="number" bind:value={offsetHours} onchange={saveOffset} step="1" /> hours</label>
      <label class="row">and <input type="number" bind:value={offsetMinutes} onchange={saveOffset} step="1" min="-59" max="59" /> minutes</label>
    </div>
  </section>

  <section class="card">
    <h3>Where videos are kept</h3>
    <div class="row path">
      <code>{s.libraryDir}</code>
      <div class="spacer"></div>
      <button class="ghost" onclick={() => api.reveal()}>Open</button>
      <button onclick={changeLibrary}>Change…</button>
    </div>
    <p class="muted small">Inside: <b>Originals</b> (untouched camera files), <b>Videos</b> (stamped, by day) and <b>Joined</b>.</p>
  </section>

  <section class="card">
    <h3>Backup</h3>
    <p class="muted small">Copies everything new to another folder and checks each copy. Nothing in the backup is ever deleted. A different drive is safest.</p>
    <div class="row path">
      <code>{s.backupDir ?? 'No backup folder chosen'}</code>
      <div class="spacer"></div>
      <button onclick={chooseBackup}>{s.backupDir ? 'Change…' : 'Choose…'}</button>
      <button class="primary" disabled={!s.backupDir || job.running || (backup !== null && !backup.available)} onclick={backupNow}>Back up now</button>
    </div>
    {#if s.backupDir && backup}
      <p class="small">
        {#if !backup.available}
          <span class="muted">Backup folder not found. If it’s on an external drive, plug it in.</span>
        {:else if backup.pendingFiles === 0}
          <span class="ok">Up to date.</span>
        {:else}
          {backup.pendingClips > 0 ? plural(backup.pendingClips, 'new clip') : plural(backup.pendingFiles, 'changed file')}
          to back up ({bytes(backup.pendingBytes)}).
        {/if}
        <span class="muted">Last backup: {backup.lastBackup ? `${shortDate(backup.lastBackup)} (${ago(backup.lastBackup)})` : 'never'}.</span>
      </p>
      {#if backup.available && backup.sameDrive}
        <p class="warn small">This folder is on the same drive as your videos, so it won’t help if that drive fails. Choose a folder on an external drive.</p>
      {/if}
    {/if}
  </section>

  <section class="card">
    <h3>Check library</h3>
    <p class="muted small">
      Re-reads every original and compares it with the fingerprint taken when it was imported, to catch files that went missing or were quietly damaged.
      A damaged file is replaced from the backup if the backup’s copy is good. If the backup drive is connected, it is checked the same way.
    </p>
    <div class="row">
      <p class="small">
        {#if lastCheck}
          Last checked {shortDate(lastCheck.at)} ({ago(lastCheck.at)}):
          {#if lastCheck.problems === 0}<span class="ok">all {lastCheck.clips} clips fine{lastCheck.repaired ? `, ${lastCheck.repaired} repaired` : ''}.</span>
          {:else}<span class="warn">{plural(lastCheck.problems, 'problem')} found.</span>{/if}
        {:else}
          <span class="muted">Not checked yet.</span>
        {/if}
      </p>
      <div class="spacer"></div>
      <button class="primary" disabled={job.running} onclick={checkNow}>Check now</button>
    </div>
  </section>

  <section class="card">
    <h3>Speed</h3>
    <label class="row">
      Convert <input type="number" min="1" max="16" value={s.workers} onchange={(e) => save({ workers: Math.max(1, +e.currentTarget.value || 1) })} /> clips at a time
    </label>
    <p class="muted small">Higher is faster on powerful computers; lower keeps the computer responsive.</p>
  </section>

  <section class="card">
    <h3>Updates</h3>
    <div class="row">
      <p class="small">
        Version {info.version}.
        {#if !updates.supported}<span class="muted">Updates are checked in the installed app, not in development builds.</span>
        {:else if updates.state === 'checking'}<span class="muted">Checking…</span>
        {:else if updates.state === 'latest'}<span class="ok">This is the latest version.</span>
        {:else if updates.state === 'error'}<span class="warn">Couldn’t check for updates. Are you online?</span>
        {:else if updates.available}Version {updates.available.version} is ready.{/if}
      </p>
      <div class="spacer"></div>
      {#if updates.available}
        <button class="primary" disabled={job.running || updates.state === 'downloading'} onclick={() => updates.install()}>
          {updates.state === 'downloading' ? `Downloading… ${Math.round(updates.fraction * 100)}%` : 'Install and restart'}
        </button>
      {:else}
        <button disabled={!updates.supported || updates.state === 'checking'} onclick={() => updates.check()}>Check for updates</button>
      {/if}
    </div>
  </section>

  <p class="muted small">
    Camcorder {info.version}. Stamp fonts: VT323 and DSEG7 (SIL Open Font License). Video conversion by FFmpeg.
  </p>
</div>

<style>
  .page { max-width: 900px; display: flex; flex-direction: column; gap: 1.2rem; }
  section { display: flex; flex-direction: column; gap: 0.8rem; }
  .styles { display: grid; grid-template-columns: repeat(auto-fill, minmax(190px, 1fr)); gap: 0.8rem; }
  .style { display: flex; flex-direction: column; gap: 0.35rem; text-align: left; padding: 0.6rem; border-width: 2px; }
  .style.active { border-color: var(--rec); }
  .preview { aspect-ratio: 4 / 3; background: #000; border-radius: 8px; display: grid; place-items: center; overflow: hidden; }
  .preview img { width: 100%; height: 100%; object-fit: cover; }
  .path code { background: var(--bg); padding: 0.45rem 0.6rem; border-radius: 6px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; user-select: text; -webkit-user-select: text; }
  input[type='number'] { width: 5rem; }
  .check { gap: 0.5rem; cursor: pointer; }
  .saved, .ok { color: var(--ok); }
  .warn { color: var(--amber); }
</style>
