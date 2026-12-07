// App updates: installed copies check GitHub Releases for a newer signed
// version. Development builds have no update address, so they never update.
import { check, type Update } from '@tauri-apps/plugin-updater'
import { relaunch } from '@tauri-apps/plugin-process'

type State = 'idle' | 'checking' | 'latest' | 'downloading' | 'error'

class Updates {
  available = $state<Update | null>(null)
  state = $state<State>('idle')
  error = $state('')
  fraction = $state(0)
  readonly supported = import.meta.env.PROD

  async check() {
    if (!this.supported || this.state === 'checking' || this.state === 'downloading') return
    this.state = 'checking'
    try {
      this.available = await check({ timeout: 30_000 })
      this.state = this.available ? 'idle' : 'latest'
    } catch (e) {
      this.state = 'error'
      this.error = String(e)
    }
  }

  async install() {
    const u = this.available
    if (!u) return
    this.state = 'downloading'
    this.fraction = 0
    let total = 0
    let got = 0
    try {
      await u.downloadAndInstall((ev) => {
        if (ev.event === 'Started') total = ev.data.contentLength ?? 0
        else if (ev.event === 'Progress') {
          got += ev.data.chunkLength
          if (total) this.fraction = got / total
        }
      })
      await relaunch()
    } catch (e) {
      this.state = 'error'
      this.error = String(e)
    }
  }
}

export const updates = new Updates()
