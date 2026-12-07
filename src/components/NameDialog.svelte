<script lang="ts">
  let {
    title,
    value = '',
    action = 'Save',
    hint = '',
    onsubmit,
    oncancel,
  }: { title: string; value?: string; action?: string; hint?: string; onsubmit: (v: string) => void; oncancel: () => void } = $props()
  let text = $state('')
  $effect.pre(() => {
    text = value
  })
  function submit(e: SubmitEvent) {
    e.preventDefault()
    if (text.trim()) onsubmit(text.trim())
  }
</script>

<svelte:window onkeydown={(e) => e.key === 'Escape' && oncancel()} />

<div class="overlay">
  <form class="card" onsubmit={submit}>
    <h3>{title}</h3>
    <!-- svelte-ignore a11y_autofocus -->
    <input type="text" bind:value={text} autofocus />
    {#if hint}<p class="muted small">{hint}</p>{/if}
    <div class="row">
      <div class="spacer"></div>
      <button type="button" class="ghost" onclick={oncancel}>Cancel</button>
      <button type="submit" class="primary" disabled={!text.trim()}>{action}</button>
    </div>
  </form>
</div>

<style>
  .overlay { position: fixed; inset: 0; background: rgb(0 0 0 / 0.6); display: grid; place-items: center; z-index: 60; }
  form { width: min(440px, 90vw); display: flex; flex-direction: column; gap: 0.9rem; }
</style>
