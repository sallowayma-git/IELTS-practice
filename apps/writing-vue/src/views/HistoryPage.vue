<template>
  <CalendarView v-if="calendar.view" />
  <div v-else class="workspace history-workspace">
    <div
      ref="historyPage"
      class="history-page scroll-region"
      :data-history-activity="view.activity || 'all'"
    >
      <header class="page-header">
        <div class="page-header-top">
          <div class="history-head__copy">
            <p class="page-header-kicker">{{ t('history.history') }}</p>
            <h1>{{ sectionTitle }}</h1>
          </div>
          <div class="page-header-actions">
            <button
              type="button"
              class="btn btn-secondary btn-sm history-calendar-trigger"
              data-history-calendar
              @click="calendar.open('month')"
            >
              <span class="history-calendar-dot" aria-hidden="true"></span>
              {{ t('history.calendar') }}
            </button>
          </div>
        </div>
        <p v-if="section === 'expressions'" class="page-header-desc">{{ t('history.expression-practice-hint') }}</p>
        <div
          v-if="recordsOpen"
          class="history-stats"
          data-history-summary
          role="group"
          :aria-label="summary || t('history.practice-statistics')"
        >
          <span
            v-for="stat in statChips"
            :key="stat.key"
            class="history-stat"
            :data-stat-key="stat.key"
            data-history-stat
          >
            <span class="history-stat__dot" aria-hidden="true"></span>
            <span class="history-stat__label">{{ stat.label }}</span>
            <span v-if="stat.detail" class="history-stat__detail">{{ stat.detail }}</span>
          </span>
        </div>
      </header>

      <nav class="tabs history-sections" data-tour="history-sections" :aria-label="t('history.history-2')">
        <RouterLink v-for="item in sections" :key="item.id" v-slot="{ href, navigate }" :to="item.to" custom>
          <a class="tab" :class="{ 'is-active': section === item.id }" :data-history-section="item.id" :href="href"
            :aria-current="section === item.id ? 'page' : undefined" @click="navigate">{{ item.label }}</a>
        </RouterLink>
      </nav>

      <MistakeBook v-if="mistakeBookOpen" :key="mistakeBookView" :listening-fills="mistakeBookView === 'listening-fills'"
        :load-detail="loadMistakeDetail" :review-location="mistakeReviewLocation" />

      <ReviewQueuePanel v-if="reviewOpen" />

      <ExpressionReports v-if="section === 'expressions'" standalone />

      <HistoryTrends v-if="dashboardOpen || recordsOpen" :key="dashboardOpen ? 'canvas' : 'list'"
        :dashboard="dashboardOpen" :filters="dashboardOpen ? {} : toListQuery(view)"
        :cache="widgetCache" :revision="revision" :online-suites="onlineSuites" @online="loadOnlineSuites" />

      <div v-if="recordsOpen" class="history-records-section">
      <details ref="onlineDetails" :open="restorePosition?.onlineOpen" v-if="onlineSuites.length && (!view.activity || view.activity === 'reading')" class="card history-online-suites">
        <summary>{{ t('history.online-practice-sets') }}{{ onlineSuites.length }}）</summary>
        <ul>
          <li v-for="suite in onlineSuites" :key="suite.id">
            <span>{{ suite.titles.filter(Boolean).join(' / ') || t('history.full-reading-set') }}</span>
            <router-link class="btn btn-secondary btn-sm" :to="suite.location">
              {{ suite.status === 'completed' ? (suite.total > 0 ? suite.correct + '/' + suite.total + " " + t('history.review-full-set') : t('history.review-full-set-2')) : t('history.continue-practice') }}
            </router-link>
          </li>
        </ul>
      </details>

      <!-- Floating sticky bar: activity tabs, search, filters, selection -->
      <div class="history-toolbar-bar" data-tour="history-toolbar">
        <div class="history-bar-row">
          <nav :aria-label="t('history.practice-type')">
            <div class="segmented toggle-group history-tabs" role="tablist">
              <button
                v-for="tab in tabs"
                :key="tab.value || 'all'"
                type="button"
                role="tab"
                class="segmented-item toggle-item"
                :aria-selected="view.activity === tab.value ? 'true' : 'false'"
                :data-history-tab="tab.value || 'all'"
                @click="selectActivity(tab.value)"
              >
                {{ tab.label }}
              </button>
            </div>
          </nav>

          <HistoryToolbar
            v-model:search="draft.search"
            v-model:filters-open="filtersOpen"
            :filtered="hasFilters(view)"
            @clear="clearAllFilters"
          >
            <button
              v-if="!lanHides('history-bulk')"
              type="button"
              class="btn btn-secondary btn-sm"
              :aria-pressed="selecting ? 'true' : 'false'"
              :disabled="loading || !canClearHistory"
              data-history-toggle="selection"
              @click="selecting = !selecting"
            >
              {{ t('history.select') }}
            </button>
            <HistoryExportMenu :disabled="loading || exporting || total === 0" @export="exportAs" />
          </HistoryToolbar>
        </div>

        <HistorySelectionBar
          v-if="selecting"
          :count="selectedIds.length"
          :has-rows="records.length > 0"
          :can-clear="canClearHistory && !deletion"
          :clear-label="clearLabel"
          @delete="askDelete('batch')"
          @select-page="selectPage"
          @cancel="selecting = false"
          @clear-all="askDelete('all')"
        />
      </div>

      <HistoryFilterPanel
        v-if="filtersOpen"
        v-model:start-date="draft.startDate"
        v-model:end-date="draft.endDate"
        v-model:min-score="draft.minScore"
        v-model:max-score="draft.maxScore"
        :kind="view.kind"
        :score="activityConfig?.score ?? null"
        :kinds="activityConfig?.kinds ?? []"
        @update:kind="(kind) => update({ kind })"
      />

      <div
        v-if="pageNotice.message"
        :class="['page-notice', 'inline-message', `inline-message-${pageNotice.type}`, `notice-${pageNotice.type}`]"
        role="status"
      >
        <span>{{ pageNotice.message }}</span>
        <button class="btn btn-ghost btn-sm" type="button" @click="clearPageNotice" :aria-label="t('history.dismiss-message')">{{ t('history.close') }}</button>
      </div>

      <div
        v-if="loading"
        class="loading history-list-state history-list-state--loading"
        role="status"
        aria-live="polite"
        aria-busy="true"
      >
        <span class="history-state-spinner" aria-hidden="true"></span>
        <p class="section-meta">{{ t('history.loading-practice-history') }}</p>
      </div>

      <MascotState
        v-else-if="error"
        kind="error"
        class="error-state history-list-state history-list-state--error"
        role="alert"
        aria-live="assertive"
        :title="t('history.could-not-load-history')"
        :desc="error"
      >
        <div class="empty-state-action">
          <button class="btn btn-secondary" type="button" @click="loadRecords()">{{ t('history.retry') }}</button>
        </div>
      </MascotState>

      <MascotState
        v-else-if="records.length === 0 && hasFilters(view)"
        kind="no-results"
        class="history-list-state history-list-state--filtered"
        aria-live="polite"
        :title="t('history.no-matching-records')"
        :desc="t('history.no-records-match-these-filters')"
      >
        <div class="empty-state-action">
          <button class="btn btn-secondary btn-sm" type="button" @click="clearAllFilters">{{ t('history.clear-filters') }}</button>
        </div>
      </MascotState>

      <MascotState
        v-else-if="records.length === 0"
        kind="empty"
        class="history-list-state history-list-state--empty"
        aria-live="polite"
        :title="t('history.no-practice-records-yet')"
        :desc="emptyText"
      >
        <div v-if="startLinks.length > 0" class="empty-state-action history-start-links">
          <router-link
            v-for="(link, index) in startLinks"
            :key="link.to"
            :to="link.to"
            class="btn"
            :class="index === 0 ? 'btn-primary' : 'btn-secondary'"
          >
            {{ link.label }}
          </router-link>
        </div>
      </MascotState>

      <HistoryRecordList
        v-else
        :records="records"
        :selecting="selecting"
        :selected-ids="selectedIds"
        @open="openRecord"
        @toggle="toggleSelection"
      />

      <nav v-if="total > PAGE_SIZE" class="history-pagination" :aria-label="t('history.pagination')">
        <button type="button" class="btn btn-secondary btn-sm" :disabled="view.page <= 1" @click="update({ page: view.page - 1 })"><DoodleIcon name="left" tone="sky" /> {{ t('history.previous-page') }}</button>
        <span class="history-pagination__dot" aria-hidden="true">·</span>
        <span class="history-pagination__info t-num" aria-current="page">{{ view.page }} / {{ totalPages }}</span>
        <span class="history-pagination__dot" aria-hidden="true">·</span>
        <button type="button" class="btn btn-secondary btn-sm" :disabled="view.page >= totalPages" @click="update({ page: view.page + 1 })">{{ t('history.next-page') }} <DoodleIcon name="right" /></button>
      </nav>

      <AtlasHistoryDialog v-if="importedRecord" :record="importedRecord" @close="importedRecord = null" />
      <HistoryDeleteDialog
        v-if="deletion?.mode"
        :mode="deletion.mode"
        :scope-label="deletion.activity ? activityLabel(deletion.activity) : ''"
        :count="deletion.count"
        :changed="deletion.changed"
        @cancel="deletion = null"
        @confirm="executeDelete"
      />
      </div>

    </div>
  </div>
</template>

<script setup>
import { t } from '../i18n/index.js'
import DoodleIcon from '@/components/DoodleIcon.vue'
import { ref, shallowRef, reactive, computed, defineAsyncComponent, watch, onMounted, onBeforeUnmount, nextTick } from 'vue'
import { onBeforeRouteLeave, useRoute, useRouter } from 'vue-router'
import { essays as essaysApi, resolveApiErrorMessage } from '@/api/client.js'
import { historyRepository } from '@/api/history-repository.js'
import { normalizeHistoryViewModel } from '@/api/history-view-model.js'
import { getStorageUsage } from '@/api/settings-repository.js'
import { useDeviceSyncRefresh } from '@/composables/useDeviceSyncRefresh.js'
import { usePracticeClock } from '@/composables/usePracticeClock.js'
import { loadMistakeDetail, mistakeReviewLocation } from '@/api/mistake-book-detail.js'
import { useCalendarRoute } from '@/modules/calendar/useCalendar.js'
import MistakeBook from '@/modules/mistake-book/MistakeBook.vue'
import ReviewQueuePanel from '@/modules/review-queue/ReviewQueuePanel.vue'
import { historyPosition, rememberHistoryPosition } from '@/modules/history/return.js'
import { listArchivedReading } from '@/api/commands.js'
import { debounce } from '@/utils/debounce.js'
import { createRequestGate } from '@/utils/request-gate.js'
import HistoryDeleteDialog from '@/modules/history/components/HistoryDeleteDialog.vue'
import AtlasHistoryDialog from '@/modules/history/components/AtlasHistoryDialog.vue'
import HistoryExportMenu from '@/modules/history/components/HistoryExportMenu.vue'
import HistoryFilterPanel from '@/modules/history/components/HistoryFilterPanel.vue'
import HistoryRecordList from '@/modules/history/components/HistoryRecordList.vue'
import HistorySelectionBar from '@/modules/history/components/HistorySelectionBar.vue'
import HistoryToolbar from '@/modules/history/components/HistoryToolbar.vue'
import ExpressionReports from '@/modules/vocabulary/paraphrase/ExpressionReports.vue'
import { createWidgetCache, metrics } from '@/modules/history/widgetData.js'
const HistoryTrends = defineAsyncComponent(() => import('@/modules/history/components/HistoryTrends.vue'))
import MascotState from '@/components/mascot/MascotState.vue'
import { csvFilename, downloadTextFile } from '@/modules/history/export.js'
import { lanHides } from '@/utils/lan-mode.js'
import { buildHistoryMarkdown, markdownFilename } from '@/modules/history/markdown.js'
import {
  ACTIVITIES,
  activityLabel,
  summarizeRecords,
  summaryStats,
  toRecord
} from '@/modules/history/records.js'
import {
  PAGE_SIZE,
  clearFilters,
  hasFilters,
  hasPanelFilters,
  normalizeView,
  parseView,
  sameView,
  serializeView,
  summaryScopeLabel,
  switchActivity,
  toListQuery,
  validateView,
  viewScopeKey
} from '@/modules/history/view-state.js'

const route = useRoute()
const router = useRouter()
const CalendarView = defineAsyncComponent(() => import('@/modules/calendar/CalendarView.vue'))
const calendar = useCalendarRoute()
// Tab order. `title` is only needed where the heading says more than the tab.
const SECTIONS = [
  { id: 'records', label: 'history.practice-records' },
  { id: 'mistake-book', label: 'history.mistake-book' },
  { id: 'review', label: 'memory.tab-review', title: 'memory.review-title' },
  { id: 'expressions', label: 'history.expression-practice', title: 'expressions.reports' },
  { id: 'dashboard', label: 'history.dashboard' }
].filter((item) => item.id !== 'expressions' || !lanHides('expressions'))
// Records is the address without a section, and where an unavailable one lands.
const section = computed(() => SECTIONS.find((item) => item.id === route.query.section)?.id ?? 'records')
const sections = computed(() => SECTIONS.map(({ id, label }) => (
  { id, label: t(label), to: { query: { ...route.query, section: id === 'records' ? undefined : id } } }
)))
const sectionTitle = computed(() => {
  const current = SECTIONS.find((item) => item.id === section.value)
  return t(current.title || current.label)
})
const mistakeBookOpen = computed(() => section.value === 'mistake-book')
const reviewOpen = computed(() => section.value === 'review')
const dashboardOpen = computed(() => section.value === 'dashboard')
const recordsOpen = computed(() => section.value === 'records')
const mistakeBookView = computed(() => route.query.mistakeView === 'listening-fills' ? 'listening-fills' : 'overview')

// ── View state: the URL is the single source of truth ────────────────
const view = computed(() => parseView(route.query))
const activityConfig = computed(() => ACTIVITIES[view.value.activity] ?? null)
const scopeLabel = computed(() => (view.value.activity ? activityLabel(view.value.activity) : t('history.all')))

// The calendar's own address keys ride along with every filter change.
const CALENDAR_KEYS = ['calendar', 'date', 'task']

function commit(next) {
  if (!recordsOpen.value) return
  const retained = Object.fromEntries(Object.entries(route.query).filter(([key]) => key.startsWith('mistake') || CALENDAR_KEYS.includes(key)))
  router.replace({ query: { ...retained, ...serializeView(next) } }).catch(() => {})
}

/** Change part of the view; the page goes back to 1 unless it is given. */
function update(changes) {
  commit(normalizeView({ ...view.value, page: 1, ...changes }))
}

function selectActivity(activity) {
  if (activity !== view.value.activity) commit(switchActivity(view.value, activity))
}

function clearAllFilters() {
  commit(clearFilters(view.value))
}

// Text-like filters are typed into a draft and reach the URL after a pause;
// the URL flows back into the draft only when it says something else.
const draft = reactive({ search: '', startDate: '', endDate: '', minScore: '', maxScore: '' })
const draftOf = (source) => ({
  search: source.search,
  startDate: source.startDate,
  endDate: source.endDate,
  minScore: source.minScore ?? '',
  maxScore: source.maxScore ?? ''
})

watch(view, (next) => {
  const typed = normalizeView({ ...next, ...draft })
  if (!sameView(typed, next)) Object.assign(draft, draftOf(next))
}, { immediate: true })

const pushDraft = debounce(() => {
  const next = normalizeView({ ...view.value, ...draft })
  if (viewScopeKey(next) !== viewScopeKey(view.value)) commit({ ...next, page: 1 })
}, 300)
watch(draft, pushDraft)

// ── Data ─────────────────────────────────────────────────────────────
const records = ref([])
const total = ref(0)
const loading = ref(false)
const exporting = ref(false)
const error = ref('')
const presentActivities = ref([])
const onlineSuites = ref([])
const historyPage = ref(null)
const onlineDetails = ref(null)
const restorePosition = historyPosition(route.fullPath)
const scope = ref({ key: '', totals: {} })
const widgetCache = createWidgetCache()
const revision = ref(0)
function invalidateWidgets() {
  widgetCache.clear()
  revision.value++
}
const { today } = usePracticeClock()
watch(today, invalidateWidgets)
const pageNotice = ref({ type: '', message: '' })

const listGate = createRequestGate()
const scopeGate = createRequestGate()
const presentGate = createRequestGate()
const totalPages = computed(() => Math.ceil(total.value / PAGE_SIZE))
const canClearOnline = computed(() => (!view.value.activity || view.value.activity === 'reading')
  && onlineSuites.value.some(suite => suite.status === 'completed'))
const canClearHistory = computed(() => total.value > 0 || canClearOnline.value)

const tabs = computed(() => {
  const visible = new Set(presentActivities.value)
  if (view.value.activity) visible.add(view.value.activity)
  return [
    { value: '', label: t('history.all') },
    ...Object.keys(ACTIVITIES)
      .filter((name) => visible.has(name))
      .map((name) => ({ value: name, label: activityLabel(name) }))
  ]
})

function setPageNotice(type, message) {
  pageNotice.value = { type: message ? type : '', message: message ? String(message).trim() : '' }
}

const clearPageNotice = () => setPageNotice('', '')

function failList(message) {
  error.value = message
  records.value = []
  total.value = 0
  scope.value = { key: '', totals: {} }
  scopeGate.invalidate()
}

async function loadRecords(forceScope = false) {
  const requestId = listGate.begin()
  const snapshot = view.value
  loading.value = true
  error.value = ''
  clearPageNotice()

  const invalid = validateView(snapshot)
  if (invalid) {
    failList(invalid)
    loading.value = false
    return
  }

  try {
    const offset = (snapshot.page - 1) * PAGE_SIZE
    const page = await historyRepository.listHistory(toListQuery(snapshot, { limit: PAGE_SIZE, offset }))
    if (!listGate.isCurrent(requestId)) return

    const pageTotal = Number(page.total || 0)
    const lastPage = Math.max(1, Math.ceil(pageTotal / PAGE_SIZE))
    if (snapshot.page > lastPage) return update({ page: lastPage })

    records.value = (page.items || []).map(toRecord)
    total.value = pageTotal
    keepVisibleSelections()
    if (forceScope) invalidateWidgets()
    return refreshScope(snapshot, pageTotal, forceScope)
  } catch (err) {
    if (!listGate.isCurrent(requestId)) return
    console.error('加载历史记录失败:', err)
    failList(resolveApiErrorMessage(err, 'history_load_failed'))
  } finally {
    if (listGate.isCurrent(requestId)) loading.value = false
  }
}

async function refreshScope(snapshot, pageTotal, force) {
  const key = viewScopeKey(snapshot)
  if (!force && scope.value.key === key) return
  const requestId = scopeGate.begin()
  try {
    const rows = pageTotal ? await metrics('summary', toListQuery(snapshot)) : []
    if (scopeGate.isCurrent(requestId)) {
      scope.value = { key, totals: Object.fromEntries(rows.map(row => [row.activity, row])) }
    }
  } catch (err) {
    if (scopeGate.isCurrent(requestId)) scope.value = { key: '', totals: {} }
    console.warn('History summary unavailable', err)
  }
}

// Which activities have any record at all (independent of filters).
async function loadPresentActivities() {
  const requestId = presentGate.begin()
  const probes = await Promise.all(Object.keys(ACTIVITIES).map(async (name) => {
    try {
      const page = await historyRepository.listHistory({ activity: name, limit: 1 })
      return page.items.some((item) => item.activity === name) ? name : null
    } catch {
      return null
    }
  }))
  if (presentGate.isCurrent(requestId)) presentActivities.value = probes.filter(Boolean)
}

// ── Header sentence and trends (from the whole scope) ────────────────
const scopeReady = computed(() => scope.value.key === viewScopeKey(view.value))
const summaryReady = computed(() => scopeReady.value && !loading.value && !error.value)
const summary = computed(() => (
  summaryReady.value ? summarizeRecords([], summaryScopeLabel(view.value), scope.value.totals) : ''
))
// Header chips: the total, then one chip per activity in scope.
const statChips = computed(() => {
  if (!summaryReady.value || !total.value) return []
  const recordCount = { key: 'total', label: t('history.records', { p0: (total.value) }), detail: '' }
  return [recordCount, ...summaryStats([], scope.value.totals).map((stat) => ({ key: stat.activity, ...stat }))]
})
// ── Empty states ─────────────────────────────────────────────────────
const emptyActivities = computed(() => (view.value.activity ? [view.value.activity] : Object.keys(ACTIVITIES)))
const startLinks = computed(() => emptyActivities.value.map((name) => ACTIVITIES[name].start).filter(Boolean))
const emptyText = computed(() => {
  if (view.value.activity) return ACTIVITIES[view.value.activity].empty
  const names = startLinks.value.length > 0
    ? emptyActivities.value.filter((name) => ACTIVITIES[name].start).map(activityLabel).join(t('history.or'))
    : t('history.practice')
  return t('history.complete-a-session-and-it-will', { p0: (names) })
})

// ── Filters panel / selection mode ───────────────────────────────────
const filtersOpen = ref(hasPanelFilters(view.value))
const selecting = ref(false)
const selectedIds = ref([])
const clearLabel = computed(() => (view.value.activity ? t('history.clear-all-records', { p0: (scopeLabel.value) }) : t('history.clear-all-records-2')))

function toggleSelection(id) {
  selectedIds.value = selectedIds.value.includes(id)
    ? selectedIds.value.filter((selectedId) => selectedId !== id)
    : [...selectedIds.value, id]
}

const selectPage = () => { selectedIds.value = records.value.map((record) => record.id) }

function keepVisibleSelections() {
  const visible = new Set(records.value.map((record) => record.id))
  selectedIds.value = selectedIds.value.filter((id) => visible.has(id))
}

watch(selecting, (on) => { if (!on) selectedIds.value = [] })
watch(canClearHistory, (canClear) => { if (!canClear) selecting.value = false })

const importedRecord = ref(null)
function openRecord(record) {
  if (!record.detailRoute) {
    if (record.savedDetail) {
      importedRecord.value = record
      return
    }
    setPageNotice('error', t('history.this-record-is-missing-information-needed'))
    return
  }
  router.push(record.detailRoute)
}

// ── Delete (selection → 删除, or the scoped clear-all) ───────────────
// Keep the dialog's selection independent of live list refreshes. A pending
// read or write has no mode, so it cannot be confirmed (or confirmed twice).
const deletion = shallowRef(null)
watch([() => route.fullPath, selecting], () => { deletion.value = null })

async function askDelete(mode, changed = false) {
  if (deletion.value) return
  clearPageNotice()
  if (mode === 'batch') {
    const ids = [...selectedIds.value]
    if (ids.length) deletion.value = { mode, ids, count: ids.length }
    return
  }
  if (!canClearHistory.value) return
  const pending = { activity: view.value.activity || null }
  deletion.value = pending
  try {
    const usage = await getStorageUsage()
    if (deletion.value !== pending) return
    const key = pending.activity || 'all'
    const count = usage?.history?.[key]
    const version = usage?.historyVersions?.[key]
    if (!Number.isSafeInteger(count) || count < 0 || !version) throw new Error(t('storage.error'))
    if (count === 0) {
      setPageNotice('info', t('settings.clearable', { n: count }))
      return
    }
    deletion.value = { ...pending, mode, count, version, changed }
  } catch (err) {
    if (deletion.value === pending) setPageNotice('error', resolveApiErrorMessage(err))
  } finally {
    if (deletion.value === pending) deletion.value = null
  }
}

function reloadHistory(plan) {
  return Promise.all([
    loadRecords(true),
    loadPresentActivities(),
    plan.mode === 'all' && (!plan.activity || plan.activity === 'reading') ? loadOnlineSuites() : null
  ])
}

async function executeDelete() {
  const plan = deletion.value
  if (!plan?.mode) return
  const pending = {}
  deletion.value = pending
  try {
    if (plan.mode === 'batch') await essaysApi.batchDelete(plan.ids)
    else await essaysApi.deleteAll(plan.activity, plan.count, plan.version)
    selectedIds.value = []
    await reloadHistory(plan)
  } catch (err) {
    if (deletion.value !== pending) return
    if (err?.code === 'history.scope_changed') {
      await reloadHistory(plan)
      if (deletion.value !== pending) return
      deletion.value = null
      return askDelete('all', true)
    }
    console.error('删除失败:', err)
    setPageNotice('error', t('history.could-not-delete-records', { p0: (resolveApiErrorMessage(err)) }))
  } finally {
    if (deletion.value === pending) deletion.value = null
  }
}

// ── Export (respects the tab and every filter) ───────────────────────
async function markdownSnapshot(query) {
  if (lanHides('history-bulk')) return historyRepository.listHistoryAll(query)

  const { result } = await historyRepository.exportHistory('json', query, { persist: false })
  const rows = JSON.parse(result.body)
  const items = Array.isArray(rows) ? rows.map(normalizeHistoryViewModel) : []
  const ids = new Set(items.map(item => item.id))
  if (!Array.isArray(rows) || ids.has('') || ids.size !== items.length || items.length !== result.total) {
    throw Object.assign(new Error('history.export_incomplete'), {
      code: 'history.export_incomplete', recordCount: ids.size, total: result.total
    })
  }
  return { items, total: result.total }
}

async function exportAs(format) {
  if (exporting.value || loading.value) return
  const snapshot = view.value
  const invalid = validateView(snapshot)
  if (invalid) return setPageNotice('error', invalid)
  const query = toListQuery(snapshot)
  const label = scopeLabel.value
  const scope = [snapshot.activity && label, summaryScopeLabel(snapshot)].filter(Boolean).join(' · ')
  exporting.value = true
  clearPageNotice()
  try {
    let count, matched
    if (format === 'markdown') {
      const { items, total } = await markdownSnapshot(query)
      count = items.length
      matched = total
      if (count !== total) return setPageNotice('error', t('history.export-incomplete', { count, total }))
      if (!count) return setPageNotice('info', t('history.there-are-no-practice-records-to'))
      const body = buildHistoryMarkdown(items.map(toRecord), { scopeLabel: label })
      downloadTextFile(markdownFilename(snapshot.activity), body, 'text/markdown;charset=utf-8')
    } else {
      if (format !== 'csv' || lanHides('history-bulk')) return
      const { result } = await historyRepository.exportHistory('csv', query)
      count = result.recordCount
      matched = result.total
      if (!count) return setPageNotice('info', t('history.there-are-no-practice-records-to'))
      downloadTextFile(csvFilename(snapshot), result.body, 'text/csv;charset=utf-8;')
    }
    setPageNotice('success', t('history.exported-matching-records', {
      format: format === 'csv' ? 'CSV' : 'Markdown', scope, count, total: matched
    }))
  } catch (err) {
    if (err?.code === 'history.export_changed') return setPageNotice('error', t('history.export-changed'))
    const count = Number.isSafeInteger(err?.recordCount) ? err.recordCount : '—'
    const total = Number.isSafeInteger(err?.total) ? err.total : '—'
    if (err?.code === 'history.export_unverified') return setPageNotice('error', t('history.export-unverified', { count, total }))
    if (err?.code === 'history.export_incomplete') return setPageNotice('error', t('history.export-incomplete', { count, total }))
    setPageNotice('error', t('history.export-failed', { p0: resolveApiErrorMessage(err) }))
  } finally {
    exporting.value = false
  }
}

// ── Lifecycle ────────────────────────────────────────────────────────
watch(() => JSON.stringify(view.value), () => { if (started && recordsOpen.value && !calendar.view) void loadRecords() })

async function loadOnlineSuites() {
  try {
    onlineSuites.value = await listArchivedReading() || []
  } catch (failure) {
    console.warn('读取在线套题记录失败:', failure)
  }
}

onBeforeRouteLeave(() => {
  rememberHistoryPosition(route.fullPath, historyPage.value, Boolean(onlineDetails.value?.open))
})

// The list loads when the page is first seen: a calendar link skips it until the calendar closes.
let started = false
async function start() {
  started = true
  const path = route.fullPath
  loadPresentActivities()
  await Promise.all([loadRecords(), loadOnlineSuites()])
  if (!restorePosition || route.fullPath !== path) return
  await nextTick()
  if (!historyPage.value) return
  // The saved list has rendered. Apply coordinates after the next layout.
  requestAnimationFrame(() => {
    if (!historyPage.value || route.fullPath !== path) return
    historyPage.value.scrollTop = restorePosition.page
    window.scrollTo({ top: restorePosition.document, behavior: 'instant' })
  })
}

function activateRecords() {
  if (recordsOpen.value && !calendar.view) void start()
  else {
    started = false
    listGate.invalidate()
    scopeGate.invalidate()
  }
}
onMounted(activateRecords)
watch([recordsOpen, () => calendar.view], activateRecords)
watch(dashboardOpen, () => { if (historyPage.value) historyPage.value.scrollTop = 0 })
useDeviceSyncRefresh(() => {
  if (recordsOpen.value) {
    void loadPresentActivities()
    void loadRecords(true)
    void loadOnlineSuites()
  } else {
    scope.value = { key: '', totals: {} }
    invalidateWidgets()
  }
}, { busy: () => Boolean(calendar.view), debounceMs: 0, defer: false })

onBeforeUnmount(() => {
  deletion.value = null
  listGate.invalidate()
  scopeGate.invalidate()
  presentGate.invalidate()
})
</script>

<style scoped>
/* The page is the scroll region; the header and sticky toolbar scroll with
   it, so only the workspace grid needs to claim the viewport height. */
.workspace.history-workspace {
  grid-template-rows: minmax(0, 1fr);
}

.history-page {
  display: flex;
  flex-direction: column;
  gap: var(--anth-space-5);
  min-width: 0;
  padding-bottom: var(--anth-space-8);
}

.history-records-section { display: contents; }
.history-page .page-header { margin-bottom: 0; }

/* One row on every width: narrow screens scroll it sideways. */
.history-sections {
  flex-shrink: 0;
  overflow-x: auto;
  overflow-y: hidden;
}
.history-sections .tab { flex: none; text-decoration: none; }
/* The scroll container would clip an outer focus ring. */
.history-sections .tab:focus-visible { outline: 2px solid var(--anth-accent); outline-offset: -2px; box-shadow: none; }

.history-online-suites summary { cursor: pointer; font-weight: var(--anth-weight-semibold); }
.history-online-suites ul { display: grid; gap: var(--anth-space-2); padding: 0; margin-bottom: 0; list-style: none; }
.history-online-suites li { display: flex; align-items: center; justify-content: space-between; flex-wrap: wrap; gap: var(--anth-space-2); }

.history-head__copy {
  display: grid;
  gap: var(--anth-space-2);
  min-width: 0;
}

.history-calendar-trigger {
  display: inline-flex;
  align-items: center;
  gap: 7px;
}

.history-calendar-dot {
  width: 9px;
  height: 9px;
  border: 1.5px solid var(--border-ink);
  border-radius: 50%;
  background: var(--accent-mustard);
  flex: none;
}

/* Stat tickets: compact color-coded retro pills echoing Overview KPI tickets. */
.history-stats {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 10px;
  min-height: 34px;
}

.history-stat {
  display: inline-flex;
  align-items: center;
  gap: 7px;
  min-height: 32px;
  padding: 4px 12px;
  border: var(--border-width-thin) solid var(--border-ink);
  border-radius: var(--radius-pill);
  background: var(--bg-surface-raised);
  box-shadow: var(--shadow-active);
  color: var(--ink-primary);
  font-size: var(--anth-text-small-size);
  font-weight: 700;
  white-space: nowrap;
}

.history-stat[data-stat-key="total"] {
  background: var(--ink-primary);
  color: var(--bg-surface-raised);
}
.history-stat[data-stat-key="reading"] { background: var(--wash-cobalt); }
.history-stat[data-stat-key="writing"] { background: var(--wash-vermilion); }
.history-stat[data-stat-key="listening"] { background: var(--wash-grass); }

.history-stat__dot {
  width: 9px;
  height: 9px;
  border: 1.5px solid currentColor;
  border-radius: 50%;
  background: var(--accent-mustard);
  flex: none;
}

.history-stat[data-stat-key="total"] .history-stat__dot { border-color: var(--accent-mustard); }
.history-stat[data-stat-key="reading"] .history-stat__dot { background: var(--accent-cobalt); border-color: var(--border-ink); }
.history-stat[data-stat-key="writing"] .history-stat__dot { background: var(--accent-vermilion); border-color: var(--border-ink); }
.history-stat[data-stat-key="listening"] .history-stat__dot { background: var(--accent-grass); border-color: var(--border-ink); }

.history-stat__detail {
  padding-left: 7px;
  border-left: 1.5px dashed color-mix(in srgb, currentColor 35%, transparent);
  opacity: 0.85;
  font-weight: 600;
  font-variant-numeric: tabular-nums;
}

/* One floating rounded bar, not a full-width band: it sticks with a gap from the top. */
.history-toolbar-bar {
  position: sticky;
  top: var(--anth-space-3);
  z-index: var(--anth-z-sticky);
  display: flex;
  flex-direction: column;
  gap: var(--anth-space-2);
  padding: var(--anth-space-3) var(--anth-space-4);
  border: 1px solid var(--anth-card-border);
  border-radius: var(--anth-radius-card);
  background: var(--anth-surface-raised);
  box-shadow: var(--anth-shadow-1);
}

.history-bar-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--anth-space-2) var(--anth-space-4);
}

.history-tabs {
  max-width: 100%;
  overflow-x: auto;
}

.history-list-state {
  display: grid;
  justify-items: center;
  gap: var(--anth-space-3);
  min-height: 180px; /* loading, error and empty states never collapse to their text */
  padding: var(--anth-space-8) var(--anth-space-5);
  text-align: center;
}

@media (max-width: 640px) {
  .history-list-state {
    min-height: 160px;
  }
}

.history-start-links {
  display: flex;
  flex-wrap: wrap;
  justify-content: center;
  gap: var(--anth-space-3);
}

.history-list-state .inline-message {
  max-width: 34rem;
  text-align: left;
}

.history-state-spinner {
  width: 18px;
  height: 18px;
  border: 1.5px solid var(--anth-rule-strong);
  border-top-color: var(--anth-accent);
  border-radius: 50%;
  animation: history-spin 0.9s linear infinite;
}

@keyframes history-spin {
  to { transform: rotate(1turn); }
}

@media (prefers-reduced-motion: reduce) {
  .history-state-spinner {
    animation: none;
  }
}

.history-pagination {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: var(--anth-space-3);
}

.history-pagination__info {
  color: var(--anth-ink-soft);
  font-size: var(--anth-text-small-size);
}

/* Small windows: title line, section tabs, then one sticky toolbar row. */
@media (max-width: 1100px), (max-height: 800px) {
  .history-page { gap: 6px; }
  .history-head__copy { gap: 0; }
  /* The nav and the section tabs already name the page: the calendar button shares their row. */
  .history-page { position: relative; }
  .history-page > .page-header:not(:has(.page-header-desc)) { position: absolute; z-index: 1; top: 0; right: 0; }
  .history-page > .page-header:not(:has(.page-header-desc)) .history-head__copy { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
  .history-page > .page-header:not(:has(.page-header-desc)) ~ .history-sections { margin-inline-end: 6rem; }
  .history-stats { display: none; }
  .history-sections { min-height: 40px; }

  .history-toolbar-bar {
    top: 0;
    padding: var(--anth-space-1) var(--anth-space-2);
  }

  .history-bar-row {
    flex-wrap: nowrap;
    gap: var(--anth-space-2);
  }

  .history-bar-row > nav { flex: none; max-width: 100%; }
}

@media (max-width: 640px) {
  .history-bar-row { flex-wrap: wrap; gap: var(--anth-space-1); }
  .history-toolbar-bar { padding-block: 0; }
}
</style>
