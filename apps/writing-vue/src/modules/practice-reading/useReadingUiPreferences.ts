import { t } from '../../i18n/index.js'
import { computed, nextTick, onBeforeUnmount, ref, shallowRef, type Ref } from 'vue'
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
  text: Ref<string>
  pendingQuotes: string[]
  loaded: Ref<boolean>
  loading: Promise<boolean> | null
  queue: ReturnType<typeof useDraftSaveQueue>
}

/**
 * Reading chrome preferences — Tauri SQLite settings only.
 */
export function useReadingUiPreferences(options: ReadingUiPreferencesOptions) {
  const preferences = useTauriPreferences([SUITE_AUTO_ADVANCE_STORAGE_KEY])
  const settingsPanelOpen = ref(false)
  const notesPanelOpen = ref(false)
  const settingsPanel = ref<HTMLElement | null>(null)
  const notesPanel = ref<HTMLElement | null>(null)
  const notesTextarea = ref<HTMLTextAreaElement | null>(null)
  const notesLoadError = ref('')
  const noteScope = shallowRef<ReadingNoteScope | null>(null)
  const notesReady = computed(() => Boolean(noteScope.value?.loaded.value)
    && options.persistenceEnabled?.() !== false && noteScope.value?.assetId === options.assetSource()?.id)
  const notesText = computed({
    get: () => noteScope.value?.text.value ?? '',
    set(text: string) {
      const scope = noteScope.value
      if (!scope || !notesReady.value || text === scope.text.value) return
      scope.text.value = text
      scope.queue.schedule()
    }
  })
  const notesError = computed(() => noteScope.value?.queue.error.value
    ? t('reading.could-not-save-your-reading-notes')
    : notesLoadError.value)
  const suiteAutoAdvance = ref(true)
  let suitePreferenceLoaded = false
  let floatingPanelReturnFocus: HTMLElement | null = null

  async function initializeReadingPreferences() {
    try {
      await preferences.hydrateStrict()
    } catch (error) {
      // The passage is still usable. Keep this session's defaults local.
      console.warn('Could not read the suite auto-advance preference', error)
      return
    }
    const storedSuiteFlow = preferences.get(SUITE_AUTO_ADVANCE_STORAGE_KEY, '')
    if (storedSuiteFlow === 'true' || storedSuiteFlow === 'false') {
      suiteAutoAdvance.value = storedSuiteFlow === 'true'
    }
    suitePreferenceLoaded = true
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
    if (!noteScope.value) void loadReadingNotes()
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
    if (suitePreferenceLoaded) preferences.set(SUITE_AUTO_ADVANCE_STORAGE_KEY, String(suiteAutoAdvance.value))
  }

  function withQuote(text: string, quote: string) {
    return `${text}${text ? '\n\n' : ''}> ${quote}\n`
  }

  function appendReadingNoteQuote(quote: string) {
    if (!quote || options.persistenceEnabled?.() === false) return
    if (noteScope.value?.assetId !== options.assetSource()?.id) void loadReadingNotes()
    const scope = noteScope.value
    if (!scope || scope.assetId !== options.assetSource()?.id) return
    if (scope.loaded.value) notesText.value = withQuote(scope.text.value, quote)
    else scope.pendingQuotes.push(quote)
    if (!notesPanelOpen.value) toggleNotesPanel()
  }

  function ensureReadingNoteLoaded(scope: ReadingNoteScope) {
    if (scope.loaded.value) return Promise.resolve(true)
    if (scope.loading) return scope.loading
    if (noteScope.value === scope) notesLoadError.value = ''
    scope.loading = listAnnotations(scope.assetId, null).then(({ items }) => {
      const current = (items || []).filter(item => item.kind === 'note' && !item.attemptId).at(-1)
      scope.annotationId = current?.id ? String(current.id) : null
      const original = String(current?.noteText ?? '')
      scope.text.value = scope.pendingQuotes.reduce(withQuote, original)
      scope.loaded.value = true
      if (scope.pendingQuotes.length) {
        scope.pendingQuotes = []
        scope.queue.schedule()
      }
      return true
    }).catch(error => {
      if (noteScope.value === scope) notesLoadError.value = t('reading.could-not-load-reading-notes')
      console.warn('load reading notes failed', error)
      return false
    }).finally(() => { scope.loading = null })
    return scope.loading
  }

  async function saveReadingNote(scope: ReadingNoteScope) {
    const text = scope.text.value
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
    if (!assetId || options.persistenceEnabled?.() === false) return Promise.resolve(false)
    if (noteScope.value?.assetId === assetId) return ensureReadingNoteLoaded(noteScope.value)
    if (noteScope.value) void flushReadingNotes()
    const scope: ReadingNoteScope = {
      assetId, annotationId: null, text: ref(''), pendingQuotes: [], loaded: ref(false), loading: null,
      queue: useDraftSaveQueue(() => saveReadingNote(scope), 300)
    }
    noteScope.value = scope
    return ensureReadingNoteLoaded(scope)
  }

  async function flushReadingNotes() {
    const scope = noteScope.value
    if (!scope) return true
    // Closing the window or switching passages can precede the first read.
    // Resolve the original row and append its queued quotes before flushing.
    if (scope.pendingQuotes.length && !await ensureReadingNoteLoaded(scope)) return false
    return scope.queue.flush()
  }

  function clearReadingNotesDraft() {
    void flushReadingNotes()
    noteScope.value = null
    notesLoadError.value = ''
  }

  onBeforeUnmount(clearReadingNotesDraft)

  return {
    settingsPanelOpen,
    notesPanelOpen,
    settingsPanel: settingsPanel as Ref<HTMLElement | null>,
    notesPanel: notesPanel as Ref<HTMLElement | null>,
    notesTextarea: notesTextarea as Ref<HTMLTextAreaElement | null>,
    notesText,
    notesReady,
    notesError,
    appendReadingNoteQuote,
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
