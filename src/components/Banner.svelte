<script lang="ts">
  // One gentle nudge at a time, most important first: an update, the backup
  // drive being plugged in, no backup at all, an old backup, an old check.
  import { api, type AppInfo } from '../lib/api'
  import { job } from '../lib/job.svelte'
  import { health, ago, daysSince } from '../lib/health.svelte'
  import { updates } from '../lib/updates.svelte'
  import { plural } from '../lib/format'

  let { info, goSettings }: { info: AppInfo; goSettings: () => void } = $props()

  const BACKUP_STALE_DAYS = 30
  const CHECK_STALE_DAYS = 90

  // "Not now" lasts until the app restarts; for the drive, until it's plugged in again.
  let dismissed = $state<Record<string, boolean>>({})
  let wasAvailable = false
  $effect(() => {
    const available = !!health.data?.backup?.available
    if (available && !wasAvailable) dismissed.connected = false
    wasAvailable = available
  })

  const driveName = $derived(info.settings.backupDir?.split(/[\\/]/).filter(Boolean).pop() ?? '')

  type Nudge = { id: string; text: string; action?: { label: string; run: () => void } }

  const nudge = $derived.by((): Nudge | null => {
    if (updates.available && updates.state !== 'downloading') {
      return {
        id: 'update',
        text: `Version ${updates.available.version} is ready. It installs in a few seconds and the app restarts.`,
        action: { label: 'Install update', run: () => updates.install() },
      }
    }
    const h = health.data
    if (!h || h.clips === 0 || job.running) return null
    if (h.outdated > 0) {
      return {
        id: 'restamp',
        text: `${plural(h.outdated, 'video')} ${h.outdated === 1 ? 'was' : 'were'} made with an older version or a different style (for example before widescreen was fixed). Your originals are untouched.`,
        action: { label: 'Re-stamp now', run: restamp },
      }
    }
    const b = h.backup
    if (!info.settings.backupDir) {
      return {
        id: 'none',
        text: 'Your videos aren’t backed up yet. An external drive is the safest place.',
        action: { label: 'Choose backup folder', run: goSettings },
      }
    }
    if (b?.available && b.pendingFiles > 0) {
      const what = b.pendingClips > 0 ? plural(b.pendingClips, 'new clip') : plural(b.pendingFiles, 'changed file')
      return {
        id: 'connected',
        text: `Backup drive connected. ${what} ${b.pendingFiles === 1 || b.pendingClips === 1 ? 'isn’t' : 'aren’t'} backed up yet.`,
        action: { label: 'Back up now', run: backupNow },
      }
    }
    const age = daysSince(b?.lastBackup)
    if (b && !b.available && (age === null || age >= BACKUP_STALE_DAYS)) {
      return {
        id: 'stale',
        text:
          age === null
            ? `Nothing has been backed up yet. Plug in the drive with “${driveName}” to back up.`
            : `Last backup was ${ago(b.lastBackup)}. Plug in the drive with “${driveName}” to catch up.`,
      }
    }
    const checked = daysSince(h.lastCheck?.at)
    if (checked === null || checked >= CHECK_STALE_DAYS) {
      return {
        id: 'check',
        text:
          checked === null
            ? 'Your library has never been checked for damaged files.'
            : `Your library was last checked ${ago(h.lastCheck?.at)}.`,
        action: { label: 'Check now', run: checkNow },
      }
    }
    return null
  })

  async function backupNow() {
    job.dismiss()
    await job.run('Backing up', (ch) => api.startBackup(ch))
    health.refresh()
  }

  async function restamp() {
    job.dismiss()
    await job.run('Re-stamping', (ch) => api.startConvert(true, ch))
    health.refresh()
  }

  async function checkNow() {
    job.dismiss()
    await job.run('Checking library', (ch) => api.startCheck(ch))
    health.refresh()
  }
</script>

{#if updates.state === 'downloading'}
  <div class="banner card"><span class="rec-dot blink"></span><span>Downloading update… {Math.round(updates.fraction * 100)}%</span></div>
{:else if nudge && !dismissed[nudge.id]}
  <div class="banner card" class:quiet={nudge.id === 'check' || nudge.id === 'stale'}>
    <span>{nudge.text}</span>
    <div class="spacer"></div>
    {#if nudge.action}
      <button class="primary" disabled={job.running && nudge.id !== 'update'} onclick={nudge.action.run}>{nudge.action.label}</button>
    {/if}
    <button class="ghost" onclick={() => (dismissed[nudge.id] = true)}>Not now</button>
  </div>
{/if}

<style>
  .banner { display: flex; align-items: center; gap: 0.8rem; margin-bottom: 1.2rem; border-color: var(--amber); padding: 0.8rem 1rem; }
  .banner.quiet { border-color: var(--line); }
</style>
