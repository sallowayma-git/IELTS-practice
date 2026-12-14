// State and actions for the mistake book. The view layer stays declarative.
import { computed, onBeforeUnmount, onMounted, ref, shallowRef, watch } from 'vue'
import { t } from '../../../i18n/index.js'
import {
  dismissVocabDictationMistakes, listVocabDictationMistakes, setVocabDictationKnown
} from '@/api/vocab-dictation-repository.js'
import { useTauriPreferences } from '@/composables/useTauriPreferences.js'
import { useDeviceSyncRefresh } from '@/composables/useDeviceSyncRefresh.js'
import { changeDictationFavorite } from '../vocabDictationCore.js'
import { updateCustomVocabLists } from '../vocabStudyLists.js'
import { buildMistakeCsv, downloadCsv } from './mistakeExport.js'
import {
  EMPTY_FILTERS, applyFilters, buildFacets, buildRows, dateLabel, groupByDate, hasFilters, localDate, pruneFilters
} from './mistakeFacets.js'
import { MISTAKE_VIEW_KEY, normalizeMistakeView, toggleMistakeView } from './mistakeView.js'

const utcOffset = () => -new Date().getTimezoneOffset()
const CSV_KEYS = ['term', 'meaning', 'phonetic', 'count', 'wrong', 'list', 'time', 'example']

export function useMistakeBook(props, emit) {
  const preferences = useTauriPreferences()
  const mistakes = ref([])
  const loaded = ref(false)
  const filters = ref({ ...EMPTY_FILTERS })
  const selected = shallowRef(new Set())
  const busy = ref(false)
  const dayTick = ref(0)
  const currentId = ref('')
  const view = ref(normalizeMistakeView(preferences.get(MISTAKE_VIEW_KEY, null)))
  const status = ref('')
  const failure = ref('')

  const rows = computed(() => buildRows(mistakes.value, props.items, utcOffset()))
  const facets = computed(() => buildFacets(rows.value))
  const filtered = computed(() => applyFilters(rows.value, filters.value))
  const groups = computed(() => groupByDate(filtered.value))
  const flat = computed(() => groups.value.flatMap(group => group.rows))
  const chosen = computed(() => flat.value.filter(row => selected.value.has(row.itemId)))
  const allChosen = computed(() => flat.value.length > 0 && chosen.value.length === flat.value.length)
  const today = () => localDate(new Date().toISOString(), utcOffset())

  const listTitles = computed(() => new Map((props.studyLists || []).map(list => [list.id, list.title])))
  const listTitle = id => listTitles.value.get(id) || t('dictation-mistakes.unknown-list')
  const dayLabel = date => dateLabel(date, (dayTick.value, today()), {
    today: t('dictation-mistakes.today'), yesterday: t('dictation-mistakes.yesterday'), dayBefore: t('dictation-mistakes.day-before')
  })

  async function reload() {
    try {
      mistakes.value = await listVocabDictationMistakes()
      failure.value = ''
    } catch (error) {
      failure.value = String(error?.message || error)
    }
    loaded.value = true
    const live = new Set(rows.value.map(row => row.itemId))
    selected.value = new Set([...selected.value].filter(id => live.has(id)))
  }

  function setSelection(ids, on) {
    const next = new Set(selected.value)
    for (const id of ids) on ? next.add(id) : next.delete(id)
    selected.value = next
  }
  const toggleRow = row => setSelection([row.itemId], !selected.value.has(row.itemId))
  const toggleGroup = (group, on) => setSelection(group.rows.map(row => row.itemId), on)
  const toggleAll = () => setSelection(flat.value.map(row => row.itemId), !allChosen.value)
  const toggleView = key => { view.value = toggleMistakeView(view.value, key) }
  const announce = message => { status.value = message }
  const chosenIds = () => chosen.value.map(row => row.itemId)

  function startRound(mode, key) {
    const itemIds = chosenIds()
    emit('start-round', { itemIds, mode, title: t(key, { n: itemIds.length }) })
  }

  async function favorite() {
    const ids = chosenIds()
    const lists = await updateCustomVocabLists(current => ids.reduce((all, id) => changeDictationFavorite(all, id, true), current))
    emit('favorites-changed', lists)
    announce(t('dictation-mistakes.favorited', { n: ids.length }))
  }

  async function markKnown() {
    const ids = chosenIds()
    await setVocabDictationKnown(ids, true)
    await reload()
    announce(t('dictation-mistakes.marked-known', { n: ids.length }))
  }

  async function remove(alsoRemoveFromReview) {
    const ids = chosenIds()
    await dismissVocabDictationMistakes(ids, { alsoRemoveFromReview })
    await reload()
    announce(t('dictation-mistakes.deleted', { n: ids.length }))
  }

  function exportCsv() {
    const headers = CSV_KEYS.map(key => t(`dictation-mistakes.csv-${key}`))
    downloadCsv(buildMistakeCsv(chosen.value, headers, listTitle), `${t('dictation-mistakes.csv-filename')}-${today()}.csv`)
    announce(t('dictation-mistakes.exported', { n: chosen.value.length }))
  }

  async function guarded(action) {
    if (busy.value) return
    busy.value = true
    try {
      await action()
      failure.value = ''
    } catch (error) {
      failure.value = String(error?.message || error)
    } finally {
      busy.value = false
    }
  }

  const clearFilters = () => { filters.value = { ...EMPTY_FILTERS } }
  const refreshDay = () => { if (!document.hidden) dayTick.value++ }

  watch(view, value => preferences.set(MISTAKE_VIEW_KEY, value))
  watch(preferences.ready, () => { view.value = normalizeMistakeView(preferences.get(MISTAKE_VIEW_KEY, null)) })
  watch(flat, list => { if (!list.some(row => row.itemId === currentId.value)) currentId.value = '' })
  watch(facets, value => { filters.value = pruneFilters(filters.value, value) })
  useDeviceSyncRefresh(reload, { busy: () => busy.value || selected.value.size > 0 })
  onMounted(() => {
    reload()
    document.addEventListener('visibilitychange', refreshDay)
  })
  onBeforeUnmount(() => {
    selected.value = new Set()
    document.removeEventListener('visibilitychange', refreshDay)
  })

  return {
    loaded, filters, facets, groups, flat, chosen, selected, allChosen, currentId, view, status, failure, rows,
    listTitle, dayLabel, toggleRow, toggleGroup, toggleAll, toggleView, startRound,
    favorite: () => guarded(favorite), markKnown: () => guarded(markKnown),
    remove: flag => guarded(() => remove(flag)), exportCsv: () => guarded(exportCsv),
    busy, clearFilters, filtersActive: computed(() => hasFilters(filters.value))
  }
}
