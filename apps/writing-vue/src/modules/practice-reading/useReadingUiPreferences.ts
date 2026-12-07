import { nextTick, onBeforeUnmount, ref, watch, type Ref } from 'vue'
import { useTauriPreferences } from '@/composables/useTauriPreferences.js'
import { upsertAnnotation, listAnnotations, deleteAnnotation } from '@/api/enrichment-repository.js'

const SUITE_AUTO_ADVANCE_STORAGE_KEY = 'suite_auto_advance_after_submit'
type AssetLike = { id?: string | null } | null | undefined

type ReadingUiPreferencesOptions = {
  assetSource: () => AssetLike
  persistenceEnabled?: () => boolean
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
  const notesError = ref('')
  const suiteAutoAdvance = ref(true)
  let suppressNotesPersist = false
  let notesLoadSequence = 0
  let notesPersistTimer: ReturnType<typeof setTimeout> | null = null
  let noteAnnotationId: string | null = null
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

  function loadReadingNotes() {
    if (options.persistenceEnabled?.() === false) return
    const loadSequence = ++notesLoadSequence
    suppressNotesPersist = true
    notesError.value = ''
    const assetId = options.assetSource()?.id
    if (!assetId) {
      notesText.value = ''
      noteAnnotationId = null
      suppressNotesPersist = false
      return
    }
    notesText.value = ''
    void (async () => {
      try {
        const existing = await listAnnotations(String(assetId), null)
        if (loadSequence !== notesLoadSequence) return
        const notes = (existing.items || []).filter((item: any) => (
          item.kind === 'note' && !item.attemptId
        ))
        const current = notes.at(-1) || null
        noteAnnotationId = current?.id ? String(current.id) : null
        if (loadSequence !== notesLoadSequence) return
        notesText.value = String(current?.noteText || '').trim()
      } catch (error) {
        if (loadSequence !== notesLoadSequence) return
        notesError.value = '阅读笔记加载失败。'
        console.warn('load reading notes failed', error)
      } finally {
        if (loadSequence === notesLoadSequence) suppressNotesPersist = false
      }
    })()
  }

  function clearReadingNotesDraft() {
    notesLoadSequence += 1
    if (notesPersistTimer) clearTimeout(notesPersistTimer)
    suppressNotesPersist = true
    notesText.value = ''
    notesError.value = ''
    noteAnnotationId = null
    suppressNotesPersist = false
  }

  watch(notesText, (value) => {
    if (suppressNotesPersist || options.persistenceEnabled?.() === false) return
    const assetId = options.assetSource()?.id
    if (!assetId) return
    if (notesPersistTimer) clearTimeout(notesPersistTimer)
    const sequence = notesLoadSequence
    notesPersistTimer = setTimeout(() => {
      if (sequence !== notesLoadSequence || options.persistenceEnabled?.() === false || options.assetSource()?.id !== assetId) return
      void (async () => {
        try {
          notesError.value = ''
          const normalized = String(value || '').trim()
          if (!normalized) {
            if (noteAnnotationId) await deleteAnnotation(noteAnnotationId, String(assetId), null)
            noteAnnotationId = null
            return
          }
          const result = await upsertAnnotation({
            id: noteAnnotationId,
            assetId: String(assetId),
            attemptId: null,
            scope: 'note',
            kind: 'note',
            noteText: value,
            anchor: { text: 'reading-note', occurrence: 0 }
          })
          noteAnnotationId = result.annotation?.id || noteAnnotationId
        } catch (error) {
          notesError.value = '阅读笔记保存失败，请保留页面并重试。'
          console.warn('persist reading note failed', error)
        }
      })()
    }, 300)
  }, { flush: 'sync' })

  onBeforeUnmount(() => {
    notesLoadSequence++
    if (notesPersistTimer) clearTimeout(notesPersistTimer)
  })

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
    clearReadingNotesDraft
  }
}

export default useReadingUiPreferences
