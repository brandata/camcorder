<script lang="ts">
  import { ask, message } from '@tauri-apps/plugin-dialog'
  import { api, libraryUrl, type Clip, type Group, type LibraryView } from '../lib/api'
  import { dayKey, dayLabel, duration, longDuration, plural, shortDate, timeLabel } from '../lib/format'
  import { job } from '../lib/job.svelte'
  import JobPanel from './JobPanel.svelte'
  import NameDialog from './NameDialog.svelte'
  import Player, { clipItems } from './Player.svelte'
  import RangeDialog from './RangeDialog.svelte'
  import Calendar from './Calendar.svelte'

  let { goHome }: { goHome: () => void } = $props()

  type Tab = 'days' | 'calendar' | 'groups' | 'joined'
  let tab = $state<Tab>('days')
  let lib = $state<LibraryView | null>(null)
  let error = $state('')
  let selecting = $state(false)
  let selected = $state<Set<number>>(new Set())
  let editingGroup = $state<Group | null>(null)
  let dialog = $state<{ title: string; value: string; action: string; hint?: string; submit: (v: string) => void } | null>(null)
  let rangeOpen = $state(false)
  let suggestedName = $state('')
  let player = $state<{ items: { src: string; title: string; subtitle?: string }[]; start: number } | null>(null)

  async function load() {
    try {
      lib = await api.library()
      error = ''
    } catch (e) {
      error = String(e)
    }
  }
  $effect(() => {
    job.generation
    load()
  })

  const byId = $derived(new Map((lib?.clips ?? []).map((c) => [c.id, c])))
  const days = $derived.by(() => {
    const map = new Map<string, Clip[]>()
    for (const c of lib?.clips ?? []) {
      const k = dayKey(c.recordedAt)
      if (!map.has(k)) map.set(k, [])
      map.get(k)!.push(c)
    }
    return [...map.entries()].sort((a, b) => b[0].localeCompare(a[0]))
  })
  const totalMs = (clips: Clip[]) => clips.reduce((s, c) => s + (c.durationMs ?? 0), 0)

  function play(clips: Clip[], clip?: Clip) {
    if (!lib) return
    const items = clipItems(lib.root, clips)
    const start = clip ? clips.filter((c) => c.video).findIndex((c) => c.id === clip.id) : 0
    if (items.length) player = { items, start: Math.max(0, start) }
  }

  function toggle(id: number) {
    const s = new Set(selected)
    s.has(id) ? s.delete(id) : s.add(id)
    selected = s
  }

  function toggleDay(clips: Clip[]) {
    const s = new Set(selected)
    const all = clips.every((c) => s.has(c.id))
    for (const c of clips) all ? s.delete(c.id) : s.add(c.id)
    selected = s
  }

  function stopSelecting() {
    suggestedName = ''
    selecting = false
    selected = new Set()
    editingGroup = null
  }

  function joinClips(ids: number[], suggested: string) {
    dialog = {
      title: 'Join into one video',
      value: suggested,
      action: 'Join',
      hint: `${plural(ids.length, 'clip')}, in the order they were filmed. Saved in the “Joined” folder.`,
      submit: (name) => {
        dialog = null
        runJoin(ids, name)
      },
    }
  }

  async function runJoin(ids: number[], name: string) {
    stopSelecting()
    tab = 'joined'
    job.dismiss()
    await job.run('Joining', (ch) => api.startJoin(ids, name, ch))
  }

  async function createRangeGroup(name: string, ids: number[]) {
    rangeOpen = false
    await api.createGroup(name, ids)
    tab = 'groups'
    load()
  }

  function adjustRange(ids: number[], name: string) {
    rangeOpen = false
    suggestedName = name
    editingGroup = null
    selected = new Set(ids)
    selecting = true
    tab = 'days'
  }

  function makeGroup(ids = [...selected], name = suggestedName) {
    dialog = {
      title: 'Name this group',
      value: name,
      action: 'Create group',
      hint: 'For example “Banff trip 2009” or “Josie’s first birthday”.',
      submit: async (name) => {
        dialog = null
        await api.createGroup(name, ids)
        stopSelecting()
        tab = 'groups'
        load()
      },
    }
  }

  function editGroup(g: Group) {
    editingGroup = g
    selected = new Set(g.clipIds)
    selecting = true
    tab = 'days'
  }

  async function saveGroupClips() {
    if (!editingGroup) return
    await api.setGroupClips(editingGroup.id, [...selected])
    stopSelecting()
    tab = 'groups'
    load()
  }

  function renameGroup(g: Group) {
    dialog = {
      title: 'Rename group',
      value: g.name,
      action: 'Rename',
      submit: async (name) => {
        dialog = null
        await api.renameGroup(g.id, name)
        load()
      },
    }
  }

  async function deleteGroup(g: Group) {
    if (await ask(`Delete the group “${g.name}”? The videos themselves are kept.`, { title: 'Delete group', kind: 'warning' }))
      await api.deleteGroup(g.id)
    load()
  }

  /** Ask, then move clips to the Trash. Returns true if anything was deleted. */
  async function deleteClips(ids: number[], what: string): Promise<boolean> {
    if (!ids.length) return false
    if (job.running) {
      await message('Wait for the current task to finish before deleting clips.', { title: 'Busy', kind: 'info' })
      return false
    }
    const ok = await ask(
      `Delete ${what}?\n\nThe original camera files and the stamped videos go to the Trash, so you can still get them back from there until it's emptied. Future imports will skip these clips. Joined videos you've already made are kept.`,
      { title: 'Delete clips', kind: 'warning', okLabel: 'Move to Trash', cancelLabel: 'Cancel' },
    )
    if (!ok) return false
    try {
      const r = await api.deleteClips(ids)
      if (r.failed.length)
        await message(`${plural(r.failed.length, 'clip')} could not be moved to the Trash and were kept:\n\n${r.failed.join('\n')}`, {
          title: 'Some clips were kept',
          kind: 'warning',
        })
      return r.deleted > 0
    } catch (e) {
      await message(String(e), { title: 'Delete failed', kind: 'error' })
      return false
    } finally {
      load()
    }
  }

  async function deleteSelected() {
    if (await deleteClips([...selected], plural(selected.size, 'clip'))) stopSelecting()
  }

  const groupClips = (g: Group) => g.clipIds.map((id) => byId.get(id)).filter((c): c is Clip => !!c)
  const thumb = (c: Clip) => (lib && c.thumb ? libraryUrl(lib.root, c.thumb) : '')
</script>

<div class="page">
  <header class="row">
    <h1>Videos</h1>
    <div class="spacer"></div>
    {#if lib && lib.clips.length}
      <div class="tabs">
        <button class:active={tab === 'days'} onclick={() => (tab = 'days')}>By day</button>
        <button class:active={tab === 'calendar'} onclick={() => (tab = 'calendar')}>Calendar</button>
        <button class:active={tab === 'groups'} onclick={() => (tab = 'groups')}>Groups{lib.groups.length ? ` (${lib.groups.length})` : ''}</button>
        <button class:active={tab === 'joined'} onclick={() => (tab = 'joined')}>Joined{lib.exports.length ? ` (${lib.exports.length})` : ''}</button>
      </div>
      {#if !selecting}
        <button onclick={() => (rangeOpen = true)}>Group by dates…</button>
        {#if tab === 'days'}<button onclick={() => (selecting = true)}>Select clips</button>{/if}
      {/if}
    {/if}
  </header>

  <JobPanel />

  {#if error}
    <div class="card"><p class="error">{error}</p></div>
  {:else if lib && lib.clips.length === 0}
    <div class="card empty">
      <h2>No videos yet</h2>
      <p class="muted">Import from your camcorder and they will appear here, sorted by day.</p>
      <div><button class="primary" onclick={goHome}>Go to Import</button></div>
    </div>
  {:else if lib && tab === 'days'}
    {#each days as [key, clips] (key)}
      <section>
        <div class="row day-head">
          <div>
            <h2>{dayLabel(key)}</h2>
            <p class="muted small">{plural(clips.length, 'clip')} · {longDuration(totalMs(clips))}</p>
          </div>
          <div class="spacer"></div>
          {#if selecting}
            <button class="ghost" onclick={() => toggleDay(clips)}>{clips.every((c) => selected.has(c.id)) ? 'Unselect day' : 'Select day'}</button>
          {:else}
            <button class="ghost danger" onclick={() => deleteClips(clips.map((c) => c.id), `all ${plural(clips.length, 'clip')} from ${dayLabel(key)}`)} disabled={job.running}>Delete day…</button>
            <button class="ghost" onclick={() => play(clips)}>▶ Play all</button>
            <button onclick={() => joinClips(clips.map((c) => c.id), shortDate(key))} disabled={job.running || clips.length < 2}>Join this day</button>
          {/if}
        </div>
        <div class="grid">
          {#each clips as c (c.id)}
            <button
              class="tile"
              class:selected={selected.has(c.id)}
              onclick={() => (selecting ? toggle(c.id) : play(clips, c))}
              title={c.sourceName}
            >
              {#if c.thumb}<img src={thumb(c)} alt="" loading="lazy" />{:else}<div class="noimg">{c.video ? '' : 'Not stamped yet'}</div>{/if}
              <span class="meta"><span>{timeLabel(c.recordedAt)}</span><span>{duration(c.durationMs)}</span></span>
              {#if selecting}<span class="check">{selected.has(c.id) ? '✓' : ''}</span>{/if}
              {#if c.timeSource === 'file'}<span class="flag" title="The camera saved no time for this clip; the file date was used.">?</span>{/if}
            </button>
          {/each}
        </div>
      </section>
    {/each}
  {:else if lib && tab === 'calendar'}
    <Calendar
      {days}
      groups={lib.groups}
      busy={job.running}
      onplay={(clips) => play(clips)}
      ongroup={(ids, name) => makeGroup(ids, name)}
      onjoin={(ids, name) => joinClips(ids, name)}
      onadjust={(ids, name) => adjustRange(ids, name)}
      ondelete={(ids, what) => deleteClips(ids, what)}
    />
  {:else if lib && tab === 'groups'}
    {#if lib.groups.length === 0}
      <div class="card empty">
        <h3>No groups yet</h3>
        <p class="muted">Groups collect clips from any days, like a trip or a birthday. The quickest way is <b>Group by dates…</b>: pick the first and last day. To hand-pick clips, choose <b>By day</b> → <b>Select clips</b>, then <b>Make a group</b>.</p>
        <div><button class="primary" onclick={() => (rangeOpen = true)}>Group by dates…</button></div>
      </div>
    {/if}
    {#each lib.groups as g (g.id)}
      {@const clips = groupClips(g)}
      <div class="card group">
        <div class="row">
          <div>
            <h2>{g.name}</h2>
            <p class="muted small">{plural(clips.length, 'clip')} · {longDuration(totalMs(clips))}{clips.length ? ` · ${shortDate(clips[0].recordedAt)}` : ''}</p>
          </div>
          <div class="spacer"></div>
          <button class="ghost" onclick={() => play(clips)} disabled={!clips.length}>▶ Play</button>
          <button onclick={() => joinClips(g.clipIds, g.name)} disabled={job.running || clips.length < 1}>Join into one video</button>
        </div>
        <div class="strip">
          {#each clips.slice(0, 8) as c (c.id)}{#if c.thumb}<img src={thumb(c)} alt="" />{/if}{/each}
          {#if clips.length > 8}<span class="muted">+{clips.length - 8}</span>{/if}
        </div>
        <div class="row small">
          <button class="ghost" onclick={() => editGroup(g)}>Change clips</button>
          <button class="ghost" onclick={() => renameGroup(g)}>Rename</button>
          <button class="ghost danger" onclick={() => deleteGroup(g)}>Delete</button>
        </div>
      </div>
    {/each}
  {:else if lib && tab === 'joined'}
    {#if lib.exports.length === 0}
      <div class="card empty">
        <h3>No joined videos yet</h3>
        <p class="muted">Use <b>Join this day</b> or a group’s <b>Join into one video</b> to make one long video that’s easy to share.</p>
      </div>
    {/if}
    {#each lib.exports as e (e.id)}
      <div class="card row">
        <div>
          <h3>{e.name}</h3>
          <p class="muted small">{plural(e.clipCount, 'clip')} · made {shortDate(e.createdAt)}</p>
        </div>
        <div class="spacer"></div>
        <button class="ghost" onclick={() => lib && (player = { items: [{ src: libraryUrl(lib.root, e.path), title: e.name }], start: 0 })}>▶ Play</button>
        <button onclick={() => api.reveal(e.path)}>Show in folder</button>
      </div>
    {/each}
  {/if}
</div>

{#if selecting}
  <div class="actionbar">
    <span>{editingGroup ? `Editing “${editingGroup.name}” · ` : ''}{plural(selected.size, 'clip')} selected</span>
    <div class="spacer"></div>
    <button class="ghost" onclick={stopSelecting}>Cancel</button>
    {#if editingGroup}
      <button class="primary" onclick={saveGroupClips}>Save group</button>
    {:else}
      <button class="ghost danger" disabled={selected.size === 0 || job.running} onclick={deleteSelected}>Delete…</button>
      <button disabled={selected.size === 0} onclick={() => makeGroup()}>Make a group</button>
      <button class="primary" disabled={selected.size === 0 || job.running} onclick={() => joinClips([...selected], suggestedName || 'My video')}>Join into one video</button>
    {/if}
  </div>
{/if}

{#if dialog}
  <NameDialog title={dialog.title} value={dialog.value} action={dialog.action} hint={dialog.hint} onsubmit={dialog.submit} oncancel={() => (dialog = null)} />
{/if}

{#if rangeOpen}
  <RangeDialog
    {days}
    busy={job.running}
    oncreate={createRangeGroup}
    onjoin={(name, ids) => {
      rangeOpen = false
      runJoin(ids, name)
    }}
    onadjust={adjustRange}
    oncancel={() => (rangeOpen = false)}
  />
{/if}

{#if player}
  <Player
    items={player.items}
    start={player.start}
    onclose={() => (player = null)}
    ondelete={(id) => deleteClips([id], 'this clip')}
  />
{/if}

<style>
  .page { display: flex; flex-direction: column; gap: 1.6rem; padding-bottom: 5rem; }
  .tabs { display: flex; background: var(--panel); border: 1px solid var(--line); border-radius: 10px; padding: 3px; }
  .tabs button { border: none; background: none; padding: 0.4rem 0.9rem; border-radius: 8px; color: var(--muted); }
  .tabs button.active { background: var(--panel-2); color: var(--text); }
  section { display: flex; flex-direction: column; gap: 0.8rem; }
  .day-head { align-items: flex-end; }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(170px, 1fr)); gap: 0.8rem; }
  .tile {
    position: relative;
    padding: 0;
    overflow: hidden;
    aspect-ratio: 4 / 3;
    border-radius: 10px;
    background: #000;
    border: 2px solid transparent;
  }
  .tile:hover:not(:disabled) { border-color: var(--line); background: #000; }
  .tile.selected { border-color: var(--rec); }
  .tile img, .noimg { width: 100%; height: 100%; object-fit: cover; display: grid; place-items: center; color: var(--muted); font-size: 0.85rem; }
  .meta {
    position: absolute;
    inset: auto 0 0 0;
    display: flex;
    justify-content: space-between;
    padding: 1.2rem 0.55rem 0.35rem;
    font-family: var(--display);
    font-size: 1.15rem;
    background: linear-gradient(transparent, rgb(0 0 0 / 0.75));
    text-shadow: 1px 1px 0 #000;
  }
  .check, .flag {
    position: absolute;
    top: 0.4rem;
    width: 1.6rem;
    height: 1.6rem;
    border-radius: 50%;
    display: grid;
    place-items: center;
    font-weight: 700;
  }
  .check { right: 0.4rem; border: 2px solid #fff; background: rgb(0 0 0 / 0.4); }
  .selected .check { background: var(--rec); border-color: var(--rec); }
  .flag { left: 0.4rem; background: var(--amber); color: #000; font-size: 0.85rem; }
  .group { display: flex; flex-direction: column; gap: 0.9rem; }
  .strip { display: flex; gap: 0.4rem; align-items: center; overflow: hidden; }
  .strip img { height: 64px; aspect-ratio: 4 / 3; object-fit: cover; border-radius: 6px; }
  .empty { display: flex; flex-direction: column; gap: 0.7rem; }
  .error { color: var(--rec); }
  .actionbar {
    position: fixed;
    left: 190px;
    right: 0;
    bottom: 0;
    display: flex;
    align-items: center;
    gap: 0.75rem;
    padding: 0.9rem 2.4rem;
    background: var(--panel);
    border-top: 1px solid var(--line);
    z-index: 20;
  }
</style>
