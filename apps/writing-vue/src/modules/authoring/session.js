// Undo history and autosave of the paper being edited. No framework here.

/** Snapshots of the paper; edits sharing a `key` in a row are one step. */
export function createHistory(initial, limit = 100) {
  let present = initial
  let past = []
  let future = []
  let lastKey = null
  return {
    get paper() { return present },
    get canUndo() { return past.length > 0 },
    get canRedo() { return future.length > 0 },
    push(next, key) {
      if (next === present) return present
      if (!key || key !== lastKey) past = [...past, present].slice(-limit)
      present = next
      future = []
      lastKey = key || null
      return present
    },
    seal() { lastKey = null },
    undo() {
      if (past.length) {
        future.push(present)
        present = past.pop()
        lastKey = null
      }
      return present
    },
    redo() {
      if (future.length) {
        past.push(present)
        present = future.pop()
        lastKey = null
      }
      return present
    }
  }
}

/**
 * Saves the whole paper after a pause, one save at a time.
 * `send(revision, paper)` resolves to the stored exam, with its new `revision`.
 * Status: saved, dirty, saving, failed or conflict.
 */
export function createSaver({ paper, revision, send, onStatus = () => {}, onSaved = () => {}, delay = 800 }) {
  let latest = paper
  let saved = paper
  let status = 'saved'
  let error = null
  let timer = null
  let inFlight = null

  function set(next) {
    status = next
    onStatus(next, error)
  }

  function schedule() {
    clearTimeout(timer)
    timer = setTimeout(flush, delay)
  }

  async function sendLatest() {
    const sending = latest
    set('saving')
    try {
      const result = await send(revision, sending)
      revision = result.revision
      saved = sending
      error = null
      onSaved(result)
      return true
    } catch (failure) {
      error = failure
      set(failure?.code === 'authoring.conflict' ? 'conflict' : 'failed')
      return false
    } finally {
      inFlight = null
    }
  }

  /** True once everything typed so far is stored. */
  async function flush() {
    clearTimeout(timer)
    for (;;) {
      if (inFlight) {
        await inFlight
        continue
      }
      const conflict = status === 'conflict'
      if (latest === saved) {
        if (!conflict) set('saved')
        return true
      }
      if (conflict) return false
      inFlight = sendLatest()
      if (!await inFlight) return false
    }
  }

  return {
    get status() { return status },
    get revision() { return revision },
    change(next) {
      latest = next
      if (status === 'conflict') return
      if (!inFlight) set(latest === saved ? 'saved' : 'dirty')
      schedule()
    },
    flush,
    /** Someone else saved first: keep our paper and write it over theirs. */
    overwrite(theirRevision) {
      revision = theirRevision
      saved = null
      set('dirty')
      return flush()
    },
    /** Takes the stored paper over ours (reload). */
    reset(next, nextRevision) {
      clearTimeout(timer)
      latest = saved = next
      revision = nextRevision
      error = null
      set('saved')
    },
    /**
     * Stores everything, then runs `send(revision)`; no save goes out meanwhile.
     * Only what was stored beforehand counts as saved, so a paper changed during
     * the request stays dirty and is saved after it.
     * Resolves to null when the paper could not be stored first.
     */
    async publish(send) {
      if (!await flush()) return null
      let release
      inFlight = new Promise((resolve) => { release = resolve })
      try {
        const result = await send(revision)
        revision = result.revision
        return result
      } catch (failure) {
        if (failure?.code === 'authoring.conflict') {
          error = failure
          set('conflict')
        }
        throw failure
      } finally {
        inFlight = null
        release()
        if (latest !== saved && status !== 'conflict') {
          set('dirty')
          schedule()
        }
      }
    },
    stop() { clearTimeout(timer) }
  }
}
