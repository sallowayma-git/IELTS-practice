<template>
  <section class="card history-trends" :class="{ 'is-collapsed': collapsed }" data-tour="history-widgets" aria-labelledby="history-trends-title">
    <div class="panel-header history-trends__head">
      <div class="history-trends__title">
        <span class="history-trends__dot" aria-hidden="true"></span>
        <h2 id="history-trends-title">{{ t('history.practice-widgets') }}</h2>
      </div>
      <div class="history-trends__head-actions">
        <button
          type="button"
          class="btn btn-secondary btn-sm"
          :aria-expanded="!collapsed ? 'true' : 'false'"
          @click="collapsed = !collapsed"
        >{{ collapsed ? '展开图表' : '收起图表' }}</button>
        <button type="button" class="btn-icon-tactile history-trends__settings"
          :aria-label="t('history.configure-widgets')" :title="t('history.configure-widgets')" aria-haspopup="dialog" :disabled="!preferences.ready.value || saving" @click="openSettings">
          <DoodleIcon name="settings" tone="plain" />
        </button>
      </div>
    </div>

    <div v-if="!collapsed && widgets.length" class="history-trends__grid">
      <article v-for="widget in widgets" :key="widget.id" class="history-widget"
        :class="{ 'history-widget--wide': widget.width === 'wide' }" :data-widget="widget.id">
        <header class="history-widget__head">
          <h3>{{ widget.title }}</h3>
          <span v-if="(widget.id === 'writing-criteria' || (widget.id === 'writing-radar' && widget.activity === 'writing')) && rows.length" class="history-widget__caption">{{ criteriaScope }} · {{ criteria.count }} {{ t('history.attempts') }}</span>
        </header>
        <div v-if="widget.subjects.length" class="history-widget__filters">
          <div class="widget-settings-segments" role="group" :aria-label="widget.title + t('history.subject')">
            <button v-for="subject in widget.subjects" :key="subject" type="button" :aria-pressed="widget.activity === subject"
              :disabled="saving" @click="choose(widget.id, { activity: subject })">{{ ACTIVITIES[subject].label }}</button>
          </div>
          <div v-if="widget.id === 'writing-radar' && widget.activity !== 'writing'" class="widget-settings-segments" role="group" :aria-label="t('history.radar-chart-metric')">
            <button v-for="metric in metrics" :key="metric.id" type="button" :aria-pressed="widget.metric === metric.id"
              :disabled="saving" @click="choose(widget.id, { metric: metric.id })">{{ metric.label }}</button>
          </div>
        </div>
        <p v-if="widgetError" class="history-widget__caption" role="status">{{ widgetError }}</p>
        <div v-if="widget.id === 'score-trends'" class="history-score-grid"
          :class="{ 'history-score-grid--wide': widget.width === 'wide' }">
          <section v-for="{ subject, series } in widget.charts" :key="subject" :data-trend-scale="subject" class="history-score-series">
            <header class="history-widget__head">
              <h4 class="history-score-series__title"><span class="history-score-series__dot" :data-subject="subject" aria-hidden="true"></span>{{ ACTIVITIES[subject].trend.title }}</h4>
              <span v-if="series?.data.length" class="history-widget__caption">{{ caption(series) }}</span>
            </header>
            <LineChart v-if="series?.data.length" v-bind="chartProps(series)" compact :plot-height="190" :point-limit="config.limit" />
            <p v-else class="history-widget__empty">{{ t('history.no-scores-in-this-range') }}</p>
          </section>
        </div>
        <HistoryPracticeHeatmap v-else-if="widget.id === 'practice-heatmap'" :revision="revision" :online-suites="onlineSuites" />
        <HistoryReviewWidget v-else-if="catalog[widget.id].review" :kind="widget.id" :records="records" />
        <template v-else-if="widget.id === 'question-mix' || (widget.id === 'writing-radar' && widget.activity !== 'writing')">
          <p v-if="questionLoading" class="history-widget__empty" role="status">{{ t('history.counting-answers-in-your-practice-history') }}</p>
          <p v-else-if="questionError" class="history-widget__empty" role="status">{{ questionError }}</p>
          <HistoryQuestionChart v-else :activity="widget.activity" :items="questionStats.filter(stat => stat.activity === widget.activity)"
            :metric="widget.metric" :chart="widget.id === 'question-mix' ? 'donut' : 'radar'" />
        </template>
        <p v-else-if="!rows.length" class="history-widget__empty">{{ t('history.no-writing-scores-available') }}</p>
        <HistoryRadar v-else-if="widget.id === 'writing-radar'" :rows="rows" />
        <table v-else class="table history-widget__table">
          <thead>
            <tr><th scope="col">{{ t('history.criterion') }}</th><th scope="col" class="num">{{ t('history.latest') }}</th><th scope="col" class="num">{{ t('history.average') }}</th><th scope="col" class="num">{{ t('history.difference') }}</th></tr>
          </thead>
          <tbody>
            <tr v-for="row in rows" :key="row.key">
              <th scope="row">{{ row.label }}</th>
              <td class="num">{{ row.latest.toFixed(1) }}</td>
              <td class="num">{{ row.average.toFixed(1) }}</td>
              <td class="num">{{ formatDifference(row.latest - row.average) }}</td>
            </tr>
          </tbody>
        </table>
      </article>
    </div>
    <p v-else-if="!collapsed" class="history-trends__empty">{{ t('history.use-the-settings-button-to-add') }}</p>

    <Teleport to="#app > .app-shell" defer>
      <dialog ref="dialog" class="atlas-paper history-widget-settings" aria-labelledby="history-widget-settings-title" @cancel="cancelDialog">
        <form class="history-widget-settings__form" @submit.prevent="save">
          <header class="history-widget-settings__head">
            <h2 id="history-widget-settings-title">{{ t('history.configure-widgets') }}</h2>
            <button type="button" class="btn btn-ghost btn-sm" :disabled="saving" @click="dialog?.close()">{{ t('history.close') }}</button>
          </header>

          <section v-for="group in widgetGroups" :key="group.title" class="widget-settings-group">
            <h3>{{ group.title }}</h3>
            <p v-if="!group.widgets.length" class="widget-settings-group__empty">{{ group.empty }}</p>
            <div v-else class="widget-settings-grid">
              <article v-for="widget in group.widgets" :key="widget.id" class="widget-settings-card"
                :class="{ 'widget-settings-card--available': !group.enabled }">
                <div class="widget-settings-card__head">
                  <span class="widget-settings-card__icon" :class="'widget-settings-card__icon--' + catalog[widget.id].preview">
                    <svg width="21" height="21" viewBox="0 0 24 24" fill="none" stroke="currentColor"
                      stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                      <path v-if="widget.id === 'score-trends'" d="M4 4v16h16M6 15l4-4 4 2 5-6" />
                      <path v-else-if="widget.id === 'writing-radar'" d="m12 3 9 9-9 9-9-9 9-9Zm0 4 5 5-5 5-5-5 5-5Z" />
                      <circle v-else-if="widget.id === 'question-mix'" cx="12" cy="12" r="8" />
                      <path v-if="widget.id === 'question-mix'" d="M12 4v8h8" />
                      <path v-if="widget.id === 'writing-criteria'" d="M4 5h16v14H4zM4 10h16M4 14h16M11 10v9" />
                      <path v-if="widget.id === 'practice-rhythm' || widget.id === 'practice-heatmap'" d="M4 6h16v14H4zM4 10h16M8 3v5m8-5v5m-8 6h2m4 0h2" />
                      <path v-if="widget.id === 'recent-performance'" d="M4 16l5-5 4 3 7-8m-5 0h5v5" />
                      <path v-if="widget.id === 'review-priority'" d="M5 5h14v12H9l-4 4zm4 4h6m-6 4h6" />
                    </svg>
                  </span>
                  <div class="widget-settings-card__identity">
                    <h4>{{ widgetTitle(widget) }}</h4>
                    <small v-if="widget.id === 'writing-radar' && widget.activity">{{ ACTIVITIES[widget.activity].label }}</small>
                    <small v-else-if="catalog[widget.id].description">{{ catalog[widget.id].description }}</small>
                  </div>
                  <button v-if="group.enabled" type="button" class="btn btn-ghost btn-sm widget-settings-card__pill"
                    :aria-label="t('history.remove') + catalog[widget.id].label" :disabled="saving" @click="toggle(widget.id, false)">{{ t('history.remove') }}</button>
                  <button v-else type="button" class="btn btn-secondary btn-sm widget-settings-card__pill"
                    :aria-label="t('history.add') + catalog[widget.id].label"
                    :disabled="saving || (widget.id === 'score-trends' && !availableSubjects.length)" @click="toggle(widget.id, true)"><DoodleIcon name="plus" tone="olive" /> {{ t('history.add') }}</button>
                </div>

                <div v-if="widget.id === 'score-trends'" class="widget-score-options" role="group" :aria-label="t('history.subject-for-accuracy-or-band-score')">
                  <label v-for="subject in subjects" :key="subject">
                    <input type="checkbox" :checked="(group.enabled ? widget.activities : availableSubjects).includes(subject)"
                      :disabled="saving || (group.enabled && widget.activities.length === 1 && widget.activities.includes(subject))"
                      @change="selectTrendSubject(group.enabled ? widget : null, subject, $event.target.checked)" />
                    {{ ACTIVITIES[subject].label }}
                  </label>
                </div>

                <div v-if="group.enabled" class="widget-settings-card__controls">
                  <div class="widget-settings-segments" role="group" :aria-label="catalog[widget.id].label + t('history.width')">
                    <button v-for="width in widths" :key="width.id" type="button" :aria-pressed="widget.width === width.id"
                      :disabled="saving" @click="widget.width = width.id">{{ width.label }}</button>
                  </div>
                  <div class="widget-settings-segments" role="group" :aria-label="catalog[widget.id].label + t('history.order')">
                    <button type="button" :aria-label="t('history.move-up') + catalog[widget.id].label"
                      :disabled="saving || draft.widgets[0]?.id === widget.id" @click="move(widget.id, -1)"><DoodleIcon name="up" tone="sky" /></button>
                    <button type="button" :aria-label="t('history.move-down') + catalog[widget.id].label"
                      :disabled="saving || draft.widgets.at(-1)?.id === widget.id" @click="move(widget.id, 1)"><DoodleIcon name="down" /></button>
                  </div>
                </div>
              </article>
            </div>
          </section>

          <div class="history-widget-settings__footer">
            <label class="history-widget-settings__range">
              {{ t('history.trend-range') }}
              <select v-model.number="draft.limit" class="select" :disabled="saving">
                <option v-for="count in ranges" :key="count" :value="count">{{ t('history.recent') }} {{ count }} {{ t('reading.attempts-2') }}</option>
              </select>
            </label>
            <div class="history-widget-settings__actions">
              <button type="button" class="btn btn-ghost btn-sm" :disabled="saving" @click="draft = defaultConfig()">{{ t('history.restore-defaults') }}</button>
              <button type="submit" class="btn btn-primary" :disabled="saving">{{ saving ? t('reading.saving-2') : t('history.save-layout') }}</button>
            </div>
          </div>
          <p v-if="saveError" class="inline-message inline-message-error" role="alert">{{ saveError }}</p>
        </form>
      </dialog>
    </Teleport>
  </section>
</template>

<script setup>
import { t } from '../../../i18n/index.js'
import DoodleIcon from '@/components/DoodleIcon.vue'
import { computed, ref, watch } from 'vue'
import { getQuestionHistoryStatistics, listHistory } from '@/api/history-repository.js'
import { ACTIVITIES, buildTrendSeries, toRecord } from '../records.js'
import LineChart from '@/components/LineChart.vue'
import { useTauriPreferences } from '@/composables/useTauriPreferences.js'
import HistoryRadar from './HistoryRadar.vue'
import HistoryQuestionChart from './HistoryQuestionChart.vue'
import HistoryReviewWidget from './HistoryReviewWidget.vue'
import HistoryPracticeHeatmap from './HistoryPracticeHeatmap.vue'

const props = defineProps({
  seriesList: { type: Array, required: true },
  records: { type: Array, required: true },
  onlineSuites: { type: Array, default: () => [] },
  historyActivity: { type: String, default: '' },
  revision: { type: Number, default: 0 },
  criteria: { type: Object, default: null },
  criteriaScope: { type: String, default: t('history.all-scored-writing') }
})

const emit = defineEmits(['criteria-enabled'])
const collapsed = ref(false)

const catalog = {
  'score-trends': { label: t('history.accuracy-band-score'), preview: 'reading' },
  'writing-radar': { label: t('history.skill-radar'), preview: 'writing' },
  'writing-criteria': { label: t('history.writing-criteria-table'), preview: 'writing' },
  'question-mix': { label: t('history.mistake-breakdown'), preview: 'reading' },
  'practice-rhythm': { label: t('history.practice-rhythm'), description: t('history.practice-volume-and-time-over-the'), preview: 'reading', review: true },
  'practice-heatmap': { label: t('history.practice-heatmap'), description: t('history.view-daily-practice-by-month'), preview: 'reading' },
  'recent-performance': { label: t('history.recent-performance'), description: t('history.last-5-attempts-versus-the-previous'), preview: 'writing', review: true },
  'review-priority': { label: t('history.review-priorities'), description: t('history.open-recent-practice-to-review'), preview: 'writing', review: true }
}
const ranges = [5, 15, 30]
const subjects = ['reading', 'listening', 'writing']
const metrics = [
  { id: 'wrong', label: t('history.incorrect') },
  { id: 'correct', label: t('history.correct') },
  { id: 'accuracy', label: t('reading.accuracy') }
]

function widgetSubjects(id) {
  if (id === 'question-mix') return subjects.slice(0, 2)
  return id === 'writing-radar' ? subjects : []
}

function widgetTitle(widget, dashboard = false) {
  const entry = catalog[widget.id]
  if (dashboard && widget.id === 'writing-radar' && widget.activity === 'writing') return t('history.writing-criteria-radar-chart')
  return entry.label
}

function normalizeWidget(widget) {
  const { id } = widget
  const fallback = id === 'question-mix' ? 'reading' : 'writing'
  const result = { id, width: widget.width === 'wide' ? 'wide' : 'standard' }
  if (id === 'score-trends') {
    const chosen = subjects.filter(subject => widget.activities?.includes(subject))
    result.activities = chosen.length ? chosen : ['reading', 'writing']
  }
  if (widgetSubjects(id).length) {
    result.activity = widgetSubjects(id).includes(widget.activity) ? widget.activity : fallback
  }
  if (id === 'writing-radar') result.metric = metrics.some(metric => metric.id === widget.metric) ? widget.metric : 'wrong'
  return result
}
const widths = [{ id: 'standard', label: t('history.standard') }, { id: 'wide', label: t('history.full-width') }]
const preferenceKey = 'history-widgets'
const preferences = useTauriPreferences()

function defaultConfig() {
  return { limit: 15, widgets: [normalizeWidget({ id: 'score-trends', width: 'wide' })] }
}

function readConfig() {
  const saved = preferences.get(preferenceKey, null)
  if (Array.isArray(saved?.widgets)) {
    const widgets = new Map()
    for (const widget of saved.widgets) {
      if (widget?.id === 'reading-trend' || widget?.id === 'writing-trend') {
        const previous = widgets.get('score-trends')
        const activity = subjects.includes(widget.activity) ? widget.activity : widget.id.replace('-trend', '')
        widgets.set('score-trends', normalizeWidget({
          id: 'score-trends',
          width: previous && !previous.activities.includes(activity) ? 'wide' : previous?.width || widget.width,
          activities: [...(previous?.activities || []), activity]
        }))
      } else if (Object.hasOwn(catalog, widget?.id) && !widgets.has(widget.id)) {
        widgets.set(widget.id, normalizeWidget(widget))
      }
    }
    return { widgets: [...widgets.values()], limit: ranges.includes(saved.limit) ? saved.limit : 15 }
  }
  return defaultConfig()
}

const config = ref(defaultConfig())
const draft = ref(defaultConfig())
const availableSubjects = ref(['reading', 'writing'])
const dialog = ref(null)
const saving = ref(false)
const saveError = ref('')
const widgetError = ref('')
const extraTrends = ref({})
const questionStats = ref([])
const questionError = ref('')
const questionLoading = ref(false)
watch(preferences.ready, (ready) => { if (ready) config.value = readConfig() }, { immediate: true })
watch(() => config.value.widgets.some(widget => widget.id === 'writing-criteria' ||
  (widget.id === 'writing-radar' && widget.activity === 'writing')),
  enabled => emit('criteria-enabled', enabled), { immediate: true })

const usesQuestionStats = computed(() => config.value.widgets.some(widget =>
  widget.id === 'question-mix' || (widget.id === 'writing-radar' && widget.activity !== 'writing')))
watch([usesQuestionStats, () => props.revision], async ([enabled], _, onCleanup) => {
  let current = true
  onCleanup(() => { current = false })
  questionLoading.value = enabled
  questionError.value = ''
  if (!enabled) return
  try {
    const stats = await getQuestionHistoryStatistics()
    if (current) questionStats.value = stats
  } catch {
    if (current) questionError.value = t('history.could-not-load-question-statistics')
  } finally {
    if (current) questionLoading.value = false
  }
}, { immediate: true })

const extraSubjects = computed(() => {
  if (!props.historyActivity) return ''
  const trend = config.value.widgets.find(widget => widget.id === 'score-trends')
  return (trend?.activities || []).filter(subject => subject !== props.historyActivity).join(',')
})
watch([extraSubjects, () => props.revision], async ([requested], _, onCleanup) => {
  let current = true
  onCleanup(() => { current = false })
  if (!requested) return
  const entries = await Promise.all(requested.split(',').map(async activity => {
    try {
      const query = ACTIVITIES[activity].score
      const page = await listHistory({ activity, limit: 30, minScore: 0, scoreScale: query.scale })
      const [series] = buildTrendSeries(page.items.map(toRecord), 30)
      return [activity, series && { ...series, total: page.total }]
    } catch {
      return [activity, null]
    }
  }))
  if (current) extraTrends.value = Object.fromEntries(entries)
}, { immediate: true })

const widgetGroups = computed(() => {
  const enabled = new Set(draft.value.widgets.map(widget => widget.id))
  return [
    { title: t('history.visible'), widgets: draft.value.widgets, enabled: true, empty: t('history.no-visible-widgets') },
    { title: t('history.available'), widgets: Object.keys(catalog).filter(id => !enabled.has(id)).map(id => ({ id })),
      enabled: false, empty: t('history.all-widgets-are-visible') }
  ]
})
const widgets = computed(() => config.value.widgets.map(widget => ({
  ...widget,
  title: widgetTitle(widget, true),
  subjects: widgetSubjects(widget.id),
  charts: (widget.activities || []).map(subject => {
    const series = props.historyActivity && subject !== props.historyActivity
      ? extraTrends.value[subject]
      : props.seriesList.find(item => item.key === subject)
    return { subject, series: series && { ...series, data: series.data.slice(-config.value.limit) } }
  })
})))
const rows = computed(() => {
  const criteria = props.criteria
  if (!(criteria?.count > 0)) return []
  const task = props.criteriaScope === 'Task 1' ? t('history.task-achievement') : props.criteriaScope === 'Task 2' ? t('history.task-response') : t('history.task-performance')
  return [['tr_ta', task], ['cc', t('history.coherence-and-cohesion')], ['lr', t('history.lexical-resource')], ['gra', t('history.grammatical-range-and-accuracy')]]
    .map(([key, label]) => ({ key, label, latest: criteria.latest[key], average: criteria.average[key] }))
})

function chartProps({ data, minScore, maxScore, gridLines, scorePrefix, scoreSuffix, axisLabelDecimals }) {
  return { historyData: data, minScore, maxScore, gridLines, scorePrefix, scoreSuffix, axisLabelDecimals }
}

function caption(series) {
  return series.total > series.data.length ? t('history.last-attempts', { p0: (series.data.length) }) : t('history.total-attempts', { p0: (series.total) })
}

function formatDifference(value) {
  return `${value >= 0.05 ? '+' : ''}${(Math.abs(value) < 0.05 ? 0 : value).toFixed(1)}`
}

function openSettings() {
  draft.value = { limit: config.value.limit, widgets: config.value.widgets.map(widget => ({ ...widget })) }
  availableSubjects.value = ['reading', 'writing']
  saveError.value = ''
  dialog.value?.showModal()
}

function toggle(id, checked) {
  if (checked) {
    const input = id === 'score-trends' ? { id, width: 'wide', activities: availableSubjects.value } : { id }
    draft.value.widgets.push(normalizeWidget(input))
  } else {
    if (id === 'score-trends') availableSubjects.value = draft.value.widgets.find(widget => widget.id === id).activities
    draft.value.widgets = draft.value.widgets.filter(widget => widget.id !== id)
  }
}

function selectTrendSubject(widget, subject, checked) {
  const selected = widget ? widget.activities : availableSubjects.value
  const next = checked ? [...selected, subject] : selected.filter(item => item !== subject)
  if (widget) widget.activities = subjects.filter(item => next.includes(item))
  else availableSubjects.value = next
}

function move(id, offset) {
  const list = draft.value.widgets
  const index = list.findIndex(widget => widget.id === id)
  const target = index + offset
  if (index < 0 || target < 0 || target >= list.length) return
  const [widget] = list.splice(index, 1)
  list.splice(target, 0, widget)
}

function cancelDialog(event) {
  if (saving.value) event.preventDefault()
}

async function choose(id, patch) {
  if (saving.value) return
  saving.value = true
  widgetError.value = ''
  try {
    const next = {
      ...config.value,
      widgets: config.value.widgets.map(widget => widget.id === id ? normalizeWidget({ ...widget, ...patch }) : widget)
    }
    await preferences.setDurable(preferenceKey, next)
    config.value = next
  } catch {
    widgetError.value = t('history.could-not-save-widget-settings-try')
  } finally {
    saving.value = false
  }
}

async function save() {
  if (saving.value) return
  saving.value = true
  saveError.value = ''
  try {
    const next = { limit: draft.value.limit, widgets: draft.value.widgets.map(widget => ({ ...widget })) }
    await preferences.setDurable(preferenceKey, next)
    config.value = next
    dialog.value?.close()
  } catch {
    saveError.value = t('history.could-not-save-the-layout-try')
  } finally {
    saving.value = false
  }
}
</script>

<style scoped>
.atlas-paper .history-trends { display: grid; gap: var(--anth-space-3); padding: var(--anth-space-4) var(--anth-space-5); }
.atlas-paper .history-trends.is-collapsed { gap: 0; }
.atlas-paper .history-trends.is-collapsed .panel-header { border-bottom: 0; padding-bottom: 0; }
.history-trends__head { margin-bottom: 0; padding-bottom: var(--anth-space-3); }
.history-trends__title, .history-widget__head { display: flex; align-items: center; gap: 9px; }
.history-trends__dot { width: 11px; height: 11px; border: 1.5px solid var(--border-ink); border-radius: 50%; background: var(--accent-cobalt); flex: none; }
.history-trends__head-actions { display: inline-flex; align-items: center; gap: 8px; }
.history-trends__settings { width: 34px; min-width: 34px; min-height: 34px; height: 34px; padding: 0; }
.history-trends__grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: var(--anth-space-3); }
.history-widget {
  min-width: 0;
  padding: var(--anth-space-3);
  border: 1.5px dashed var(--anth-rule-strong);
  border-radius: 14px;
  background: var(--bg-surface-raised);
}
.history-widget:only-child {
  padding: 0;
  border: 0;
  background: transparent;
}
.history-widget--wide, .history-widget:only-child { grid-column: 1 / -1; }
.history-widget__head { justify-content: space-between; flex-wrap: wrap; margin-bottom: var(--anth-space-2); }
.history-widget__head :is(h3, h4) { margin: 0; font-size: var(--anth-text-body-size); font-weight: 800; }
.history-score-grid { display: grid; gap: var(--anth-space-3); }
.history-score-grid--wide { grid-template-columns: repeat(2, minmax(0, 1fr)); }
.history-score-series {
  min-width: 0;
  padding: var(--anth-space-3) var(--anth-space-4);
  border: var(--border-width-thin) solid var(--border-ink);
  border-radius: 14px;
  background: var(--bg-surface-raised);
}
.history-score-series:only-child { grid-column: 1 / -1; }
.history-score-series__title { display: inline-flex; align-items: center; gap: 7px; font-weight: 700; }
.history-score-series__dot { width: 9px; height: 9px; border: 1.5px solid var(--border-ink); border-radius: 50%; background: var(--accent-cobalt); flex: none; }
.history-score-series__dot[data-subject="writing"] { background: var(--accent-vermilion); }
.history-score-series__dot[data-subject="listening"] { background: var(--accent-grass); }
.history-widget__filters { display: flex; flex-wrap: wrap; gap: var(--anth-space-2); margin-bottom: var(--anth-space-3); }
.history-widget__caption, .history-widget__empty, .history-trends__empty { color: var(--anth-ink-muted); font-size: var(--anth-text-small-size); }
.history-widget__empty { margin: 0; min-height: 9rem; display: grid; place-items: center; }
.history-trends__empty { margin: 0; }
.history-widget__table { table-layout: fixed; }
.history-widget__table th:first-child { width: 43%; }
.history-widget-settings {
  box-sizing: border-box;
  width: min(43rem, calc(100% - 2rem));
  min-height: 0;
  height: fit-content;
  max-height: calc(100dvh - 2rem);
  margin: auto;
  padding: clamp(1rem, 3vw, 1.75rem);
  background: var(--anth-surface-raised);
  color: var(--anth-ink);
  border: var(--border-width-thin) solid var(--border-ink);
  border-radius: var(--radius-window);
  box-shadow: var(--shadow-md);
}
.history-widget-settings::backdrop { background: rgb(28 25 21 / 45%); }
.history-widget-settings__form { display: grid; gap: var(--anth-space-4); }
.history-widget-settings__head, .history-widget-settings__footer,
.history-widget-settings__range, .history-widget-settings__actions {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: var(--anth-space-2);
}
.history-widget-settings__head, .history-widget-settings__footer { justify-content: space-between; }
.history-widget-settings__head h2 { margin: 0; font-size: var(--anth-text-lg); }
.history-widget-settings__head .btn, .history-widget-settings__actions .btn { border-radius: 999px; }
.history-widget-settings__footer {
  padding: var(--anth-space-2) var(--anth-space-3);
  border-radius: var(--anth-radius-card);
  background: var(--anth-canvas);
}
.history-widget-settings__range .select { width: auto; border-radius: 999px; }
.widget-settings-group { display: grid; gap: var(--anth-space-2); min-width: 0; }
.widget-settings-group h3 {
  margin: 0;
  color: var(--anth-ink-muted);
  font-family: var(--anth-font-sans);
  font-size: var(--anth-text-small-size);
  font-weight: var(--anth-weight-semibold);
}
.widget-settings-group__empty { margin: 0; color: var(--anth-ink-muted); font-size: var(--anth-text-small-size); }
.widget-settings-grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: var(--anth-space-2); }
.widget-settings-card {
  display: grid;
  gap: var(--anth-space-2);
  min-width: 0;
  padding: var(--anth-space-3);
  border: 1px solid var(--anth-rule);
  border-radius: 16px;
}
.widget-settings-card--available { background: var(--anth-canvas); }
.widget-settings-card__head {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr) auto;
  align-items: center;
  gap: var(--anth-space-2);
}
.widget-settings-card__identity small { color: var(--anth-ink-muted); font-size: var(--anth-text-small-size); }
.widget-settings-card__head h4 { margin: 0; font-size: var(--anth-text-body-size); }
.widget-settings-card__icon {
  display: grid;
  width: 2.25rem;
  height: 2.25rem;
  place-items: center;
  border-radius: 10px;
  color: var(--anth-ink);
  background: var(--anth-canvas);
}
.widget-settings-card__icon--reading { color: var(--anth-success); }
.widget-settings-card__icon--writing { color: var(--anth-accent); }
.widget-settings-card--available .widget-settings-card__icon { background: var(--anth-surface-raised); }
.widget-settings-card__pill { border-radius: 999px; white-space: nowrap; }
.widget-score-options { display: flex; flex-wrap: wrap; gap: var(--anth-space-1); }
.widget-score-options label {
  display: inline-flex;
  align-items: center;
  gap: .3rem;
  min-height: 2rem;
  padding: .15rem .5rem;
  border: 1px solid var(--anth-rule);
  border-radius: 999px;
  font-size: var(--anth-text-small-size);
  cursor: pointer;
}
.widget-score-options label:has(input:checked) {
  background: var(--anth-surface-raised);
  color: var(--anth-ink);
  border-color: var(--anth-ink-muted);
}
.widget-score-options input { margin: 0; accent-color: var(--anth-accent); }
.widget-settings-card__controls { display: flex; justify-content: space-between; flex-wrap: wrap; gap: var(--anth-space-2); }
.widget-settings-segments {
  display: inline-flex;
  gap: 2px;
  padding: 3px;
  border-radius: 999px;
  background: var(--anth-canvas);
}
.widget-settings-segments button {
  min-width: 2rem;
  min-height: 2rem;
  padding-inline: .45rem;
  border: 0;
  border-radius: inherit;
  background: transparent;
  color: var(--anth-ink);
  font: inherit;
  font-size: var(--anth-text-small-size);
  cursor: pointer;
}
.widget-settings-segments button[aria-pressed="true"], .widget-settings-segments button:enabled:hover {
  background: var(--anth-surface-raised);
  box-shadow: var(--anth-shadow-1);
}
.widget-settings-segments button:disabled { opacity: .4; cursor: default; }
@media (max-width: 32rem) {
  .widget-settings-grid { grid-template-columns: minmax(0, 1fr); }
  .widget-settings-segments button { min-width: 2.5rem; min-height: 2.5rem; }
}
@media (max-width: 740px) {
  .history-trends__grid, .history-score-grid--wide { grid-template-columns: minmax(0, 1fr); }
}
</style>
