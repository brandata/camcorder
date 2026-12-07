<script lang="ts">
  import type { Clip, Group } from '../lib/api'
  import { longDuration, plural, rangeName, shortDate } from '../lib/format'

  type Day = [key: string, clips: Clip[]]
  let {
    days,
    groups,
    busy = false,
    onplay,
    ongroup,
    onjoin,
    onadjust,
    ondelete,
  }: {
    days: Day[]
    groups: Group[]
    busy?: boolean
    onplay: (clips: Clip[]) => void
    ongroup: (ids: number[], name: string) => void
    onjoin: (ids: number[], name: string) => void
    onadjust: (ids: number[], name: string) => void
    ondelete: (ids: number[], what: string) => Promise<boolean>
  } = $props()

  const byDay = $derived(new Map(days))
  const allKeys = $derived([...byDay.keys()].sort())
  const years = $derived.by(() => {
    const m = new Map<number, number>()
    for (const [k, clips] of days) m.set(+k.slice(0, 4), (m.get(+k.slice(0, 4)) ?? 0) + clips.length)
    return [...m.entries()].sort((a, b) => b[0] - a[0])
  })
  let year = $state(0)
  $effect.pre(() => {
    if (!years.some(([y]) => y === year) && years.length) year = years[0][0]
  })

  const grouped = $derived.by(() => {
    const ids = new Set(groups.flatMap((g) => g.clipIds))
    return new Set(days.filter(([, c]) => c.some((x) => ids.has(x.id))).map(([k]) => k))
  })

  const minutes = (k: string) => (byDay.get(k) ?? []).reduce((s, c) => s + (c.durationMs ?? 0), 0) / 60000
  const level = (k: string) => {
    const m = minutes(k)
    return m >= 20 ? 3 : m >= 5 ? 2 : 1
  }

  const pad = (n: number) => String(n).padStart(2, '0')
  const keyOf = (y: number, m: number, d: number) => `${y}-${pad(m + 1)}-${pad(d)}`
  const monthName = (m: number) => new Date(2000, m, 1).toLocaleDateString(undefined, { month: 'long' })
  const weekdays = Array.from({ length: 7 }, (_, i) =>
    new Date(2000, 0, 2 + i).toLocaleDateString(undefined, { weekday: 'narrow' }),
  )
  function cells(y: number, m: number): (string | null)[] {
    const first = new Date(y, m, 1).getDay()
    const count = new Date(y, m + 1, 0).getDate()
    return [...Array(first).fill(null), ...Array.from({ length: count }, (_, i) => keyOf(y, m, i + 1))]
  }

  // ---- selection: click, shift-click and drag all work on days with footage ----
  let selected = $state<Set<string>>(new Set())
  let anchor = $state<string | null>(null)
  let drag = $state<{ start: string; base: Set<string>; add: boolean } | null>(null)

  const between = (a: string, b: string) => {
    const [lo, hi] = a < b ? [a, b] : [b, a]
    return allKeys.filter((k) => k >= lo && k <= hi)
  }

  function down(k: string, e: PointerEvent) {
    if (e.button !== 0) return
    e.preventDefault()
    if (e.shiftKey && anchor) {
      selected = new Set([...selected, ...between(anchor, k)])
      return
    }
    const add = !selected.has(k)
    drag = { start: k, base: new Set(selected), add }
    apply(k)
  }
  function enter(k: string) {
    if (drag) apply(k)
  }
  function apply(k: string) {
    if (!drag) return
    const next = new Set(drag.base)
    for (const d of between(drag.start, k)) drag.add ? next.add(d) : next.delete(d)
    selected = next
  }
  function up() {
    if (drag) anchor = drag.start
    drag = null
  }

  function toggleMonth(y: number, m: number) {
    const keys = allKeys.filter((k) => k.startsWith(`${y}-${pad(m + 1)}`))
    const all = keys.every((k) => selected.has(k))
    const next = new Set(selected)
    for (const k of keys) all ? next.delete(k) : next.add(k)
    selected = next
  }
  function selectYear() {
    selected = new Set([...selected, ...allKeys.filter((k) => k.startsWith(String(year)))])
  }

  const sel = $derived([...selected].sort())
  const selClips = $derived(sel.flatMap((k) => byDay.get(k) ?? []))
  const ids = $derived(selClips.map((c) => c.id))
  const selMs = $derived(selClips.reduce((s, c) => s + (c.durationMs ?? 0), 0))
  const name = $derived(sel.length ? rangeName(sel[0], sel[sel.length - 1]) : '')
  const yearHas = (y: number, m: number) => allKeys.some((k) => k.startsWith(`${y}-${pad(m + 1)}`))
</script>

<svelte:window onpointerup={up} />

<div class="cal">
  <div class="row years">
    {#each years as [y, n] (y)}
      <button class:active={y === year} onclick={() => (year = y)}>{y} <span class="muted small">{n}</span></button>
    {/each}
  </div>

  <div class="row hint">
    <p class="muted small">Click a day to select it. Drag across days, or click one then shift-click another, to select a range. Click a month name for the whole month.</p>
    <div class="spacer"></div>
    <button class="ghost" onclick={selectYear}>Select all of {year}</button>
  </div>

  <div class="months">
    {#each Array.from({ length: 12 }, (_, m) => m) as m (m)}
      <div class="month" class:empty={!yearHas(year, m)}>
        <button class="mname" onclick={() => toggleMonth(year, m)} disabled={!yearHas(year, m)}>{monthName(m)}</button>
        <div class="days">
          {#each weekdays as w}<span class="wd">{w}</span>{/each}
          {#each cells(year, m) as k, i (k ?? `pad${i}`)}
            {#if !k}
              <span></span>
            {:else if byDay.has(k)}
              <button
                class="day has l{level(k)}"
                class:sel={selected.has(k)}
                class:grouped={grouped.has(k)}
                title="{shortDate(k)} · {plural(byDay.get(k)!.length, 'clip')} · {longDuration(minutes(k) * 60000)}"
                onpointerdown={(e) => down(k, e)}
                onpointerenter={() => enter(k)}
                ondblclick={() => onplay(byDay.get(k)!)}
              >{+k.slice(8)}</button>
            {:else}
              <span class="day">{+k.slice(8)}</span>
            {/if}
          {/each}
        </div>
      </div>
    {/each}
  </div>

  <div class="row legend small muted">
    <span class="sw l1"></span> a few minutes
    <span class="sw l2"></span> 5+ min
    <span class="sw l3"></span> 20+ min
    <span class="dot"></span> in a group · double-click a day to play it
  </div>
</div>

{#if sel.length}
  <div class="actionbar">
    <span>
      <b>{plural(sel.length, 'day')}</b> · {plural(ids.length, 'clip')} · {longDuration(selMs)}
      <span class="muted small">{sel.length > 1 ? `${shortDate(sel[0])} – ${shortDate(sel[sel.length - 1])}` : shortDate(sel[0])}</span>
    </span>
    <div class="spacer"></div>
    <button class="ghost" onclick={() => (selected = new Set())}>Clear</button>
    <button
      class="ghost danger"
      disabled={busy}
      onclick={async () => {
        if (await ondelete(ids, `${plural(ids.length, 'clip')} from ${plural(sel.length, 'day')}`)) selected = new Set()
      }}>Delete…</button>
    <button class="ghost" onclick={() => onadjust(ids, name)}>Adjust clips…</button>
    <button onclick={() => ongroup(ids, name)}>Make a group</button>
    <button class="primary" disabled={busy} onclick={() => onjoin(ids, name)}>Join into one video</button>
  </div>
{/if}

<style>
  .cal { display: flex; flex-direction: column; gap: 1rem; }
  .years { flex-wrap: wrap; gap: 0.4rem; }
  .years button { padding: 0.35rem 0.75rem; font-family: var(--display); font-size: 1.25rem; }
  .years button.active { border-color: var(--rec); background: #3a2420; }
  .hint { align-items: flex-start; }
  .months { display: grid; grid-template-columns: repeat(auto-fill, minmax(215px, 1fr)); gap: 1rem; }
  .month { background: var(--panel); border: 1px solid var(--line); border-radius: 12px; padding: 0.7rem 0.8rem 0.8rem; }
  .month.empty { opacity: 0.45; }
  .mname {
    background: none;
    border: none;
    padding: 0 0 0.4rem;
    font-family: var(--display);
    font-size: 1.35rem;
    color: var(--text);
  }
  .mname:hover:not(:disabled) { background: none; color: var(--amber); }
  .days { display: grid; grid-template-columns: repeat(7, 1fr); gap: 3px; touch-action: none; }
  .wd { text-align: center; font-size: 0.72rem; color: var(--muted); padding-bottom: 2px; }
  .day {
    aspect-ratio: 1;
    display: grid;
    place-items: center;
    font-size: 0.8rem;
    border-radius: 6px;
    color: #6f675c;
    padding: 0;
    border: 1px solid transparent;
    position: relative;
  }
  button.day { color: var(--text); font-weight: 600; }
  .l1 { background: rgb(255 165 58 / 0.22); }
  .l2 { background: rgb(255 165 58 / 0.45); }
  .l3 { background: rgb(255 120 50 / 0.7); }
  button.day:hover:not(:disabled) { border-color: var(--amber); }
  button.day.sel { background: var(--rec); border-color: #fff; color: #fff; }
  .grouped::after, .dot {
    content: '';
    position: absolute;
    bottom: 2px;
    width: 4px;
    height: 4px;
    border-radius: 50%;
    background: var(--text);
  }
  .legend { gap: 0.4rem; flex-wrap: wrap; }
  .sw { width: 14px; height: 14px; border-radius: 4px; display: inline-block; margin-left: 0.6rem; }
  .dot { position: static; display: inline-block; margin-left: 0.6rem; }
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
