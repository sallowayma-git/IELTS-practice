<template>
  <button
    type="button"
    class="accuracy-dot"
    :data-accuracy-band="band"
    :title="band === 'none' || band === 'manual' ? actionLabel : label"
    :aria-label="actionLabel"
    :aria-pressed="pressed"
    :disabled="disabled"
    @click="$emit('toggle')"
  ></button>
</template>

<script setup>
import { computed } from 'vue'
import { t } from '@/i18n/index.js'
import { accuracyBand } from '@/modules/practice-library/accuracyBand.js'

// accuracy: learner average as a 0..1 fraction (or null); attempts: completed count.
const props = defineProps({
  accuracy: { type: Number, default: null },
  attempts: { type: Number, default: 0 },
  pressed: { type: Boolean, default: false },
  disabled: { type: Boolean, default: false },
  itemTitle: { type: String, default: '' }
})
defineEmits(['toggle'])

const band = computed(() => props.pressed && !props.attempts
  ? 'manual'
  : accuracyBand(props.accuracy, props.attempts))
const actionLabel = computed(() =>
  `${t(props.pressed ? 'reading.remove-completion-mark' : 'reading.mark-as-completed')} ${props.itemTitle}`.trim())
const label = computed(() => {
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
  display: inline-grid;
  place-items: center;
  flex: none;
  width: 24px;
  height: 24px;
  min-height: 24px;
  border-radius: 50%;
  background: transparent;
  border: 0;
  padding: 0;
  cursor: pointer;
}
.accuracy-dot::before {
  content: '';
  width: 12px;
  height: 12px;
  border: 1.5px solid var(--border-ink, #1d1b18);
  border-radius: 50%;
  box-sizing: border-box;
  background: var(--accuracy-dot-color, transparent);
  transition: transform 120ms ease, background-color 120ms ease;
}
.accuracy-dot:hover:not(:disabled)::before { transform: scale(1.15); }
.accuracy-dot:focus-visible { outline: 2px solid currentColor; outline-offset: -2px; }
.accuracy-dot:disabled { cursor: default; }
.accuracy-dot[data-accuracy-band='none']::before {
  border-style: dashed;
  border-color: var(--anth-ink-muted, #8a8478);
  opacity: 0.7;
}
.accuracy-dot[data-accuracy-band='manual'] { --accuracy-dot-color: var(--accuracy-band-5); }
.accuracy-dot[data-accuracy-band='done'] { --accuracy-dot-color: var(--accuracy-band-done); }
.accuracy-dot[data-accuracy-band='1'] { --accuracy-dot-color: var(--accuracy-band-1); }
.accuracy-dot[data-accuracy-band='2'] { --accuracy-dot-color: var(--accuracy-band-2); }
.accuracy-dot[data-accuracy-band='3'] { --accuracy-dot-color: var(--accuracy-band-3); }
.accuracy-dot[data-accuracy-band='4'] { --accuracy-dot-color: var(--accuracy-band-4); }
.accuracy-dot[data-accuracy-band='5'] { --accuracy-dot-color: var(--accuracy-band-5); }
</style>
