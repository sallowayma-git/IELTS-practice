import { computed, ref } from 'vue'
import { t } from '../../i18n/index.js'

/**
 * Building a set, for every subject: one setup dialog, then either a random set
 * or one card picked per part in the library.
 *
 * `start({ mode, scope, picks })` opens the set; `picks` is empty for a random one.
 */
export function useSuiteSetup({
  parts, partOf, eligible = () => true, modes = [], scopes = [], blocker = () => '',
  restore = () => ({}), start, onCustom = () => {}, onCancel = () => {}
}) {
  const open = ref(false)
  const method = ref('random')
  const scope = ref('all')
  const mode = ref(modes[0]?.value || '')
  const busy = ref(false)
  const error = ref('')
  // null, or the part picks while the learner is building a set in the library.
  const draft = ref(null)
  const blocked = computed(blocker)
  const picks = computed(() => draft.value || {})
  const ready = computed(() => parts.every(part => picks.value[part]))

  function openSelector() {
    if (busy.value) return
    const saved = restore()
    method.value = saved.method || method.value
    scope.value = saved.scope || scope.value
    mode.value = saved.mode || mode.value
    error.value = ''
    open.value = true
  }

  function close() {
    if (!busy.value) open.value = false
  }

  function submit() {
    if (busy.value || blocked.value) return
    if (method.value !== 'custom') return run([])
    draft.value ||= {}
    error.value = ''
    open.value = false
    onCustom()
  }

  function pick(card) {
    if (busy.value || !draft.value || !eligible(card)) return
    draft.value = { ...draft.value, [partOf(card)]: card }
  }

  function pickLabel(card) {
    const part = partOf(card)
    const picked = picks.value[part]
    if (picked?.id === card.id) return t('reading.selected')
    return picked ? t('reading.replace', { p0: part }) : t('reading.select-this-passage')
  }

  function remove(part) {
    if (busy.value || !draft.value) return
    const next = { ...draft.value }
    delete next[part]
    draft.value = next
  }

  function cancel() {
    if (busy.value) return
    draft.value = null
    error.value = ''
    onCancel()
  }

  function confirm() {
    if (ready.value) return run(parts.map(part => draft.value[part]))
  }

  async function run(chosen) {
    if (busy.value) return
    busy.value = true
    error.value = ''
    try {
      await start({ mode: mode.value, scope: scope.value, picks: chosen })
      draft.value = null
      open.value = false
    } catch (failure) {
      error.value = failure?.message || String(failure)
    } finally {
      busy.value = false
    }
  }

  // v-bind/v-on bundles for LibrarySuiteSetup and LibrarySuiteSelection.
  const dialogProps = computed(() => ({
    open: open.value, method: method.value, scope: scope.value, mode: mode.value, scopes, modes,
    blocker: blocked.value, busy: busy.value, error: error.value
  }))
  const dialogEvents = {
    close, confirm: submit,
    'update:method': value => { method.value = value },
    'update:scope': value => { scope.value = value },
    'update:mode': value => { mode.value = value }
  }
  const barProps = computed(() => ({ parts, picks: picks.value, ready: ready.value, busy: busy.value }))
  const barEvents = { remove, cancel, confirm }

  return {
    open, method, scope, mode, busy, error, draft, picks, ready, blocker: blocked,
    openSelector, close, submit, pick, pickLabel, remove, cancel, confirm,
    dialogProps, dialogEvents, barProps, barEvents
  }
}
