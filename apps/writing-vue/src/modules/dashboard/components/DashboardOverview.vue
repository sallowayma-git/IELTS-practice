<template>
  <div id="overview-view" class="view active" data-dashboard>
    <div class="dash">
    <MascotState v-if="dataError" kind="error" data-dashboard-error :title="dataError">
      <div class="empty-state-action">
        <button class="btn btn-secondary btn-sm" type="button" @click="load">{{ t('history.retry') }}</button>
      </div>
    </MascotState>

    <div class="dash-kpis" data-dashboard-kpis>
      <article v-for="tile in tiles" :key="tile.key" class="card kpi kpi-ticket" :data-kpi="tile.key">
        <span class="kpi-art" aria-hidden="true"></span>
        <div class="kpi-top">
          <div class="kpi-head">
            <p class="stat-label">{{ tile.label }}</p>
            <span class="kpi-code">{{ tile.code }}</span>
          </div>
          <p class="stat-value t-num">
            <span>{{ tile.valueMain }}</span><span v-if="tile.valueUnit" class="kpi-unit">{{ tile.valueUnit }}</span>
          </p>
        </div>
        <div class="kpi-stub">
          <p class="kpi-sub t-num">{{ tile.sub }}</p>
          <span
            v-if="tile.badge"
            :class="['kpi-pill', 't-num', tile.delta?.tone && `is-${tile.delta.tone}`]"
            :title="tile.delta?.text || tile.badge"
          >{{ tile.badge }}</span>
        </div>
      </article>
    </div>

    <div class="dash-row">
      <div v-for="tile in visible" :key="tile.id" class="widget" :class="{wide: tile.wide}">
      <TodayStudy v-if="tile.id === 'tasks'" />
      <section v-else-if="tile.id === 'trend'" class="card dash-trend" aria-labelledby="dash-trend-title" data-dashboard-trend :data-trend-activity="activeSeries?.key">
        <div class="panel-header">
          <h3 id="dash-trend-title" class="dash-panel-title"><span class="dash-panel-dot dash-panel-dot--cobalt" aria-hidden="true"></span>{{ labels.trend }}</h3>
          <div v-if="series.length > 1" class="segmented segmented--dark toggle-group" role="group" :aria-label="t('dashboard.trend-type')">
            <button
              v-for="item in series"
              :key="item.key"
              type="button"
              class="segmented-item toggle-item"
              :aria-pressed="item.key === activeSeries?.key ? 'true' : 'false'"
              :data-trend-toggle="item.key"
              @click="selectedTrendKey = item.key"
            >
              {{ activityLabel(item.key) }}
            </button>
          </div>
        </div>
        <LineChart
          v-if="activeSeries"
          compact
          fill
          :history-data="activeSeries.data"
          :min-score="activeSeries.minScore"
          :max-score="activeSeries.maxScore"
          :grid-lines="activeSeries.gridLines"
          :score-prefix="activeSeries.scorePrefix"
          :score-suffix="activeSeries.scoreSuffix"
          :axis-label-decimals="activeSeries.axisLabelDecimals"
        />
        <div v-else-if="loaded" class="dash-empty">
          <p>{{ t('dashboard.trend-empty') }}</p>
          <button class="btn btn-secondary btn-sm" type="button" @click="$emit('start-random-practice', 'all', 'reading')">{{ t('dashboard.random-reading') }}</button>
        </div>
        <p v-else-if="!dataError" class="dash-empty">{{ t('history.loading-practice-history') }}</p>
      </section>

      <ReadingOverviewPanel v-else-if="tile.id === 'start'"
        :reading-category-entries="readingCategoryEntries"
        :writing-entries="WRITING_ENTRIES"
        :error="error"
        :suite-error="suiteError"
        @browse-writing="browseWriting"
        @random-writing="randomWriting"
        @browse-category="(...args) => $emit('browse-category', ...args)"
        @start-random-practice="(...args) => $emit('start-random-practice', ...args)"
        @retry-load="(...args) => $emit('retry-load', ...args)"
      />
    <section v-else class="card dash-recent" aria-labelledby="dash-recent-title" data-dashboard-recent>
      <div class="panel-header">
        <h3 id="dash-recent-title" class="dash-panel-title"><span class="dash-panel-dot dash-panel-dot--grass" aria-hidden="true"></span>{{ labels.recent }}</h3>
        <RouterLink class="btn btn-ghost btn-sm" to="/history" data-dashboard-link="history">{{ t('dashboard.view-all') }} <DoodleIcon name="right" /></RouterLink>
      </div>
      <div v-if="recent.length" class="list">
        <button
          v-for="item in recent"
          :key="item.record.id"
          type="button"
          class="list-row dash-record"
          :data-record-id="item.record.id"
          :disabled="!item.record.detailRoute && !item.record.savedDetail"
          @click="openRecord(item.record)"
        >
          <span class="dash-tag list-row-lead" :data-activity="item.record.activity">{{ activityLabel(item.record.activity) }}</span>
          <span class="list-row-main">
            <span class="list-row-title">{{ item.record.title }}</span>
            <span class="list-row-meta">{{ recordDetail(item.record) }}</span>
          </span>
          <span class="dash-record__score list-row-trail">
            <small v-if="item.record.raw?.scoreEstimate">{{ t('history.offline-estimate') }}</small>
            <span class="t-num">{{ item.record.score.display }}</span>
            <span class="dash-record__time">{{ item.ago }}</span>
          </span>
        </button>
      </div>
      <MascotState
        v-else-if="loaded"
        kind="empty"
        class="dash-empty-state"
        :desc="t('dashboard.recent-empty')"
      />
      <p v-else-if="!dataError" class="dash-empty">{{ t('history.loading-practice-history') }}</p>
    </section>
      </div>
    </div>
    </div>

    <Teleport to="body">
      <div v-if="layoutModalOpen" class="atlas-paper">
        <div
          class="dialog-overlay"
          role="presentation"
          @click.self="closeLayoutModal"
        >
        <div
          class="dialog dialog-sm overview-layout-dialog"
          role="dialog"
          aria-modal="true"
          aria-labelledby="overview-layout-dialog-title"
          data-overview-layout-dialog
        >
          <header class="dialog-header">
            <h3 id="overview-layout-dialog-title">{{ t('dashboard.customize') }}</h3>
            <button
              type="button"
              class="btn-icon-tactile overview-layout-dialog__close"
              :aria-label="t('history.close')"
              @click="closeLayoutModal"
            >×</button>
          </header>
          <div class="dialog-body overview-layout-dialog__body">
            <p class="overview-layout-dialog__lead">{{ t('dashboard.customize-hint') }}</p>
            <div class="overview-layout-list">
              <div
                v-for="(tile, i) in layout"
                :key="tile.id"
                class="overview-layout-row"
                :class="{ 'is-hidden': tile.hidden }"
              >
                <span class="overview-layout-row__dot" :data-tile="tile.id" aria-hidden="true"></span>
                <span class="overview-layout-row__name">{{ labels[tile.id] }}</span>
                <div class="overview-layout-row__controls">
                  <button
                    type="button"
                    class="overview-pill-toggle"
                    :class="{ 'is-on': !tile.hidden }"
                    :aria-pressed="!tile.hidden ? 'true' : 'false'"
                    :disabled="saving || (!tile.hidden && visible.length === 1)"
                    @click="update(tile, 'hidden')"
                  >{{ t(tile.hidden ? 'dashboard.hidden' : 'dashboard.visible') }}</button>
                  <button
                    type="button"
                    class="overview-pill-toggle"
                    :class="{ 'is-on': tile.wide }"
                    :aria-pressed="tile.wide ? 'true' : 'false'"
                    :disabled="saving || tile.hidden"
                    @click="update(tile, 'wide')"
                  >{{ t('dashboard.full-width') }}</button>
                  <div class="overview-layout-row__order">
                    <button
                      type="button"
                      class="overview-order-btn"
                      :aria-label="t('dashboard.move-up', { name: labels[tile.id] })"
                      :disabled="saving || !i"
                      @click="move(i, -1)"
                    >↑</button>
                    <button
                      type="button"
                      class="overview-order-btn"
                      :aria-label="t('dashboard.move-down', { name: labels[tile.id] })"
                      :disabled="saving || i === layout.length - 1"
                      @click="move(i, 1)"
                    >↓</button>
                  </div>
                </div>
              </div>
            </div>
            <p v-if="layoutError" class="inline-message inline-message-error" role="alert">{{ t('dashboard.save-failed') }}</p>
          </div>
          <footer class="dialog-footer overview-layout-dialog__footer">
            <button type="button" class="btn btn-ghost btn-sm" :disabled="saving" @click="resetLayout">{{ t('dashboard.reset') }}</button>
            <button type="button" class="btn btn-primary btn-sm" @click="closeLayoutModal">{{ t('dashboard.done') }}</button>
          </footer>
        </div>
        </div>
      </div>
    </Teleport>
    <AtlasHistoryDialog v-if="importedRecord" :record="importedRecord" @close="importedRecord = null" />
  </div>
</template>

<script setup>
import AtlasHistoryDialog from '@/modules/history/components/AtlasHistoryDialog.vue'
import TodayStudy from './TodayStudy.vue'
import { useTauriPreferences } from '@/composables/useTauriPreferences.js'
import DoodleIcon from '@/components/DoodleIcon.vue'
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import LineChart from '@/components/LineChart.vue'
import MascotState from '@/components/mascot/MascotState.vue'
import ReadingOverviewPanel from '@/modules/practice-reading/components/ReadingOverviewPanel.vue'
import { useDashboard } from '@/modules/dashboard/useDashboard.js'
import { formatAverage, formatDelta } from '@/modules/dashboard/dashboardCore.js'
import { activityLabel, recordDetail } from '@/modules/history/records.js'
import { t, formatUiNumber } from '@/i18n/index.js'

defineProps({
  readingCategoryEntries: { type: Array, required: true },
  error: { type: String, default: '' },
  suiteError: { type: String, default: '' }
})

defineEmits([
  'browse-category',
  'start-random-practice',
  'retry-load'
])

const labels = computed(() => ({
  tasks: t('checklist.study-title'), trend: t('dashboard.trend'),
  start: t('listening.start-practice'), recent: t('dashboard.recent')
}))
const defaultLayout = () => Object.keys(labels.value).map(id => ({ id, wide: false, hidden: false }))
const preferences = useTauriPreferences(['overview-widgets'])
const layout = ref(defaultLayout())
const visible = computed(() => layout.value.filter(tile => !tile.hidden))
const saving = ref(false)
const layoutError = ref(false)
const layoutModalOpen = ref(false)

function openLayoutModal() {
  layoutError.value = false
  layoutModalOpen.value = true
}
function closeLayoutModal() {
  layoutModalOpen.value = false
}
function onModalKeydown(event) {
  if (event.key === 'Escape' && layoutModalOpen.value) closeLayoutModal()
}
watch(layoutModalOpen, (open) => {
  if (open) window.addEventListener('keydown', onModalKeydown)
  else window.removeEventListener('keydown', onModalKeydown)
})
onBeforeUnmount(() => window.removeEventListener('keydown', onModalKeydown))

function resetLayout() {
  void persist(defaultLayout())
}

defineExpose({ openLayoutModal })
watch(preferences.ready, ready => {
  if (!ready) return
  const saved = preferences.get('overview-widgets')
  if (!Array.isArray(saved)) return
  const order = new Map(layout.value.map(tile => [tile.id,tile]))
  const next = []
  for (const entry of saved) {
    if (!order.delete(entry?.id)) continue
    next.push({id:entry.id,wide:entry.wide === true,hidden:entry.hidden === true})
  }
  next.push(...order.values())
  if (next.some(tile => !tile.hidden)) layout.value = next
}, {immediate:true})
async function persist(next) {
  saving.value = true
  layoutError.value = false
  try {
    await preferences.setDurable('overview-widgets', next)
    layout.value = next
  } catch {
    layoutError.value = true
    layout.value = [...layout.value]
  } finally {
    saving.value = false
  }
}
function update(tile,field) {
  void persist(layout.value.map(item => item === tile ? {...item,[field]:!item[field]} : {...item}))
}
function move(i,delta) {
  const next = layout.value.map(item => ({...item}))
  next.splice(i+delta,0,...next.splice(i,1))
  void persist(next)
}
const router = useRouter()
const { dashboard, loaded, error: dataError, load } = useDashboard()
const ready = computed(() => loaded.value && !dataError.value)

const series = computed(() => dashboard.value.trendSeries)
const selectedTrendKey = ref('')
const activeSeries = computed(() => {
  const key = series.value.some((item) => item.key === selectedTrendKey.value)
    ? selectedTrendKey.value
    : dashboard.value.defaultTrendKey
  return series.value.find((item) => item.key === key) || null
})

const recent = computed(() => dashboard.value.recent)

function weekTile() {
  const { week } = dashboard.value
  const breakdown = week.breakdown.map(({ label, count }) => `${label} ${formatUiNumber(count)}`).join(' · ')
  return {
    key: 'week',
    code: '7D',
    label: t('dashboard.seven-days'),
    valueMain: ready.value ? formatUiNumber(week.total) : '—',
    valueUnit: ready.value ? t(week.total === 1 ? 'dashboard.session' : 'dashboard.sessions') : '',
    sub: ready.value ? breakdown || t('dashboard.no-practice') : '—'
  }
}

function averageTile(activity, label) {
  const average = dashboard.value[activity]
  const delta = formatDelta(activity, average.delta)
  const hasValue = ready.value && average.value !== null
  const formatted = hasValue ? formatAverage(activity, average.value) : '—'
  const hasPercent = hasValue && formatted.endsWith('%')
  return {
    key: activity,
    code: activity === 'reading' ? 'READ' : 'WRITE',
    label,
    valueMain: hasPercent ? formatted.slice(0, -1) : formatted,
    valueUnit: hasPercent ? '%' : '',
    sub: hasValue ? (average.count === 1 ? t('dashboard.last-one') : t('history.last-attempts', { p0: average.count })) : t('dashboard.no-data'),
    badge: hasValue && delta.text ? delta.text : hasValue ? (activity === 'writing' ? 'Band' : t('dashboard.average')) : '',
    delta: hasValue && delta.text ? { text: t('dashboard.change', { delta: delta.text }), tone: delta.tone } : null
  }
}

function streakTile() {
  const { streak, lastLabel } = dashboard.value
  return {
    key: 'streak',
    code: 'STREAK',
    label: t('dashboard.streak'),
    valueMain: ready.value ? formatUiNumber(streak) : '—',
    valueUnit: ready.value ? t(streak === 1 ? 'dashboard.day' : 'dashboard.days') : '',
    sub: lastLabel ? t('dashboard.latest', { time: lastLabel }) : t('dashboard.no-records'),
    badge: ready.value ? t(streak >= 7 ? 'dashboard.on-a-roll' : streak > 0 ? 'dashboard.active' : 'dashboard.start') : '',
    delta: null
  }
}

const tiles = computed(() => [
  weekTile(),
  averageTile('reading', t('history.reading-accuracy')),
  averageTile('writing', t('history.writing-band-score')),
  streakTile()
])

const importedRecord = ref(null)
function openRecord(record) {
  if (record.savedDetail) importedRecord.value = record
  else if (record.detailRoute) router.push(record.detailRoute).catch(() => {})
}

const WRITING_ENTRIES = computed(() => [
  { type: 'task1', label: 'T1', title: t('dashboard.task1') },
  { type: 'task2', label: 'T2', title: t('dashboard.task2') }
])

function browseWriting(type) {
  router.push({ name: 'TopicManage', query: { type } }).catch(() => {})
}

function randomWriting(type) {
  router.push({ name: 'Compose', query: { taskType: type } }).catch(() => {})
}
</script>

<style scoped>
.dash {
  display: grid;
  gap: var(--anth-space-5);
  min-width: 0;
}

.dash-kpis {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: var(--anth-space-4);
}

/* KPI tickets: tactile retro-brutalist pass cards with side notches & stub pills. */
.kpi {
  position: relative;
  display: flex;
  flex-direction: column;
  justify-content: space-between;
  min-height: 164px;
  padding: 0;
  overflow: clip;
  overflow-clip-margin: border-box;
  border: var(--border-width-thick) solid var(--border-ink);
  border-radius: 20px;
  box-shadow: var(--shadow-sm);
  isolation: isolate;
  transition: transform 140ms var(--anth-ease), box-shadow 140ms var(--anth-ease);
}

.kpi:hover {
  transform: translate(-2px, -2px);
  box-shadow: var(--shadow-press);
}

.kpi[data-kpi="week"] { background: var(--ink-primary); color: var(--bg-surface); }
.kpi[data-kpi="reading"] { background: var(--accent-cobalt); color: #FFF; }
.kpi[data-kpi="writing"] { background: var(--accent-vermilion); color: #FFF; }
.kpi[data-kpi="streak"] { background: var(--accent-mustard); color: var(--ink-primary); }

/* Signature ticket notches aligned with the dashed perforation line. */
.kpi::before,
.kpi::after {
  position: absolute;
  top: calc(100% - 46px);
  z-index: 2;
  width: 18px;
  height: 18px;
  box-sizing: border-box;
  border: var(--border-width-thick) solid transparent;
  border-radius: 50%;
  background: var(--bg-canvas);
  content: "";
  pointer-events: none;
}

.kpi::before {
  left: -10px;
  border-top-color: var(--border-ink);
  border-right-color: var(--border-ink);
  transform: translateY(-50%) rotate(45deg);
}

.kpi::after {
  right: -10px;
  border-bottom-color: var(--border-ink);
  border-left-color: var(--border-ink);
  transform: translateY(-50%) rotate(45deg);
}

.kpi-art {
  position: absolute;
  inset: 0;
  z-index: 0;
  border-radius: 18px;
  overflow: hidden;
  pointer-events: none;
}

.kpi-art::after {
  position: absolute;
  right: -12px;
  top: 28px;
  width: 90px;
  height: 90px;
  background-repeat: no-repeat;
  background-size: contain;
  content: "";
}

.kpi[data-kpi="week"] .kpi-art::after {
  background-image: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 100 100'%3E%3Cpath d='M50 4l9 27 27-10-14 25 24 14-28 4 4 28-22-18-22 18 4-28-28-4 24-14L14 21l27 10z' fill='%23F3B733' fill-opacity='.88'/%3E%3C/svg%3E");
  transform: rotate(-12deg);
}

.kpi[data-kpi="reading"] .kpi-art::after {
  background-image: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 100 100'%3E%3Ccircle cx='50' cy='50' r='26' fill='%23fff' fill-opacity='.22'/%3E%3Cellipse cx='50' cy='50' rx='46' ry='14' fill='none' stroke='%23fff' stroke-opacity='.5' stroke-width='5' transform='rotate(-20 50 50)'/%3E%3C/svg%3E");
}

.kpi[data-kpi="writing"] .kpi-art::after {
  background-image: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 100 100'%3E%3Cpath d='M8 70c10-30 22-30 28 0s18 30 26 0 20-34 30-6' fill='none' stroke='%23fff' stroke-opacity='.5' stroke-width='8' stroke-linecap='round'/%3E%3C/svg%3E");
}

.kpi[data-kpi="streak"] .kpi-art::after {
  background-image: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 100 100'%3E%3Cg fill='%23DA4729' fill-opacity='.85'%3E%3Ccircle cx='50' cy='24' r='18'/%3E%3Ccircle cx='76' cy='50' r='18'/%3E%3Ccircle cx='50' cy='76' r='18'/%3E%3Ccircle cx='24' cy='50' r='18'/%3E%3C/g%3E%3Ccircle cx='50' cy='50' r='13' fill='%231D1B18'/%3E%3C/svg%3E");
  transform: rotate(12deg);
}

.kpi-top {
  position: relative;
  z-index: 1;
  display: grid;
  gap: 8px;
  padding: 16px 20px 14px;
}

.kpi-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.kpi .stat-label {
  margin: 0;
  color: inherit;
  opacity: 0.9;
  font-size: 13px;
  font-weight: 700;
  letter-spacing: 0.01em;
  text-transform: none;
}

.kpi-code {
  font-family: var(--anth-font-mono);
  font-size: 10px;
  font-weight: 700;
  letter-spacing: 0.1em;
  opacity: 0.58;
}

.kpi .stat-value {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 3px;
  margin: 0;
  color: inherit;
  font-family: var(--anth-font-sans);
  font-size: 48px;
  font-weight: 800;
  line-height: 1;
  letter-spacing: -0.04em;
}

.kpi[data-kpi="week"] .stat-value { color: var(--accent-mustard); }

.kpi-unit {
  font-size: 20px;
  font-weight: 700;
  letter-spacing: 0;
  opacity: 0.82;
}

.kpi-stub {
  position: relative;
  z-index: 1;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  min-height: 46px;
  padding: 6px 20px;
  border-top: 1.5px dashed color-mix(in srgb, currentColor 28%, transparent);
}

.kpi-sub {
  margin: 0;
  color: inherit;
  opacity: 0.84;
  font-size: 12px;
  font-weight: 600;
  line-height: 1.3;
  white-space: normal;
  overflow-wrap: anywhere;
}

.kpi-pill {
  flex: none;
  display: inline-flex;
  align-items: center;
  padding: 2px 9px;
  border: 1.5px solid color-mix(in srgb, currentColor 65%, transparent);
  border-radius: var(--radius-pill);
  background: color-mix(in srgb, currentColor 10%, transparent);
  color: inherit;
  font-size: 11px;
  font-weight: 800;
  line-height: 1.35;
  white-space: nowrap;
}

.dash-panel-title {
  display: inline-flex;
  align-items: center;
  gap: 9px;
}

.dash-panel-dot {
  width: 11px;
  height: 11px;
  border: 1.5px solid var(--border-ink);
  border-radius: 50%;
  flex: none;
}

.dash-panel-dot--cobalt { background: var(--accent-cobalt); }
.dash-panel-dot--grass { background: var(--accent-grass); }

.widget { min-width:0; display:grid; grid-template-columns:minmax(0,1fr); }
.widget.wide,.widget:only-child { grid-column:1/-1; }
.dash-row {
  display: grid;
  grid-template-columns: repeat(2,minmax(0,1fr));
  gap: var(--anth-space-5);
  align-items: stretch;
}

.dash-trend,
.dash-recent {
  min-width: 0;
}

.dash-trend { display: flex; flex-direction: column; }
.dash-trend > .panel-header { flex: none; }

.dash .panel-header h3 {
  font-family: var(--anth-font-serif);
  font-size: 20px;
  font-weight: 800;
}

.dash-empty-state {
  margin: 0 auto;
  padding: var(--anth-space-5) 0;
}

.dash-empty {
  display: grid;
  justify-items: start;
  gap: var(--anth-space-3);
  margin: 0;
  padding: var(--anth-space-5) 0;
  color: var(--anth-ink-muted);
  font-size: var(--anth-text-small-size);
}

/* Recent attempts: activity badge, title, big score. */
.dash-recent > .list {
  display: grid;
  gap: 2px;
  border: 0;
  border-radius: 0;
  background: transparent;
  box-shadow: none;
  overflow: visible;
}

.dash-recent .dash-record {
  grid-template-columns: max-content minmax(0, 1fr) auto;
  width: 100%;
  min-height: 64px;
  padding: 10px 12px;
  border: 0;
  border-radius: 14px;
  background: transparent;
  color: inherit;
  font: inherit;
  text-align: left;
  cursor: pointer;
}

.dash-recent .dash-record + .dash-record::after {
  position: absolute;
  top: -1px;
  right: 12px;
  left: 12px;
  border-top: 1px dashed var(--anth-rule-strong);
  content: "";
}

.dash-recent .dash-record:not(:disabled):hover {
  background: var(--bg-surface-raised);
}

.dash-recent .dash-record:not(:disabled):hover + .dash-record::after,
.dash-recent .dash-record:not(:disabled):hover::after {
  border-color: transparent;
}

.dash-recent .dash-record:disabled {
  cursor: default;
}

.dash-recent .dash-record:focus-visible {
  outline: none;
  box-shadow: var(--anth-focus-ring);
}

.dash-recent .list-row-title {
  font-weight: 700;
}

.dash-record__score {
  display: grid;
  justify-items: end;
  gap: 2px;
  font-variant-numeric: tabular-nums;
}

.dash-record__score .t-num {
  font-size: 22px;
  font-weight: 800;
  line-height: 1;
  letter-spacing: -0.02em;
}

.dash-record__time {
  color: var(--anth-ink-faint);
  font-size: var(--anth-text-caption-size);
}

.dash-tag {
  justify-self: start;
  padding: 4px 10px;
  border: var(--border-width-thin) solid var(--border-ink);
  border-radius: var(--radius-pill);
  background: var(--accent-cobalt);
  color: var(--anth-ink-inverse);
  font-size: var(--anth-text-caption-size);
  font-weight: 700;
  white-space: nowrap;
}

.dash-tag[data-activity="writing"] { background: var(--accent-vermilion); }
.dash-tag[data-activity="listening"] { background: var(--accent-grass); }

@media (max-width: 900px) {
  .dash-kpis {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }

  .dash-row {
    grid-template-columns: minmax(0, 1fr);
  }
}

@media (max-width: 520px) {
  .dash-kpis {
    grid-template-columns: minmax(0, 1fr);
  }

  .dash-trend,
  .dash-recent {
    padding: var(--anth-space-4);
  }
}

.overview-layout-dialog {
  --dialog-width: 480px;
}

.overview-layout-dialog__close {
  min-width: 32px;
  height: 32px;
  padding: 0;
  font-size: 18px;
  line-height: 1;
}

.overview-layout-dialog__body {
  display: grid;
  gap: var(--anth-space-4);
  padding-top: var(--anth-space-4);
  padding-bottom: var(--anth-space-5);
}

.overview-layout-dialog__lead {
  margin: 0;
  color: var(--ink-secondary);
  font-size: var(--anth-text-small-size);
}

.overview-layout-list {
  display: grid;
  gap: 10px;
}

.overview-layout-row {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 10px 12px;
  border: var(--border-width-thin) solid var(--border-ink);
  border-radius: 12px;
  background: var(--bg-surface);
  transition: opacity 140ms ease, background-color 140ms ease;
}

.overview-layout-row.is-hidden {
  opacity: 0.62;
  background: var(--bg-surface-muted);
}

.overview-layout-row__dot {
  width: 11px;
  height: 11px;
  border: 1.5px solid var(--border-ink);
  border-radius: 50%;
  flex: none;
}

.overview-layout-row__dot[data-tile="tasks"] { background: var(--accent-mustard); }
.overview-layout-row__dot[data-tile="trend"] { background: var(--accent-cobalt); }
.overview-layout-row__dot[data-tile="start"] { background: var(--accent-vermilion); }
.overview-layout-row__dot[data-tile="recent"] { background: var(--accent-grass); }

.overview-layout-row__name {
  flex: 1;
  min-width: 0;
  font-size: 14px;
  font-weight: 700;
  color: var(--ink-primary);
}

.overview-layout-row__controls {
  display: inline-flex;
  align-items: center;
  gap: 6px;
}

.overview-pill-toggle {
  padding: 4px 10px;
  border: var(--border-width-thin) solid var(--border-ink);
  border-radius: var(--radius-pill);
  background: var(--bg-surface-raised);
  color: var(--ink-secondary);
  font: inherit;
  font-size: 12px;
  font-weight: 700;
  cursor: pointer;
  transition: background-color 120ms ease, color 120ms ease, transform 120ms ease, box-shadow 120ms ease;
}

.overview-pill-toggle.is-on {
  background: var(--accent-mustard);
  color: var(--ink-primary);
}

.overview-pill-toggle:hover:not(:disabled) {
  box-shadow: var(--shadow-active);
  transform: translate(-1px, -1px);
}

.overview-pill-toggle:disabled {
  opacity: 0.4;
  cursor: not-allowed;
}

.overview-layout-row__order {
  display: inline-flex;
  gap: 4px;
  margin-left: 2px;
}

.overview-order-btn {
  display: inline-grid;
  place-items: center;
  width: 28px;
  height: 28px;
  padding: 0;
  border: var(--border-width-thin) solid var(--border-ink);
  border-radius: 8px;
  background: var(--bg-surface-raised);
  color: var(--ink-primary);
  font: inherit;
  font-size: 13px;
  font-weight: 700;
  cursor: pointer;
  transition: background-color 120ms ease, transform 120ms ease, box-shadow 120ms ease;
}

.overview-order-btn:hover:not(:disabled) {
  background: var(--wash-cobalt);
  box-shadow: var(--shadow-active);
  transform: translate(-1px, -1px);
}

.overview-order-btn:disabled {
  opacity: 0.32;
  cursor: not-allowed;
}

.overview-layout-dialog__footer {
  justify-content: space-between;
}
</style>
