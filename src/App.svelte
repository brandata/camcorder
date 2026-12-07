<script lang="ts">
  import { onMount } from 'svelte'
  import { api, type AppInfo } from './lib/api'
  import { job } from './lib/job.svelte'
  import Home from './components/Home.svelte'
  import Library from './components/Library.svelte'
  import SettingsView from './components/Settings.svelte'
  import Banner from './components/Banner.svelte'
  import { health } from './lib/health.svelte'
  import { updates } from './lib/updates.svelte'

  type View = 'home' | 'library' | 'settings'
  // VITE_START_VIEW lets development builds (and screenshots) open on any screen.
  let view = $state<View>((import.meta.env.VITE_START_VIEW as View | undefined) ?? 'home')
  let info = $state<AppInfo | null>(null)
  let loadError = $state('')

  onMount(async () => {
    try {
      info = await api.appInfo()
      health.start()
      setTimeout(() => updates.check(), 5000)
    } catch (e) {
      loadError = String(e)
    }
  })

  // A finished task (import, backup, check…) changes what the banner should say.
  $effect(() => {
    job.generation
    health.refresh()
  })

  const nav: { id: View; label: string }[] = [
    { id: 'home', label: 'Import' },
    { id: 'library', label: 'Videos' },
    { id: 'settings', label: 'Settings' },
  ]
</script>

<div class="shell">
  <aside>
    <div class="brand"><span class="rec-dot" class:blink={job.running}></span> REC</div>
    <nav>
      {#each nav as item}
        <button class="ghost" class:active={view === item.id} onclick={() => (view = item.id)}>{item.label}</button>
      {/each}
    </nav>
    <div class="spacer"></div>
    {#if job.running && view !== 'home'}
      <button class="mini-job" onclick={() => (view = 'home')}>
        <span class="small">{job.stage || job.title}</span>
        <span class="bar"><span style:width="{job.fraction * 100}%"></span></span>
      </button>
    {/if}
    {#if info}<p class="small muted version">v{info.version}</p>{/if}
  </aside>

  <main>
    {#if loadError}
      <div class="card"><h2>Something went wrong starting up</h2><p class="muted">{loadError}</p></div>
    {:else if info}
      <Banner {info} goSettings={() => (view = 'settings')} />
      {#if view === 'home'}
        <Home {info} goLibrary={() => (view = 'library')} goSettings={() => (view = 'settings')} />
      {:else if view === 'library'}
        <Library goHome={() => (view = 'home')} />
      {:else}
        <SettingsView bind:info />
      {/if}
    {/if}
  </main>
</div>

<style>
  .shell { display: grid; grid-template-columns: 190px 1fr; height: 100%; }
  aside {
    display: flex;
    flex-direction: column;
    gap: 1.5rem;
    padding: 1.4rem 0.9rem;
    background: #110f0e;
    border-right: 1px solid var(--line);
  }
  .brand { font-family: var(--display); font-size: 2rem; display: flex; align-items: center; gap: 0.5rem; padding-left: 0.6rem; }
  nav { display: flex; flex-direction: column; gap: 0.25rem; }
  nav button { text-align: left; font-size: 1.05rem; padding: 0.6rem 0.75rem; }
  nav button.active { background: var(--panel-2); color: var(--text); }
  .spacer { flex: 1; }
  .version { padding-left: 0.6rem; }
  .mini-job { display: flex; flex-direction: column; gap: 0.4rem; text-align: left; }
  .bar { height: 4px; background: var(--line); border-radius: 2px; overflow: hidden; }
  .bar span { display: block; height: 100%; background: var(--rec); transition: width 0.3s; }
  main { overflow-y: auto; padding: 2rem 2.4rem; }
</style>
