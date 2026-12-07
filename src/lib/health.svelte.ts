// Backup-drive and library-check state, refreshed in the background so the
// app can say "your backup drive is connected" the moment it's plugged in.
import { api, type Health } from './api'
import { job } from './job.svelte'

const EVERY_MS = 15_000

class HealthStore {
  data = $state<Health | null>(null)
  private timer: ReturnType<typeof setInterval> | undefined
  private busy = false

  start() {
    if (this.timer) return
    this.refresh()
    this.timer = setInterval(() => this.refresh(), EVERY_MS)
  }

  async refresh() {
    if (this.busy || job.running) return
    this.busy = true
    try {
      const h = await api.health()
      if (h) this.data = h
    } catch {
      // Library folder unavailable etc.: keep the last known state.
    } finally {
      this.busy = false
    }
  }
}

export const health = new HealthStore()

/** Whole days since a local timestamp like "2026-12-07T14:06:11.123". */
export function daysSince(ts: string | null | undefined): number | null {
  if (!ts) return null
  return Math.floor((Date.now() - new Date(ts).getTime()) / 86_400_000)
}

export function ago(ts: string | null | undefined): string {
  const d = daysSince(ts)
  if (d === null) return 'never'
  if (d <= 0) return 'today'
  if (d === 1) return 'yesterday'
  if (d < 60) return `${d} days ago`
  return `${Math.round(d / 30)} months ago`
}
