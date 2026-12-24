<template>
  <section
    id="custom-suite-selection-bar"
    class="card custom-suite-selection-bar"
    :class="{ 'is-collapsed': collapsed }"
    :aria-label="title"
    data-custom-suite-selection
  >
    <div class="custom-suite-selection-main">
      <strong>{{ title }} {{ Object.keys(picks).length }}/{{ parts.length }}</strong>
      <button type="button" class="btn-text" :aria-expanded="!collapsed" aria-controls="custom-suite-slots" @click="collapsed = !collapsed">
        {{ collapsed ? t('reading.expand-selected-passages') : t('reading.collapse') }}
      </button>
    </div>
    <div v-show="!collapsed" id="custom-suite-slots" class="custom-suite-picked-list" :aria-label="t('reading.selected-passages')">
      <span>{{ hint }}</span>
      <div
        v-for="part in parts"
        :key="part"
        class="custom-suite-picked-chip"
        :class="{ filled: Boolean(picks[part]) }"
        :data-custom-suite-category="part"
      >
        <button type="button" class="btn-text" @click="$emit('focus-part', part)">
          {{ part }} · {{ picks[part]?.title || t('reading.no-selection') }}
        </button>
        <button v-if="picks[part]" :disabled="busy" type="button" class="btn-text"
          :aria-label="t('reading.remove-selected-passage-for', { p0: part })" @click="$emit('remove', part)">{{ t('reading.delete') }}</button>
      </div>
    </div>
    <p v-if="error" class="inline-message inline-message-error" role="alert">{{ error }}</p>
    <div class="custom-suite-selection-actions">
      <button class="btn btn-primary btn-lg" type="button" data-custom-suite-confirm
        :disabled="!ready || busy" @click="$emit('confirm')">
        {{ busy ? t('reading.building-the-set') : t('reading.suite-start') }}
      </button>
      <button class="btn btn-secondary btn-lg" type="button" data-custom-suite-cancel
        :disabled="busy" @click="$emit('cancel')">{{ t('reading.cancel-selection') }}</button>
    </div>
  </section>
</template>

<script setup>
import { ref } from 'vue'
import { t } from '@/i18n/index.js'

defineProps({
  parts: { type: Array, required: true },
  picks: { type: Object, required: true },
  title: { type: String, required: true },
  hint: { type: String, required: true },
  ready: Boolean,
  busy: Boolean,
  error: { type: String, default: '' }
})
defineEmits(['confirm', 'cancel', 'remove', 'focus-part'])
const collapsed = ref(false)
</script>

<style scoped>
#custom-suite-selection-bar {
  position: fixed;
  right: min(24px, 5vw);
  bottom: 24px;
  width: min(390px, calc(100vw - 32px));
  max-height: 50dvh;
  overflow: auto;
  z-index: var(--anth-z-overlay);
  display: grid;
  gap: var(--anth-space-3);
  padding: 18px;
  background: var(--anth-surface-raised);
  border: 1px solid var(--anth-card-border);
  box-shadow: var(--anth-shadow-2);
}
.custom-suite-picked-list { display: grid; min-width: 0; gap: 12px; }
.custom-suite-selection-main,
.custom-suite-picked-chip { display: flex; justify-content: space-between; align-items: center; gap: 12px; min-width: 0; }
.custom-suite-picked-chip { width: 100%; padding: 8px 0; color: var(--anth-ink-muted); font-size: var(--anth-text-small-size); }
.custom-suite-picked-chip.filled { color: var(--anth-ink); }
.btn-text { text-align: left; overflow-wrap: anywhere; white-space: normal; height: auto; min-height: 0; padding-block: 0; }
.custom-suite-picked-chip > button:first-child { min-width: 0; flex: 1; }
.custom-suite-picked-chip > button + button { flex: none; }
.custom-suite-selection-actions { display: flex; flex-wrap: wrap; gap: var(--anth-space-2); }
@media (max-width: 640px) {
  #custom-suite-selection-bar { right: 8px; bottom: 8px; width: calc(100vw - 16px); gap: var(--anth-space-2); padding: 10px 12px; }
  .custom-suite-picked-list { display: flex; overflow-x: auto; }
  .custom-suite-picked-list > span { display: none; }
  .custom-suite-picked-chip { flex: 0 0 auto; width: auto; max-width: 75%; padding: 0; }
  .custom-suite-picked-chip > button:first-child { display: block; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .custom-suite-selection-actions { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); }
  .custom-suite-selection-actions .btn { min-width: 0; height: auto; white-space: normal; }
}
</style>
