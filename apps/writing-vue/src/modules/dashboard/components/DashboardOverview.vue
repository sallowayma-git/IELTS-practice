<template>
  <div id="overview-view" class="view active" data-dashboard>
    <div class="dash">
    <MascotState v-if="dataError" kind="error" data-dashboard-error :title="dataError">
      <div class="empty-state-action">
        <button class="btn btn-secondary btn-sm" type="button" @click="load">重试</button>
      </div>
    </MascotState>

    <div class="dash-kpis" data-dashboard-kpis>
      <article v-for="tile in tiles" :key="tile.key" class="card kpi" :data-kpi="tile.key">
        <p class="stat-label">{{ tile.label }}</p>
        <p class="stat-value t-num">{{ tile.value }}</p>
        <p class="kpi-sub t-num">{{ tile.sub }}</p>
        <p v-if="tile.delta" :class="['stat-delta', 't-num', tile.delta.tone && `is-${tile.delta.tone}`]">{{ tile.delta.text }}</p>
      </article>
    </div>

    <details class="layout">
      <summary>调整总览</summary>
      <div v-for="(tile,i) in layout" :key="tile.id" class="layout-line">
        <label><input type="checkbox" :checked="!tile.hidden" :disabled="saving || (!tile.hidden && visible.length === 1)" @change="update(tile,'hidden')" /> {{ labels[tile.id] }}</label>
        <label><input type="checkbox" :checked="tile.wide" :disabled="saving" @change="update(tile,'wide')" /> 整行</label>
        <button class="btn btn-ghost btn-sm" :disabled="saving || !i" @click="move(i,-1)">上移</button>
        <button class="btn btn-ghost btn-sm" :disabled="saving || i === layout.length-1" @click="move(i,1)">下移</button>
      </div>
      <p v-if="layoutError" role="alert">布局保存失败，请重试。</p>
    </details>
    <div class="dash-row">
      <div v-for="tile in visible" :key="tile.id" class="widget" :class="{wide: tile.wide}">
      <TodayStudy v-if="tile.id === 'tasks'" />
      <section v-else-if="tile.id === 'trend'" class="card dash-trend" aria-labelledby="dash-trend-title" data-dashboard-trend :data-trend-activity="activeSeries?.key">
        <div class="panel-header">
          <h3 id="dash-trend-title">成绩走势</h3>
          <div v-if="series.length > 1" class="segmented segmented--dark toggle-group" role="group" aria-label="走势类型">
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
          :history-data="activeSeries.data"
          :min-score="activeSeries.minScore"
          :max-score="activeSeries.maxScore"
          :grid-lines="activeSeries.gridLines"
          :score-prefix="activeSeries.scorePrefix"
          :score-suffix="activeSeries.scoreSuffix"
          :axis-label-decimals="activeSeries.axisLabelDecimals"
        />
        <div v-else-if="loaded" class="dash-empty">
          <p>完成第一篇练习后，这里会出现走势。</p>
          <button class="btn btn-secondary btn-sm" type="button" @click="$emit('start-random-practice', 'all', 'reading')">随机开始一篇阅读</button>
        </div>
        <p v-else class="dash-empty">读取中…</p>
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
        <h3 id="dash-recent-title">最近练习</h3>
        <RouterLink class="btn btn-ghost btn-sm" to="/history" data-dashboard-link="history">查看全部 <DoodleIcon name="right" /></RouterLink>
      </div>
      <div v-if="recent.length" class="list">
        <button
          v-for="item in recent"
          :key="item.record.id"
          type="button"
          class="list-row dash-record"
          :data-record-id="item.record.id"
          :disabled="!item.record.detailRoute"
          @click="openRecord(item.record)"
        >
          <span class="dash-tag list-row-lead" :data-activity="item.record.activity">{{ activityLabel(item.record.activity) }}</span>
          <span class="list-row-main">
            <span class="list-row-title">{{ item.record.title }}</span>
            <span class="list-row-meta">{{ recordDetail(item.record) }}</span>
          </span>
          <span class="dash-record__score list-row-trail">
            <span class="t-num">{{ item.record.score.display }}</span>
            <span class="dash-record__time">{{ item.ago }}</span>
          </span>
        </button>
      </div>
      <MascotState
        v-else-if="loaded"
        kind="empty"
        class="dash-empty-state"
        desc="还没有练习记录。完成一篇阅读或写作后，会出现在这里。"
      />
      <p v-else class="dash-empty">读取中…</p>
    </section>
      </div>
    </div>
    </div>
  </div>
</template>

<script setup>
import TodayStudy from './TodayStudy.vue'
import { useTauriPreferences } from '@/composables/useTauriPreferences.js'
import DoodleIcon from '@/components/DoodleIcon.vue'
import { computed, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import LineChart from '@/components/LineChart.vue'
import MascotState from '@/components/mascot/MascotState.vue'
import ReadingOverviewPanel from '@/modules/practice-reading/components/ReadingOverviewPanel.vue'
import { useDashboard } from '@/modules/dashboard/useDashboard.js'
import { formatAverage, formatDelta } from '@/modules/dashboard/dashboardCore.js'
import { activityLabel, recordDetail } from '@/modules/history/records.js'
import { trendMood } from '@/components/mascot/moodFor.js'

defineProps({
  readingCategoryEntries: { type: Array, required: true },
  error: { type: String, default: '' },
  suiteError: { type: String, default: '' }
})

const emit = defineEmits([
  'browse-category',
  'start-random-practice',
  'retry-load',
  'mood'
])

const labels = { tasks:'今日学习', trend:'成绩走势', start:'开始练习', recent:'最近练习' }
const preferences = useTauriPreferences()
const layout = ref(Object.keys(labels).map(id => ({id, wide:false, hidden:false})))
const visible = computed(() => layout.value.filter(tile => !tile.hidden))
const saving = ref(false)
const layoutError = ref(false)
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

// Overview mood is only shown when the numbers are real; the header reads it via @mood.
const trend = computed(() => trendMood({
  delta: { reading: dashboard.value.reading.delta, writing: dashboard.value.writing.delta },
  streak: dashboard.value.streak,
  count: dashboard.value.reading.count + dashboard.value.writing.count
}))
watch(() => (ready.value ? trend.value : ''), (mood) => emit('mood', mood), { immediate: true })

function weekTile() {
  const { week } = dashboard.value
  return {
    key: 'week',
    label: '本周练习',
    value: ready.value ? String(week.total) : '—',
    sub: `阅读 ${week.reading} · 写作 ${week.writing}`,
    delta: null
  }
}

function averageTile(activity, label) {
  const average = dashboard.value[activity]
  const delta = formatDelta(activity, average.delta)
  const hasValue = ready.value && average.value !== null
  return {
    key: activity,
    label,
    value: hasValue ? formatAverage(activity, average.value) : '—',
    sub: hasValue ? `最近 ${average.count} 次` : '—',
    delta: hasValue && delta.text ? { text: `较前 10 次 ${delta.text}`, tone: delta.tone } : null
  }
}

function streakTile() {
  const { streak, lastLabel } = dashboard.value
  return {
    key: 'streak',
    label: '连续练习',
    value: ready.value ? `${streak} 天` : '—',
    sub: lastLabel ? `最近一次：${lastLabel}` : '暂无记录',
    delta: null
  }
}

const tiles = computed(() => [
  weekTile(),
  averageTile('reading', '阅读正确率'),
  averageTile('writing', '写作 Band'),
  streakTile()
])

function openRecord(record) {
  if (!record.detailRoute) return
  router.push(record.detailRoute).catch(() => {})
}

const WRITING_ENTRIES = Object.freeze([
  { type: 'task1', label: 'T1', title: '小作文 · 图表描述' },
  { type: 'task2', label: 'T2', title: '大作文 · 议论文' }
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

/* KPI tiles: the one place on the shell with colour fills and doodles. */
.kpi {
  position: relative;
  display: grid;
  align-content: start;
  gap: var(--anth-space-1);
  min-height: 148px;
  padding: 18px 22px;
  overflow: hidden;
  border-width: var(--border-width-thick);
  isolation: isolate;
}

.kpi[data-kpi="week"] { background: var(--ink-primary); color: var(--bg-surface); }
.kpi[data-kpi="reading"] { background: var(--accent-cobalt); color: #FFF; }
.kpi[data-kpi="writing"] { background: var(--accent-vermilion); color: #FFF; }
.kpi[data-kpi="streak"] { background: var(--accent-mustard); color: var(--ink-primary); }

.kpi :is(.stat-label, .kpi-sub, .stat-delta) {
  margin: 0;
  color: inherit;
  opacity: 0.85;
}

.kpi .stat-label {
  font-size: 13px;
  font-weight: 700;
  letter-spacing: 0.02em;
  text-transform: none;
}

.kpi .stat-value {
  margin: 6px 0 2px;
  color: inherit;
  font-size: 56px;
  font-weight: 800;
  line-height: 1;
  letter-spacing: -0.04em;
}

.kpi[data-kpi="week"] .stat-value { color: var(--accent-mustard); }

.kpi-sub {
  font-size: var(--anth-text-small-size);
  line-height: var(--anth-text-small-line);
}

.kpi::after {
  position: absolute;
  z-index: -1;
  right: -18px;
  bottom: -22px;
  width: 112px;
  height: 112px;
  background-repeat: no-repeat;
  background-size: contain;
  content: "";
}

.kpi[data-kpi="week"]::after {
  background-image: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 100 100'%3E%3Cpath d='M50 4l9 27 27-10-14 25 24 14-28 4 4 28-22-18-22 18 4-28-28-4 24-14L14 21l27 10z' fill='%23F2B634' fill-opacity='.9'/%3E%3C/svg%3E");
  transform: rotate(-12deg);
}

.kpi[data-kpi="reading"]::after {
  background-image: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 100 100'%3E%3Ccircle cx='50' cy='50' r='26' fill='%23fff' fill-opacity='.22'/%3E%3Cellipse cx='50' cy='50' rx='46' ry='14' fill='none' stroke='%23fff' stroke-opacity='.5' stroke-width='5' transform='rotate(-20 50 50)'/%3E%3C/svg%3E");
}

.kpi[data-kpi="writing"]::after {
  background-image: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 100 100'%3E%3Cpath d='M8 70c10-30 22-30 28 0s18 30 26 0 20-34 30-6' fill='none' stroke='%23fff' stroke-opacity='.55' stroke-width='8' stroke-linecap='round'/%3E%3C/svg%3E");
}

.kpi[data-kpi="streak"]::after {
  background-image: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 100 100'%3E%3Cg fill='%23E5533A' fill-opacity='.85'%3E%3Ccircle cx='50' cy='24' r='18'/%3E%3Ccircle cx='76' cy='50' r='18'/%3E%3Ccircle cx='50' cy='76' r='18'/%3E%3Ccircle cx='24' cy='50' r='18'/%3E%3C/g%3E%3Ccircle cx='50' cy='50' r='13' fill='%231F1D1A'/%3E%3C/svg%3E");
  transform: rotate(12deg);
}

.layout { justify-self:end; font-size:13px; }
.layout summary { cursor:pointer; text-align:right; }
.layout-line { display:flex; gap:12px; align-items:center; padding-block:3px; }
.layout-line label:first-child { flex:1; min-width:100px; }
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

.dash .panel-header h3 {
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
  grid-template-columns: 56px minmax(0, 1fr) auto;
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
</style>
