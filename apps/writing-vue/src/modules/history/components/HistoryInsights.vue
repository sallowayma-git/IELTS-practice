<template>
  <div class="insights" :class="{ 'insights--passages': id === 'passages' }">
    <p v-if="isRevision" class="note">{{ t('history.revision-note') }}</p>
    <p v-if="widget.slow" class="note">{{ t('history.slow-note', { seconds: widget.threshold }) }}</p>
    <p v-if="id === 'slow-revisions'" class="note">{{ t('history.slow-base') }}</p>
    <p v-if="id === 'edit-time'" class="note">{{ t('history.edit-note') }}</p>
    <p v-if="!items.length || (byKind && !rows.length)" class="empty">{{ t(isRevision ? 'history.no-decisions' : 'history.no-sample') }}</p>

    <div v-else-if="id === 'hours'">
      <div class="hours">
        <span></span><span v-for="h in 6" :key="h">{{ (h - 1) * 4 }}h</span>
        <template v-for="(day, i) in weekdays" :key="day">
          <span>{{ t('history.' + day) }}</span>
          <button v-for="cell in matrix[i]" :key="cell.hour" type="button" :disabled="!cell.n"
            :aria-label="cell.title" :title="cell.title" :style="{ '--share': cell.intensity }"
            @focus="hint = cell.title" @pointerenter="hint = cell.title" @click="hint = cell.title">{{ cell.n || '·' }}</button>
        </template>
      </div>
      <p class="note">{{ hint || t('history.hours-note') }}</p>
    </div>

    <template v-else-if="id === 'stability'">
      <section v-for="item in items" :key="item.activity">
        <header><strong>{{ activityLabel(item.activity) }}</strong><span>n = {{ item.n }}</span></header>
        <div class="boxplot">
          <span class="whiskers" :style="interval(item, item.low, item.high)"></span>
          <span class="box" :style="interval(item, item.q1, item.q3)"></span>
          <span class="median" :style="interval(item, item.median, item.median)"></span>
        </div>
        <header><small v-for="key in ['low','q1','median','q3','high']" :key="key">{{ score(item[key], item.activity) }}</small></header>
      </section>
      <p class="note">{{ t('history.box-note') }}</p>
    </template>

    <template v-else-if="id === 'speed'">
      <div class="plot">
        <span>100%</span><span class="zero">0%</span>
        <button v-for="row in rows" :key="row.kind" type="button" :aria-label="scatterHint(row)"
          :title="scatterHint(row)" :style="{ left: row.value / maximum * 100 + '%', bottom: row.timedCorrect / row.timed * 100 + '%' }"
          @click="hint = scatterHint(row)" @focus="hint = scatterHint(row)" @pointerenter="hint = scatterHint(row)"></button>
      </div>
      <header><small>0 s</small><small>{{ maximum.toFixed(1) }} s</small></header>
      <p class="note">{{ hint || t('history.speed-note') }}</p>
    </template>

    <template v-else-if="id === 'passages'">
      <div class="passages">
        <div v-for="row in passages" :key="row.kind">
          <strong>{{ row.n ? pct(row.correct, row.n) : '—' }}</strong>
          <div class="column"><i :style="{ height: row.n ? pct(row.correct, row.n) : 0 }"></i></div>
          <strong>{{ row.kind }}</strong><small>{{ row.n ? row.correct + ' / ' + row.n : '—' }}</small>
        </div>
      </div>
      <div v-if="passageMatrix.length" class="passages-matrix">
        <table class="passages-table">
          <thead>
            <tr>
              <th scope="col">{{ t('history.question-type') }}</th>
              <th scope="col">P1</th>
              <th scope="col">P2</th>
              <th scope="col">P3</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="row in passageMatrix" :key="row.kind">
              <th scope="row">{{ row.label }}</th>
              <td v-for="part in ['P1', 'P2', 'P3']" :key="part">
                <template v-if="row.byPassage[part]">
                  <strong>{{ pct(row.byPassage[part].correct, row.byPassage[part].n) }}</strong>
                  <small>{{ row.byPassage[part].correct }}/{{ row.byPassage[part].n }}</small>
                </template>
                <span v-else class="passages-dash">—</span>
              </td>
            </tr>
          </tbody>
        </table>
      </div>
      <p v-else class="note passages-empty-types">{{ t('history.passage-types-empty') }}</p>
    </template>

    <div v-else-if="id === 'hesitation'" class="heat">
      <div v-for="row in rows" :key="row.kind" :style="{ '--intensity': pct(row.slow, row.count) }">
        <strong>{{ row.label }}</strong>
        <b>{{ pct(row.slow, row.count) }}</b>
        <small>{{ row.slow }} / {{ row.count }}</small>
      </div>
    </div>

    <template v-else-if="isRevision && id !== 'edit-time'">
      <div class="key"><small v-for="key in outcomeKeys" :key="key" :class="key">{{ t('history.' + key) }}</small></div>
      <section v-for="row in rows" :key="row.kind">
        <header><strong>{{ row.label }}</strong><span>n = {{ row.count }}</span></header>
        <div class="bar" :class="{ diverging: widget.slow }">
          <i v-for="key in outcomeKeys" :key="key" :class="key" :style="{ width: pct(row[key], row.count * (widget.slow ? 2 : 1)) }"></i>
        </div>
        <div class="key"><small v-for="key in outcomeKeys" :key="key">{{ t('history.' + key) }} {{ row[key] }} · {{ pct(row[key], row.count) }}</small></div>
      </section>
    </template>
    <template v-else>
      <section v-for="row in rows" :key="row.kind">
        <header><strong>{{ row.label }}</strong><small>n = {{ row.count }}</small>
          <b>{{ percent ? Math.round(row.value) + '%' : row.value.toFixed(1) + ' s' }}</b></header>
        <div class="bar"><i :style="{ width: pct(row.value, maximum) }"></i></div>
      </section>
    </template>
  </div>
</template>

<script setup>
import { computed, ref, watch } from 'vue'
import { t } from '@/i18n/index.js'
import { activityLabel } from '../records.js'
import { questionGroups } from '../widgetData.js'
const props = defineProps({ items: Array, widget: Object })
defineEmits(['update'])
const id = computed(() => props.widget.id)
const hint = ref('')
watch(() => [props.items, props.widget.kind], () => { hint.value = '' })
const byKind = computed(() => !['passages', 'hours', 'stability'].includes(id.value))
const isRevision = computed(() => ['revisions', 'slow-revisions', 'edit-time'].includes(id.value))
const percent = computed(() => ['accuracy','hesitation'].includes(id.value))
const outcomeKeys = computed(() => props.widget.slow ? ['lost','gained'] : ['gained','lost','stillWrong','stillRight'])
const kind = computed(() => props.items.some(row => row.kind === props.widget.kind) ? props.widget.kind : '')
const pct = (n, d) => (100 * n / d).toFixed(1).replace(/\.0$/, '') + '%'
const score = (value, activity) => activity === 'writing' ? value.toFixed(1) : pct(value, 1)
const passages = computed(() => ['P1','P2','P3'].map(kind => props.items.find(row => row.kind === kind) || { kind }))
const passageMatrix = computed(() => {
  if (id.value !== 'passages') return []
  const byType = new Map()
  for (const passage of passages.value) {
    for (const item of questionGroups(passage.types || [], 'reading')) {
      if (!item.n) continue
      const row = byType.get(item.kind) || { kind: item.kind, label: item.label, total: 0, byPassage: {} }
      row.total += item.n
      row.byPassage[passage.kind] = { correct: item.correct, n: item.n }
      byType.set(item.kind, row)
    }
  }
  return [...byType.values()].sort((a, b) => b.total - a.total || a.label.localeCompare(b.label))
})
const rows = computed(() => props.items.filter(row => !kind.value || row.kind === kind.value).map(row => {
  const total = row.correct + row.wrong
  switch (id.value) {
    case 'accuracy': return { ...row, count: total, value: 100 * row.correct / total }
    case 'hesitation': return { ...row, count: row.timed, value: 100 * row.slow / row.timed }
    case 'edit-time': return { ...row, count: row.edited, value: row.editMs / row.edited / 1000 }
    case 'slow-revisions': return { ...row, count: row.slowChanged, gained: row.slowGained, lost: row.slowLost, value: row.slowChanged }
    case 'revisions': return { ...row, count: row.changed, stillRight: row.changed - row.gained - row.lost - row.stillWrong, value: row.changed }
    default: return { ...row, count: row.timed, value: row.elapsed / row.timed / 1000 }
  }
}).filter(row => row.count > 0).sort((a,b) => b.value - a.value))
const maximum = computed(() => percent.value ? 100 : Math.max(.1, ...rows.value.map(row => row.value)))
function interval(item, a, b) {
  const scale = item.activity === 'writing' ? 9 : 1
  return { left: pct(a, scale), width: pct(b-a, scale) }
}
function scatterHint(row) {
  return [row.label, row.value.toFixed(1) + ' s', pct(row.timedCorrect, row.timed), 'n = ' + row.timed].join(' · ')
}
const weekdays = ['mon','tue','wed','thu','fri','sat','sun']
const matrix = computed(() => weekdays.map((day,i) => Array.from({ length: 6 }, (_,hour) => {
  const item = props.items.find(row => Number(row.day) === (i + 1) % 7 && row.hour === hour)
  if (!item) return { hour }
  const activity = props.widget.activity
  return { ...item, intensity: pct(item.value, activity === 'writing' ? 9 : 1),
    title: t('history.' + day) + ' ' + hour*4 + '–' + (hour+1)*4 + 'h · ' + score(item.value, activity) + ' · n = ' + item.n }
})))
</script>

<style scoped>
.insights { display: grid; gap: 12px; align-content: start; min-height: 0; padding: 2px 4px 6px; }
.insights--passages { height: 100%; grid-template-rows: auto minmax(0, 1fr); align-content: stretch; gap: 10px; overflow: hidden; }
.select { max-width: 100%; width: fit-content; }
header, .key { display: flex; align-items: baseline; flex-wrap: wrap; gap: 6px 12px; justify-content: space-between; }
header strong { font-size: 14px; margin-right: auto; }
small, .note, .empty { font-size: 13px; color: var(--anth-ink-muted); margin: 0; }
.empty { display: grid; min-height: 10rem; place-items: center; }
.bar, .column { display: flex; background: var(--anth-surface-sunken); border-radius: 8px; overflow: hidden; }
.bar { margin: 6px 0; height: 12px; position: relative; }
i, .key small::before { background: var(--tone, var(--accent-cobalt)); }
.gained { --tone: var(--anth-success); }
.lost { --tone: var(--anth-danger); }
.stillWrong { --tone: var(--anth-warning); }
.stillRight { --tone: var(--accent-cobalt); }
.key small[class]::before { content: ''; display: inline-block; width: 9px; height: 9px; border-radius: 50%; margin-right: 4px; }
.diverging i { position: absolute; height: 100%; }
.diverging .lost { right: 50%; }
.diverging .gained { left: 50%; }
.diverging::after { content: ''; margin: auto; border-left: 1px solid var(--anth-ink); height: 100%; }
.passages { display: flex; justify-content: space-evenly; padding-block: 4px 2px; }
.passages > div { display: grid; justify-items: center; gap: 4px; }
.column { width: 32px; height: 64px; align-items: end; }
.column i { width: 100%; border-radius: 8px; }
.passages > div:nth-child(2) { --tone: var(--anth-accent); }
.passages > div:nth-child(3) { --tone: var(--anth-success); }
.passages-matrix {
  min-height: 0;
  overflow-y: auto;
  overscroll-behavior: contain;
  border-top: 1px solid var(--anth-rule);
  scrollbar-width: thin;
  scrollbar-color: var(--anth-scrollbar-thumb) transparent;
}
.passages-matrix::-webkit-scrollbar { display: block; width: 5px; }
.passages-matrix::-webkit-scrollbar-thumb { background: var(--anth-scrollbar-thumb); border-radius: 999px; }
.passages-table { width: 100%; border-collapse: separate; border-spacing: 0; table-layout: fixed; font-size: 12.5px; }
.passages-table th,
.passages-table td { width: 25%; padding: 6px 6px; border-bottom: 1px solid var(--anth-border-subtle); text-align: center; vertical-align: middle; }
.passages-table th:first-child { width: 25%; padding-left: 10px; text-align: left; font-weight: 600; color: var(--anth-ink); overflow-wrap: anywhere; }
.passages-table thead th {
  position: sticky;
  top: 0;
  z-index: 2;
  background: var(--anth-surface);
  color: var(--anth-ink-muted);
  font-size: 11.5px;
  font-weight: 700;
  border-bottom: 1px solid var(--anth-rule);
}
.passages-table td strong { display: block; font-size: 12.5px; font-variant-numeric: tabular-nums; color: var(--anth-ink); }
.passages-table td small { display: block; font-size: 11px; line-height: 1.2; font-variant-numeric: tabular-nums; color: var(--anth-ink-muted); }
.passages-dash { color: var(--anth-ink-faint); }
.passages-empty-types { text-align: center; padding-block: 12px; }
.heat { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(125px, 100%), 1fr)); gap: 6px; }
.heat > div { display: grid; align-content: space-between; gap: 5px; border-radius: 10px; padding: 12px; background: color-mix(in srgb, var(--anth-accent) calc(var(--intensity) * .26), var(--anth-surface-sunken)); }
.heat strong { font-size: 13px; overflow-wrap: anywhere; }
.heat b { font-size: 22px; }
.heat small { color: var(--anth-ink-soft); }
.hours { display: grid; grid-template-columns: repeat(7, minmax(0, 1fr)); gap: 4px; text-align: center; align-items: center; font-size: 12px; margin-bottom: 10px; }
.hours button, .plot button { min-width: 0; min-height: 0; padding: 0; cursor: pointer; border: none; }
.hours button { height: 32px; border-radius: 6px; background: color-mix(in srgb, var(--anth-accent) calc(var(--share, 0%) * .42), var(--anth-surface)); color: var(--anth-ink); }
.hours button:disabled { background: var(--anth-surface-sunken); cursor: default; }
.boxplot { position: relative; height: 26px; margin: 8px 2px; }
.boxplot span { position: absolute; min-width: 2px; }
.whiskers { top: 12px; height: 2px; background: var(--anth-ink-muted); }
.box { height: 100%; background: var(--anth-info-soft); border: 1px solid var(--accent-cobalt); border-radius: 5px; }
.median { height: 100%; background: var(--anth-accent); }
.plot { margin: 18px 16px 4px 42px; position: relative; height: 200px; border: solid var(--anth-rule-strong); border-width: 0 0 1px 1px; background: repeating-linear-gradient(var(--anth-rule) 0 1px, transparent 1px 25%); }
.plot span { position: absolute; right: 102%; font-size: 12px; }
.zero { bottom: 0; }
.plot button { position: absolute; transform: translate(-50%,50%); width: 24px; height: 24px; background: radial-gradient(circle, var(--anth-accent) 0 32%, transparent 35%); }
</style>
