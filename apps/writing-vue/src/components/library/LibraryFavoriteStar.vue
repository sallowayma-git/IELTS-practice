<template>
  <button
    type="button"
    class="favorite-star"
    :aria-pressed="pressed ? 'true' : 'false'"
    :aria-label="`${pressed ? t('reading.remove-from-favourites') : t('reading.add-to-favourites')} ${label}`"
    :title="pressed ? t('reading.remove-from-favourites') : t('reading.add-to-favourites')"
    :disabled="disabled"
    @click.stop="$emit('toggle')"
  >
    <svg viewBox="0 0 24 24" width="18" height="18" stroke-width="1.6" stroke-linejoin="round" aria-hidden="true">
      <path d="M12 3.2l2.7 5.6 6.1.8-4.5 4.2 1.1 6.1L12 17l-5.4 2.9 1.1-6.1L3.2 9.6l6.1-.8z" />
    </svg>
  </button>
</template>

<script setup>
import { t } from '@/i18n/index.js'

defineProps({
  pressed: { type: Boolean, default: false },
  disabled: { type: Boolean, default: false },
  label: { type: String, default: '' }
})
defineEmits(['toggle'])
</script>

<style>
.favorite-star {
  --favorite-star-fill: var(--accent-mustard, #f3b733);
  --favorite-star-stroke: var(--border-ink, #1d1b18);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 30px;
  height: 30px;
  min-width: 30px;
  min-height: 30px;
  flex: none;
  padding: 0;
  border: 1.5px solid transparent;
  border-radius: 50%;
  background: transparent;
  color: var(--anth-ink-muted, #8a8478);
  cursor: pointer;
  transition: transform 120ms ease, background-color 120ms ease, border-color 120ms ease, color 120ms ease;
}
.favorite-star svg { fill: none; stroke: currentColor; stroke-width: 1.9; }
.favorite-star:hover:not(:disabled) {
  color: var(--favorite-star-stroke);
  border-color: var(--favorite-star-stroke);
  background: var(--wash-mustard, color-mix(in srgb, var(--favorite-star-fill) 24%, transparent));
  transform: scale(1.06);
}
.favorite-star:focus-visible { outline: 2px solid var(--favorite-star-stroke); outline-offset: 1px; }
.favorite-star:disabled { opacity: 0.5; cursor: default; }
.favorite-star[aria-pressed='true'] {
  color: var(--favorite-star-stroke);
  background: var(--wash-mustard, color-mix(in srgb, var(--favorite-star-fill) 24%, transparent));
}
.favorite-star[aria-pressed='true'] svg { fill: var(--favorite-star-fill); stroke: var(--favorite-star-stroke); }
</style>
