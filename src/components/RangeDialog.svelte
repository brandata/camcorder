<script lang="ts">
  import type { Clip } from '../lib/api'
  import { dayOption, longDuration, plural, rangeName } from '../lib/format'

  type Day = [key: string, clips: Clip[]]
  let {
    days,
    busy = false,
    oncreate,
    onjoin,
    onadjust,
    oncancel,
  }: {
    /** Days with clips, any order. */
    days: Day[]
    busy?: boolean
    oncreate: (name: string, ids: number[]) => void
    onjoin: (name: string, ids: number[]) => void
    onadjust: (ids: number[], name: string) => void
    oncancel: () => void
  } = $props()

  const asc = $derived([...days].sort((a, b) => a[0].localeCompare(b[0])))
  let from = $state('')
  let to = $state('')
  let name = $state('')
  let nameEdited = $state(false)

  // Start on the most recent day.
  $effect.pre(() => {
    if (!from && asc.length) from = to = asc[asc.length - 1][0]
  })
  // Keep the range the right way round, whichever end moved.
  function setFrom(v: string) {
    from = v
    if (to < v) to = v
  }
  function setTo(v: string) {
    to = v
    if (from > v) from = v
  }

  const inRange = $derived(asc.filter(([k]) => k >= from && k <= to))
  const ids = $derived(inRange.flatMap(([, clips]) => clips.map((c) => c.id)))
  const ms = $derived(inRange.flatMap(([, c]) => c).reduce((s, c) => s + (c.durationMs ?? 0), 0))
  $effect(() => {
    if (!nameEdited && from && to) name = rangeName(from, to)
  })
</script>

<svelte:window onkeydown={(e) => e.key === 'Escape' && oncancel()} />

<div class="overlay">
  <div class="card dialog">
    <h3>Group by dates</h3>
    <div class="grid">
      <label for="from">From</label>
      <select id="from" value={from} onchange={(e) => setFrom(e.currentTarget.value)}>
        {#each asc as [k, clips] (k)}<option value={k}>{dayOption(k)} · {plural(clips.length, 'clip')}</option>{/each}
      </select>
      <label for="to">To</label>
      <select id="to" value={to} onchange={(e) => setTo(e.currentTarget.value)}>
        {#each asc as [k, clips] (k)}<option value={k}>{dayOption(k)} · {plural(clips.length, 'clip')}</option>{/each}
      </select>
      <label for="name">Name</label>
      <input id="name" type="text" bind:value={name} oninput={() => (nameEdited = true)} />
    </div>
    <p class="summary">
      {plural(ids.length, 'clip')} from {plural(inRange.length, 'day')} · {longDuration(ms)}
      <span class="muted small">(both days included)</span>
    </p>
    <div class="row">
      <button class="ghost" onclick={() => onadjust(ids, name.trim())} disabled={!ids.length}>Adjust clips…</button>
      <div class="spacer"></div>
      <button class="ghost" onclick={oncancel}>Cancel</button>
      <button onclick={() => onjoin(name.trim(), ids)} disabled={!ids.length || !name.trim() || busy}>Join into one video</button>
      <button class="primary" onclick={() => oncreate(name.trim(), ids)} disabled={!ids.length || !name.trim()}>Create group</button>
    </div>
  </div>
</div>

<style>
  .overlay { position: fixed; inset: 0; background: rgb(0 0 0 / 0.6); display: grid; place-items: center; z-index: 60; }
  .dialog { width: min(620px, 92vw); display: flex; flex-direction: column; gap: 1rem; }
  .grid { display: grid; grid-template-columns: auto 1fr; gap: 0.7rem 1rem; align-items: center; }
  select {
    font: inherit;
    color: var(--text);
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: 8px;
    padding: 0.5rem 0.6rem;
  }
  .summary { font-size: 1.05rem; }
</style>
