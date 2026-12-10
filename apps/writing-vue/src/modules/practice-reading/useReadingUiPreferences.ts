import { t } from '../../i18n/index.js'
import { computed, nextTick, onBeforeUnmount, ref, shallowRef, watch, type Ref } from 'vue'
import { useTauriPreferences } from '@/composables/useTauriPreferences.js'
import { upsertAnnotation, listAnnotations, deleteAnnotation } from '@/api/enrichment-repository.js'
import { useDraftSaveQueue } from '@/modules/reading-unified/composables/useDraftSaveQueue.js'

const SUITE_AUTO_ADVANCE_STORAGE_KEY = 'suite_auto_advance_after_submit'
type AssetLike = { id?: string | null } | null | undefined

type ReadingUiPreferencesOptions = {
  assetSource: () => AssetLike
  persistenceEnabled?: () => boolean
}

type ReadingNoteScope = {
  assetId: string
  annotationId: string | null
  text: string
  edited: boolean
  loaded: boolean
  loading: Promise<void> | null
  queue: ReturnType<typeof useDraftSaveQueue>
}

/**
 * Reading chrome preferences — Tauri SQLite settings only.
 */
export function useReadingUiPreferences(options: ReadingUiPreferencesOptions) {
  const preferences = useTauriPreferences()
  const settingsPanelOpen = ref(false)
  const notesPanelOpen = ref(false)
  const settingsPanel = ref<HTMLElement | null>(null)
  const notesPanel = ref<HTMLElement | null>(null)
  const notesTextarea = ref<HTMLTextAreaElement | null>(null)
  const notesText = ref('')
  const notesLoadError = ref('')
  const noteScope = shallowRef<ReadingNoteScope | null>(null)
  const notesError = computed(() => noteScope.value?.queue.error.value
    ? t('reading.could-not-save-your-reading-notes')
    : notesLoadError.value)
  const suiteAutoAdvance = ref(true)
  let suppressNotesPersist = false
  let floatingPanelReturnFocus: HTMLElement | null = null

  async function initializeReadingPreferences() {
    await preferences.hydrateStrict()
    const storedSuiteFlow = preferences.get(SUITE_AUTO_ADVANCE_STORAGE_KEY, '')
    if (storedSuiteFlow === 'true' || storedSuiteFlow === 'false') {
      suiteAutoAdvance.value = storedSuiteFlow === 'true'
    }
  }

  function closeFloatingPanels(options: { restoreFocus?: boolean } = {}) {
    const shouldRestoreFocus = options.restoreFocus !== false
      && (settingsPanelOpen.value || notesPanelOpen.value)
    settingsPanelOpen.value = false
    notesPanelOpen.value = false
    if (shouldRestoreFocus) {
      void nextTick(() => {
        if (floatingPanelReturnFocus?.isConnected) floatingPanelReturnFocus.focus()
        floatingPanelReturnFocus = null
      })
    }
  }

  function rememberFloatingPanelReturnFocus() {
    if (typeof document !== 'undefined') {
      floatingPanelReturnFocus = document.activeElement as HTMLElement | null
    }
  }

  function focusFirstPanelControl(panel: HTMLElement | null) {
    const control = panel?.querySelector<HTMLElement>(
      'button:not([disabled]), textarea:not([disabled]), input:not([disabled]), [tabindex]:not([tabindex="-1"])'
    )
    control?.focus()
  }

  function toggleSettingsPanel() {
    if (settingsPanelOpen.value) {
      closeFloatingPanels()
      return
    }
    rememberFloatingPanelReturnFocus()
    closeFloatingPanels({ restoreFocus: false })
    settingsPanelOpen.value = true
    void nextTick(() => focusFirstPanelControl(settingsPanel.value))
  }

  function toggleNotesPanel() {
    if (notesPanelOpen.value) {
      closeFloatingPanels()
      return
    }
    rememberFloatingPanelReturnFocus()
    closeFloatingPanels({ restoreFocus: false })
    notesPanelOpen.value = true
    void nextTick(() => notesTextarea.value?.focus?.())
  }

  function handleFloatingPanelKeydown(event: KeyboardEvent, panel: HTMLElement | null) {
    if (event.key === 'Escape') {
      event.preventDefault()
      event.stopPropagation()
      closeFloatingPanels()
      return
    }
    if (event.key !== 'Tab' || !panel) return
    const focusable = Array.from(panel.querySelectorAll<HTMLElement>(
      'button:not([disabled]), textarea:not([disabled]), input:not([disabled]), [tabindex]:not([tabindex="-1"])'
    )).filter((element) => !element.hidden)
    if (focusable.length < 2) return
    const currentIndex = focusable.indexOf(document.activeElement as HTMLElement)
    const targetIndex = event.shiftKey
      ? (currentIndex <= 0 ? focusable.length - 1 : currentIndex - 1)
      : (currentIndex < 0 || currentIndex === focusable.length - 1 ? 0 : currentIndex + 1)
    event.preventDefault()
    focusable[targetIndex].focus()
  }

  function handleSettingsDialogKeydown(event: KeyboardEvent) {
    if (!settingsPanelOpen.value) return
    handleFloatingPanelKeydown(event, settingsPanel.value)
  }

  // `notesPanel` wraps the notes drawer and the editor; only the editor is the
  // modal dialog. Trapping Tab over the whole wrapper let focus walk into the
  // drawer's buttons (closed and off-screen, or open and behind the modal).
  function handleNotesDialogKeydown(event: KeyboardEvent) {
    if (!notesPanelOpen.value) return
    const dialog = notesPanel.value?.querySelector<HTMLElement>('[role="dialog"]') ?? null
    handleFloatingPanelKeydown(event, dialog)
  }

  function setSuiteAutoAdvance(value: unknown) {
    suiteAutoAdvance.value = Boolean(value)
    preferences.set(SUITE_AUTO_ADVANCE_STORAGE_KEY, String(suiteAutoAdvance.value))
  }

  function showReadingNote(text: string) {
    suppressNotesPersist = true
    notesText.value = text
    suppressNotesPersist = false
  }

  function ensureReadingNoteLoaded(scope: ReadingNoteScope) {
    if (scope.loaded) return Promise.resolve()
    if (!scope.loading) {
      scope.loading = listAnnotations(scope.assetId, null).then(({ items }) => {
        const current = (items || []).filter(item => item.kind === 'note' && !item.attemptId).at(-1)
        scope.annotationId = current?.id ? String(current.id) : null
        scope.loaded = true
        if (noteScope.value === scope) {
          notesLoadError.value = ''
          if (!scope.edited) showReadingNote(String(current?.noteText || '').trim())
        }
      }).finally(() => { scope.loading = null })
    }
    return scope.loading
  }

  async function saveReadingNote(scope: ReadingNoteScope) {
    const text = scope.text
    await ensureReadingNoteLoaded(scope)
    if (!text.trim()) {
      if (scope.annotationId) await deleteAnnotation(scope.annotationId, scope.assetId, null)
      scope.annotationId = null
      return
    }
    scope.annotationId ??= `reading-note-${crypto.randomUUID()}`
    const { annotation } = await upsertAnnotation({
      id: scope.annotationId,
      assetId: scope.assetId,
      attemptId: null,
      scope: 'note',
      kind: 'note',
      noteText: text,
      anchor: { text: 'reading-note', occurrence: 0 }
    })
    scope.annotationId = annotation?.id || scope.annotationId
  }

  function loadReadingNotes() {
    const assetId = String(options.assetSource()?.id || '')
    if (!assetId || options.persistenceEnabled?.() === false || noteScope.value?.assetId === assetId) return
    const scope: ReadingNoteScope = {
      assetId, annotationId: null, text: '', edited: false, loaded: false, loading: null,
      queue: useDraftSaveQueue(() => saveReadingNote(scope), 300)
    }
    noteScope.value = scope
    notesLoadError.value = ''
    showReadingNote('')
    void ensureReadingNoteLoaded(scope).catch(error => {
      if (noteScope.value === scope) notesLoadError.value = t('reading.could-not-load-reading-notes')
      console.warn('load reading notes failed', error)
    })
  }

  function flushReadingNotes() {
    return noteScope.value?.queue.flush() ?? Promise.resolve(true)
  }

  function clearReadingNotesDraft() {
    void flushReadingNotes()
    noteScope.value = null
    showReadingNote('')
    notesLoadError.value = ''
  }

  watch(notesText, (text) => {
    const scope = noteScope.value
    if (!scope || suppressNotesPersist || options.persistenceEnabled?.() === false) return
    scope.text = text
    scope.edited = true
    scope.queue.schedule()
  }, { flush: 'sync' })

  onBeforeUnmount(clearReadingNotesDraft)

  return {
    settingsPanelOpen,
    notesPanelOpen,
    settingsPanel: settingsPanel as Ref<HTMLElement | null>,
    notesPanel: notesPanel as Ref<HTMLElement | null>,
    notesTextarea: notesTextarea as Ref<HTMLTextAreaElement | null>,
    notesText,
    notesError,
    suiteAutoAdvance,
    initializeReadingPreferences,
    toggleSettingsPanel,
    toggleNotesPanel,
    handleSettingsDialogKeydown,
    handleNotesDialogKeydown,
    closeFloatingPanels,
    setSuiteAutoAdvance,
    loadReadingNotes,
    flushReadingNotes,
    clearReadingNotesDraft
  }
}

export default useReadingUiPreferences
