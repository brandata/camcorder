// The one running task (import, stamping, joining, backup), shared by every screen.
import { Channel } from '@tauri-apps/api/core'
import { api, type JobMsg } from './api'

class Job {
  running = $state(false)
  title = $state('')
  stage = $state('')
  fraction = $state(0)
  label = $state('')
  /** Rough time left for the current stage, e.g. "about 18 min left". */
  eta = $state('')
  private stageStart = 0
  private etaShownAt = 0
  warnings = $state<string[]>([])
  result = $state<{ ok: boolean; message: string; title: string } | null>(null)
  /** Bumped whenever a task finishes, so screens know to reload. */
  generation = $state(0)

  run(title: string, start: (ch: Channel<JobMsg>) => Promise<void>): Promise<boolean> {
    if (this.running) return Promise.resolve(false)
    Object.assign(this, { running: true, title, stage: '', fraction: 0, label: '', eta: '', warnings: [], result: null })
    return new Promise((resolve) => {
      const ch = new Channel<JobMsg>()
      const finish = (ok: boolean, message: string) => {
        this.running = false
        this.result = { ok, message, title }
        this.generation++
        resolve(ok)
      }
      ch.onmessage = (m) => {
        if (m.kind === 'done') return finish(true, m.summary)
        if (m.kind === 'failed') return finish(false, m.message)
        const e = m.event
        if (e.kind === 'stage') {
          this.stage = e.name
          this.fraction = 0
          this.label = ''
          this.eta = ''
          this.stageStart = performance.now()
          this.etaShownAt = 0
        } else if (e.kind === 'progress') {
          this.fraction = e.fraction
          if (e.label) this.label = e.label
          this.updateEta()
        } else if (e.kind === 'warning') {
          this.warnings.push(e.message)
        }
      }
      start(ch).catch((e) => finish(false, String(e)))
    })
  }

  // Estimate from the stage's average speed; refresh at most every 5 s so it doesn't jitter.
  private updateEta() {
    const now = performance.now()
    const elapsed = (now - this.stageStart) / 1000
    if (this.fraction < 0.02 || elapsed < 10 || now - this.etaShownAt < 5000) return
    this.etaShownAt = now
    const left = (elapsed * (1 - this.fraction)) / this.fraction
    this.eta =
      left < 60 ? 'less than a minute left'
      : left < 3600 ? `about ${Math.round(left / 60)} min left`
      : `about ${Math.floor(left / 3600)} h ${Math.round((left % 3600) / 60)} min left`
  }

  cancel() {
    api.cancelJob()
  }

  dismiss() {
    this.result = null
  }
}

export const job = new Job()
