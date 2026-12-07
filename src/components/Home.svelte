<script lang="ts">
  import { onDestroy, onMount } from 'svelte'
  import { open } from '@tauri-apps/plugin-dialog'
  import { api, type AppInfo, type Camera, type CardSummary } from '../lib/api'
  import { job } from '../lib/job.svelte'
  import { bytes, plural, shortDate } from '../lib/format'
  import JobPanel from './JobPanel.svelte'

  let { info, goLibrary, goSettings }: { info: AppInfo; goLibrary: () => void; goSettings: () => void } = $props()

  let cameras = $state<Camera[]>([])
  let source = $state<{ root: string; name: string } | null>(null)
  let manual = $state(false)
  let summary = $state<CardSummary | null>(null)
  let scanning = $state(false)
  let scanError = $state('')
  let pendingStamps = $state(0)
  let timer: ReturnType<typeof setInterval> | undefined

  async function poll() {
    if (job.running) return
    try {
      cameras = await api.cameras()
    } catch {
      cameras = []
    }
    if (manual) return
    const cam = cameras[0]
    if (!cam) {
      source = null
      summary = null
    } else if (cam.root !== source?.root) {
      source = { root: cam.root, name: cam.name }
      await scan()
    }
  }

  async function scan() {
    if (!source) return
    scanning = true
    scanError = ''
    try {
      summary = await api.scanCard(source.root)
    } catch (e) {
      scanError = String(e)
      summary = null
    } finally {
      scanning = false
    }
  }

  async function countPending() {
    try {
      const lib = await api.library()
      pendingStamps = lib.clips.filter((c) => !c.video).length
    } catch {
      pendingStamps = 0
    }
  }

  async function chooseFolder() {
    const dir = await open({ directory: true, title: 'Choose the camera, card or folder with your clips' })
    if (typeof dir !== 'string') return
    manual = true
    source = { root: dir, name: dir.split(/[\\/]/).filter(Boolean).pop() ?? dir }
    await scan()
  }

  function backToCamera() {
    manual = false
    source = null
    summary = null
    poll()
  }

  async function startImport() {
    if (!source) return
    job.dismiss()
    const root = source.root
    await job.run('Importing', (ch) => api.startImport(root, ch))
    await scan()
    await countPending()
  }

  async function addStamps() {
    job.dismiss()
    await job.run('Adding date stamps', (ch) => api.startConvert(false, ch))
    await countPending()
  }

  onMount(() => {
    poll()
    countPending()
    timer = setInterval(poll, 2500)
  })
  onDestroy(() => clearInterval(timer))

  const range = $derived(
    summary?.first && summary.last
      ? shortDate(summary.first) === shortDate(summary.last)
        ? shortDate(summary.first)
        : `${shortDate(summary.first)} – ${shortDate(summary.last)}`
      : '',
  )
</script>

<div class="page">
  <header>
    <h1>Import</h1>
    <p class="muted">Copy videos from your camcorder and add the date and time in camcorder style.</p>
  </header>

  {#if !info.ffmpegOk}
    <div class="card alert">
      <h3>Video tools are missing</h3>
      <p class="muted">This copy of the app can’t find ffmpeg, so it can copy clips but not convert them. Reinstalling the app should fix this.</p>
    </div>
  {/if}

  <JobPanel />

  {#if job.result?.ok && !job.running}
    <div class="row"><button class="primary big" onclick={goLibrary}>See your videos</button><button class="ghost" onclick={() => job.dismiss()}>Close</button></div>
  {/if}

  {#if !job.running}
    {#if source}
      <div class="card camera">
        <div class="row">
          <span class="rec-dot"></span>
          <h2>{manual ? source.name : `Camera found: ${source.name}`}</h2>
          <div class="spacer"></div>
          {#if manual}<button class="ghost" onclick={backToCamera}>Use a plugged-in camera</button>{/if}
        </div>
        {#if scanning}
          <p class="muted">Looking at the clips…</p>
        {:else if scanError}
          <p class="error">{scanError}</p>
        {:else if summary}
          {#if summary.total === 0}
            <p>No camcorder clips here. Pick the camera’s drive or its <code>SD_VIDEO</code> folder.</p>
          {:else if summary.newClips === 0}
            <p>All {plural(summary.total, 'clip')} on here are already in your library{summary.previouslyDeleted ? ' (or were deleted from it)' : ''}. Nothing to import.</p>
          {:else}
            <div class="facts">
              <div><span class="num">{summary.newClips}</span><span class="muted">new {summary.newClips === 1 ? 'clip' : 'clips'}</span></div>
              <div><span class="num">{bytes(summary.newBytes)}</span><span class="muted">to copy</span></div>
              <div><span class="num date">{range}</span><span class="muted">recorded</span></div>
            </div>
            {#if summary.total > summary.newClips}
              <p class="muted small">{summary.total - summary.newClips} other clips are already in your library and will be skipped.</p>
            {/if}
            {#if summary.previouslyDeleted}
              <p class="muted small">{plural(summary.previouslyDeleted, 'clip')} you deleted from your library will be skipped.</p>
            {/if}
            {#if summary.uncertainTimes}
              <p class="warn small">{plural(summary.uncertainTimes, 'clip')} had no camera time saved; their file date will be used instead.</p>
            {/if}
            <div class="row">
              <button class="primary big" onclick={startImport}>Import {plural(summary.newClips, 'clip')}</button>
              <span class="muted small">
                {info.settings.convertAfterImport ? 'Date stamps are added straight after copying.' : 'Clips are copied only; add stamps later.'}
                The camera itself is never changed.
              </span>
            </div>
          {/if}
        {/if}
      </div>
    {:else}
      <div class="card empty">
        <h2>Plug in your camcorder</h2>
        <ol>
          <li>Connect the camera to this computer with its USB cable.</li>
          <li>Turn the camera on and choose <b>PC</b> or <b>USB</b> mode on its screen.</li>
          <li>It will show up here in a few seconds.</li>
        </ol>
        <div class="row">
          <span class="muted small">Have the clips in a folder already?</span>
          <button onclick={chooseFolder}>Choose a folder…</button>
        </div>
      </div>
    {/if}

    {#if pendingStamps > 0}
      <div class="card row">
        <p>{plural(pendingStamps, 'clip')} in your library still {pendingStamps === 1 ? 'needs' : 'need'} a date stamp.</p>
        <div class="spacer"></div>
        <button onclick={addStamps} disabled={!info.ffmpegOk}>Add stamps now</button>
      </div>
    {/if}

    <p class="muted small footer">
      Videos are saved in <button class="link" onclick={() => api.reveal()}>{info.settings.libraryDir}</button> ·
      <button class="link" onclick={goSettings}>change settings</button>
    </p>
  {/if}
</div>

<style>
  .page { max-width: 860px; display: flex; flex-direction: column; gap: 1.4rem; }
  header { display: flex; flex-direction: column; gap: 0.3rem; }
  .camera, .empty { display: flex; flex-direction: column; gap: 1.1rem; }
  .facts { display: flex; gap: 2.5rem; flex-wrap: wrap; }
  .facts div { display: flex; flex-direction: column; }
  .num { font-family: var(--display); font-size: 2.6rem; line-height: 1; }
  .num.date { font-size: 1.9rem; line-height: 1.35; }
  ol { margin: 0; padding-left: 1.3rem; display: flex; flex-direction: column; gap: 0.35rem; }
  .alert { border-color: var(--amber); }
  .warn { color: var(--amber); }
  .error { color: var(--rec); user-select: text; -webkit-user-select: text; }
  code { background: var(--bg); padding: 0.05rem 0.35rem; border-radius: 4px; }
  .footer { margin-top: 0.5rem; }
  .link { background: none; border: none; padding: 0; color: var(--muted); text-decoration: underline; font-size: inherit; }
  .link:hover:not(:disabled) { background: none; color: var(--text); }
</style>
