<script lang="ts">
  import { libraryUrl, type Clip } from '../lib/api'
  import { dayLabel, timeLabel } from '../lib/format'

  type Item = { src: string; title: string; subtitle?: string }
  let { items, start = 0, onclose }: { items: Item[]; start?: number; onclose: () => void } = $props()
  let index = $state(0)
  $effect.pre(() => {
    index = start
  })
  const item = $derived(items[index])

  function key(e: KeyboardEvent) {
    if (e.key === 'Escape') onclose()
    if (e.key === 'ArrowRight' && index < items.length - 1) index++
    if (e.key === 'ArrowLeft' && index > 0) index--
  }
</script>

<script lang="ts" module>
  export function clipItems(root: string, clips: Clip[]) {
    return clips
      .filter((c) => c.video)
      .map((c) => ({
        src: libraryUrl(root, c.video!),
        title: timeLabel(c.recordedAt),
        subtitle: dayLabel(c.recordedAt.slice(0, 10)),
      }))
  }
</script>

<svelte:window onkeydown={key} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="overlay" onclick={onclose}>
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="player" onclick={(e) => e.stopPropagation()}>
    <div class="row top">
      <div>
        <h3>{item.title}</h3>
        {#if item.subtitle}<p class="muted small">{item.subtitle}</p>{/if}
      </div>
      <div class="spacer"></div>
      {#if items.length > 1}<span class="muted small">{index + 1} of {items.length}</span>{/if}
      <button class="ghost" onclick={onclose} aria-label="Close">✕</button>
    </div>
    {#key item.src}
      <!-- svelte-ignore a11y_media_has_caption -->
      <video src={item.src} controls autoplay onended={() => index < items.length - 1 && index++}></video>
    {/key}
    {#if items.length > 1}
      <div class="row">
        <button disabled={index === 0} onclick={() => index--}>← Previous</button>
        <div class="spacer"></div>
        <button disabled={index === items.length - 1} onclick={() => index++}>Next →</button>
      </div>
    {/if}
  </div>
</div>

<style>
  .overlay {
    position: fixed;
    inset: 0;
    background: rgb(0 0 0 / 0.8);
    display: grid;
    place-items: center;
    z-index: 50;
    padding: 2rem;
  }
  .player {
    width: min(960px, 100%);
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: var(--radius);
    padding: 1rem 1.2rem 1.2rem;
    display: flex;
    flex-direction: column;
    gap: 0.8rem;
  }
  video { width: 100%; max-height: 70vh; background: #000; border-radius: 8px; }
</style>
