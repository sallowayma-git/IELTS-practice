<template>
  <span
    class="accuracy-dot"
    role="img"
    :data-accuracy-band="band"
    :title="label"
    :aria-label="label"
  ></span>
</template>

<script setup>
import { computed } from 'vue'
import { t } from '@/i18n/index.js'
import { accuracyBand } from '@/modules/practice-library/accuracyBand.js'

// accuracy: learner average as a 0..1 fraction (or null); attempts: completed count.
const props = defineProps({
  accuracy: { type: Number, default: null },
  attempts: { type: Number, default: 0 }
})

const band = computed(() => accuracyBand(props.accuracy, props.attempts))
const label = computed(() => {
  if (band.value === 'none') return t('reading.library-not-practised')
  if (band.value === 'done') return t('reading.library-practised', { p0: props.attempts })
  const pct = `${Math.round(props.accuracy * 10000) / 100}%`
  return t('reading.library-accuracy-practised', { p0: pct, p1: props.attempts })
})
</script>

<style>
.accuracy-dot {
  --accuracy-band-1: #c85a4a;
  --accuracy-band-2: #d8843a;
  --accuracy-band-3: #d9b23c;
  --accuracy-band-4: #a3b04a;
  --accuracy-band-5: #5d9c5a;
  --accuracy-band-done: var(--anth-ink-muted, #8a8478);
  display: inline-block;
  flex: none;
  width: 10px;
  height: 10px;
  border-radius: 50%;
  box-sizing: border-box;
  background: var(--accuracy-dot-color, transparent);
  border: 1.5px solid var(--accuracy-dot-color, var(--anth-ink-muted, #8a8478));
}
.accuracy-dot[data-accuracy-band='none'] { opacity: 0.55; }
.accuracy-dot[data-accuracy-band='done'] { --accuracy-dot-color: var(--accuracy-band-done); }
.accuracy-dot[data-accuracy-band='1'] { --accuracy-dot-color: var(--accuracy-band-1); }
.accuracy-dot[data-accuracy-band='2'] { --accuracy-dot-color: var(--accuracy-band-2); }
.accuracy-dot[data-accuracy-band='3'] { --accuracy-dot-color: var(--accuracy-band-3); }
.accuracy-dot[data-accuracy-band='4'] { --accuracy-dot-color: var(--accuracy-band-4); }
.accuracy-dot[data-accuracy-band='5'] { --accuracy-dot-color: var(--accuracy-band-5); }
</style>
