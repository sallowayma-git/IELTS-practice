<template>
  <section class="daily-finding" :data-daily-finding="finding.activity">
    <h3 v-if="showSubject" class="daily-finding__subject">{{ dailySubject(finding) }}</h3>
    <p class="notebook-prose">{{ dailyFindingText(finding) }}</p>

    <figure v-if="chart" class="daily-chart" :class="`daily-chart--${chart.kind}`" :aria-label="chart.label">
      <ul>
        <li v-for="row in chart.rows" :key="row.label">
          <span class="daily-chart__label">{{ row.label }}<small v-if="row.title">{{ row.title }}</small></span>
          <span class="daily-chart__track" aria-hidden="true" :style="{ '--share': row.share }"><i /></span>
          <span class="daily-chart__value">{{ row.text }}</span>
        </li>
      </ul>
    </figure>

    <p v-if="nextStep" class="daily-finding__next">{{ nextStep }}</p>
    <RouterLink v-if="finding.review" class="daily-finding__review" :to="finding.review" @click="$emit('navigate')">
      {{ finding.activity === 'writing' ? t('notebook.view-essay') : t('notebook.review-this-practice') }}
    </RouterLink>
  </section>
</template>

<script setup>
import { t } from '../../../i18n/index.js'
import { computed } from 'vue'
import { dailyChart, dailyFindingText, dailyNextStep, dailySubject } from '../daily.js'

const props = defineProps({
  finding: { type: Object, required: true },
  showSubject: { type: Boolean, default: false }
})
defineEmits(['navigate'])

const chart = computed(() => dailyChart(props.finding))
const nextStep = computed(() => dailyNextStep(props.finding))
</script>

<style scoped>
.daily-finding { display: grid; gap: 12px; min-width: 0; }
.daily-finding__subject { margin: 0; font: inherit; font-weight: 650; }
.daily-finding__next { margin: 2px 0 0; color: var(--anth-ink-soft); line-height: 1.65; }
.daily-finding__review { justify-self: start; color: var(--anth-accent-strong); text-underline-offset: .2em; }
.daily-chart { max-width: 34rem; margin: 0; }
.daily-chart ul { display: grid; gap: 7px; padding: 0; margin: 0; list-style: none; }
.daily-chart li {
  display: grid;
  grid-template-columns: minmax(5rem, 1fr) minmax(3rem, 1.2fr) minmax(5rem, auto);
  align-items: center;
  column-gap: 10px;
  padding-block: 4px;
  border-bottom: 1px solid var(--anth-rule);
  font-size: var(--anth-text-sm);
}
.daily-chart__label { overflow-wrap: anywhere; }
.daily-chart__label small { display: block; color: var(--anth-ink-soft); }
.daily-chart__value { text-align: right; font-variant-numeric: tabular-nums; }
.daily-chart__track { display: block; position: relative; height: 6px; background: rgba(115, 79, 56, .14); }
.daily-chart__track i { display: block; width: calc(var(--share) * 100%); height: 100%; background: var(--anth-accent-strong); }
.daily-chart--band i { width: 9px; height: 9px; position: absolute; top: -2px; left: calc(var(--share) * 100%); transform: translateX(-50%); border-radius: 50%; }
.daily-chart--volume ul { grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 6px; }
.daily-chart--volume li {
  grid-template-columns: 1fr;
  justify-items: center;
  padding: 6px;
  position: relative;
  isolation: isolate;
}
.daily-chart--volume .daily-chart__track {
  position: absolute;
  inset: 0;
  z-index: -1;
  height: auto;
  background: var(--anth-accent-strong);
  opacity: calc(.05 + var(--share) * .19);
}
.daily-chart--volume i { display: none; }
@media (max-width: 420px) {
  .daily-chart li { column-gap: 7px; grid-template-columns: minmax(4rem, 1fr) minmax(2rem, .65fr) minmax(4rem, auto); }
  .daily-chart--volume li { grid-template-columns: 1fr; }
}
</style>
