<script lang="ts">
  import { job } from '../lib/job.svelte'
</script>

{#if job.running}
  <div class="card job">
    <div class="row">
      <span class="rec-dot blink"></span>
      <h2>{job.stage || job.title}…</h2>
      <div class="spacer"></div>
      <span class="pct">{Math.round(job.fraction * 100)}%</span>
    </div>
    <div class="bar"><span style:width="{job.fraction * 100}%"></span></div>
    <div class="row">
      <p class="muted">{job.label || 'Starting…'}{#if job.eta} · {job.eta}{/if}</p>
      <div class="spacer"></div>
      <button onclick={() => job.cancel()}>Stop</button>
    </div>
    {#if job.warnings.length}
      <p class="warn small">{job.warnings.length} problem{job.warnings.length === 1 ? '' : 's'} so far — details when finished.</p>
    {/if}
  </div>
{:else if job.result}
  <div class="card job" class:failed={!job.result.ok}>
    <h2>{job.result.ok ? 'Done' : job.result.message === 'Stopped.' ? 'Stopped' : 'That didn’t work'}</h2>
    <p>{job.result.message}</p>
    {#if job.warnings.length}
      <details>
        <summary class="small">Show {job.warnings.length} problem{job.warnings.length === 1 ? '' : 's'}</summary>
        <ul class="small muted">{#each job.warnings as w}<li>{w}</li>{/each}</ul>
      </details>
    {/if}
  </div>
{/if}

<style>
  .job { display: flex; flex-direction: column; gap: 1rem; }
  .pct { font-family: var(--display); font-size: 2rem; }
  .bar { height: 14px; background: var(--bg); border: 1px solid var(--line); border-radius: 7px; overflow: hidden; }
  .bar span { display: block; height: 100%; background: linear-gradient(90deg, var(--rec), var(--amber)); transition: width 0.3s; }
  .warn { color: var(--amber); }
  .failed { border-color: var(--rec); }
  details ul { margin: 0.5rem 0 0; padding-left: 1.2rem; max-height: 10rem; overflow-y: auto; user-select: text; -webkit-user-select: text; }
</style>
