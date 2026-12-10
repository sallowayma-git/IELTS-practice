import { t, formatUiError } from '@/i18n/index.js'
import { computed, inject, provide, reactive } from 'vue'

const CONFIRM_KEY = Symbol('settings-confirm')

const IDLE = {
  visible: false,
  title: '',
  message: '',
  keyword: '',
  input: '',
  get confirmLabel() { return t('settings.confirm') },
  danger: true,
  busy: false,
  error: '',
  onConfirm: null,
  // Focus goes back here on close: the control that opened the dialog, or whatever `returnFocus()` names.
  opener: null,
  returnFocus: null
}

/**
 * The page owns the one confirm dialog; cards and dialogs ask it through
 * `useSettingsConfirm()`. `onConfirm` runs while the dialog stays open: a throw
 * keeps it open with the message, success closes it.
 */
export function provideSettingsConfirm() {
  const state = reactive({ ...IDLE })
  const ready = computed(() => !state.busy && (!state.keyword || state.input === state.keyword))

  const reset = () => Object.assign(state, IDLE)

  // Dismissing mid-run would hide a restore or clear that is still executing.
  function close() {
    if (!state.busy) reset()
  }

  function open(options) {
    Object.assign(state, IDLE, { opener: document.activeElement }, options, { visible: true })
  }

  async function execute() {
    if (!ready.value || !state.onConfirm) return
    state.busy = true
    state.error = ''
    try {
      await state.onConfirm()
      reset()
    } catch (error) {
      state.busy = false
      state.error = formatUiError(error)
    }
  }

  provide(CONFIRM_KEY, open)
  return { state, ready, close, execute }
}

export function useSettingsConfirm() {
  const open = inject(CONFIRM_KEY, null)
  if (!open) throw new Error('useSettingsConfirm needs a SettingsPage ancestor')
  return open
}
