// The one running task (import, stamping, joining, backup), shared by every screen.
import { Channel } from '@tauri-apps/api/core'
import { api, type JobMsg } from './api'

class Job {
  running = $state(false)
  title = $state('')
  stage = $state('')
  fraction = $state(0)
  label = $state('')
  warnings = $state<string[]>([])
  result = $state<{ ok: boolean; message: string; title: string } | null>(null)
  /** Bumped whenever a task finishes, so screens know to reload. */
  generation = $state(0)

  run(title: string, start: (ch: Channel<JobMsg>) => Promise<void>): Promise<boolean> {
    if (this.running) return Promise.resolve(false)
    Object.assign(this, { running: true, title, stage: '', fraction: 0, label: '', warnings: [], result: null })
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
        } else if (e.kind === 'progress') {
          this.fraction = e.fraction
          if (e.label) this.label = e.label
        } else if (e.kind === 'warning') {
          this.warnings.push(e.message)
        }
      }
      start(ch).catch((e) => finish(false, String(e)))
    })
  }

  cancel() {
    api.cancelJob()
  }

  dismiss() {
    this.result = null
  }
}

export const job = new Job()
