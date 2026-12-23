<template>
  <div
    v-if="suiteModeSelectorOpen"
    id="suite-mode-selector-modal"
    class="theme-modal suite-mode-selector-modal show"
    @click.self="$emit('close-suite-mode-selector')"
    @keydown.esc.stop="$emit('close-suite-mode-selector')"
  >
    <div ref="dialog" class="dialog dialog-lg theme-modal-content suite-mode-selector-content"
      role="dialog" aria-modal="true" aria-labelledby="suite-mode-selector-title" :aria-busy="busy"
      tabindex="-1" @keydown.tab="trapTab">
      <div class="dialog-header theme-modal-header">
        <div>
          <h3 id="suite-mode-selector-title">{{ t('reading.choose-how-to-practise-this-set') }}</h3>
          <p class="suite-mode-selector-subtitle">{{ t('reading.the-selected-mode-stays-fixed-for') }}</p>
        </div>
        <button
          class="btn btn-icon theme-modal-close"
          type="button"
          data-suite-flow-cancel="1"
          :aria-label="t('reading.close-set-builder')"
          :disabled="busy"
          @click="$emit('close-suite-mode-selector')"
        >
          ×
        </button>
      </div>
      <div class="dialog-body theme-modal-body suite-mode-selector-body">
        <div class="suite-flow-options" :aria-label="t('reading.set-practice-mode')">
          <button
            v-for="option in suiteFlowOptions"
            :key="option.value"
            class="suite-flow-option"
            :class="{ active: selectedSuiteFlowMode === option.value }"
            type="button"
            :disabled="busy"
            :data-suite-flow-mode="option.value"
            :aria-pressed="selectedSuiteFlowMode === option.value ? 'true' : 'false'"
            @click="$emit('select-suite-flow-mode', option.value)"
          >
            <span>{{ option.label }}</span>
            <small>{{ option.description }}</small>
          </button>
        </div>
        <label class="suite-frequency-selector" for="suite-frequency-scope">
          <span>{{ t('reading.passage-selection-scope') }}</span>
          <select
            id="suite-frequency-scope"
            :disabled="busy"
            :value="selectedSuiteFrequencyScope"
            class="suite-frequency-select"
            @change="$emit('update:selectedSuiteFrequencyScope', $event.target.value)"
          >
            <option
              v-for="option in suiteFrequencyOptions"
              :key="option.value"
              :value="option.value"
            >
              {{ option.label }}
            </option>
          </select>
        </label>
        <label v-if="sourceScope" class="suite-frequency-selector" for="suite-source-scope">
          <span>{{ t('reading.source') }}</span>
          <select id="suite-source-scope" :value="sourceScope" :disabled="busy" @change="$emit('update:sourceScope', $event.target.value)">
            <option value="all">{{ t('reading.all-local') }}</option>
            <option value="builtin">{{ t('reading.built-in-library') }}</option>
            <option value="imported">{{ t('reading.imported-library') }}</option>
          </select>
        </label>
        <p v-if="busy" class="section-meta" role="status">{{ t('reading.building-the-set') }}</p>
        <p v-if="error" class="inline-message inline-message-error" role="alert">{{ error }}</p>
        <div class="suite-mode-selector-actions">
          <button class="btn btn-secondary" type="button" data-suite-flow-cancel="1" :disabled="busy" @click="$emit('close-suite-mode-selector')">{{ t('reading.cancel') }}</button>
        </div>
      </div>
    </div>
  </div>
</template>

<script setup>
import { t } from '../../../i18n/index.js'
import { nextTick, ref, watch } from 'vue'

const props = defineProps({
  suiteModeSelectorOpen: { type: Boolean, default: false },
  suiteFlowOptions: { type: Array, required: true },
  selectedSuiteFlowMode: { type: String, required: true },
  suiteFrequencyOptions: { type: Array, required: true },
  selectedSuiteFrequencyScope: { type: String, required: true },
  // '' for a subject without a choice of local libraries.
  sourceScope: { type: String, default: '' },
  busy: { type: Boolean, default: false },
  error: { type: String, default: '' }
})

defineEmits([
  'update:selectedSuiteFrequencyScope',
  'update:sourceScope',
  'close-suite-mode-selector',
  'select-suite-flow-mode'
])

const dialog = ref(null)
let opener
watch(() => props.suiteModeSelectorOpen, async (open) => {
  if (open) {
    opener = document.activeElement
    await nextTick()
    dialog.value?.focus()
  } else {
    opener?.focus()
  }
})

function trapTab(event) {
  const controls = [...dialog.value.querySelectorAll('button:not(:disabled), select:not(:disabled)')]
  const first = controls[0]
  const last = controls.at(-1)
  if (event.shiftKey && [first, dialog.value].includes(document.activeElement)) {
    event.preventDefault()
    last?.focus()
  } else if (!event.shiftKey && document.activeElement === last) {
    event.preventDefault()
    first?.focus()
  }
}
</script>

<style scoped>
.suite-mode-selector-modal {
  position: fixed;
  inset: 0;
  z-index: var(--anth-z-overlay);
  display: flex;
  align-items: center;
  justify-content: center;
  padding: var(--anth-space-5);
  background: var(--anth-scrim);
}

.suite-mode-selector-modal:not(.show) { display: none; }
.suite-mode-selector-content .dialog-header h3 {
  font-family: var(--anth-font-serif);
  font-size: var(--anth-text-h2-size);
  line-height: var(--anth-text-h2-line);
}
.suite-mode-selector-subtitle { margin: var(--anth-space-1) 0 0; color: var(--anth-ink-soft); font-size: var(--anth-text-small-size); }
.suite-flow-options { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 0 var(--anth-space-4); border-bottom: 1px solid var(--anth-rule); }
.suite-flow-option {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: var(--anth-space-1);
  min-height: 96px;
  padding: var(--anth-space-3) var(--anth-space-1) var(--anth-space-3) 0;
  border: 0;
  border-top: 2px solid var(--anth-rule);
  border-radius: 0;
  background: transparent;
  color: var(--anth-ink);
  font: inherit;
  text-align: left;
  white-space: normal;
  cursor: pointer;
}
.suite-flow-option span { font-weight: var(--anth-weight-medium); }
.suite-flow-option small { color: var(--anth-ink-muted); font-size: var(--anth-text-caption-size); line-height: var(--anth-text-small-line); }
.suite-flow-option:hover { border-top-color: var(--anth-ink-soft); }
.suite-flow-option.active { border-top-color: var(--anth-accent); }
.suite-frequency-selector { display: grid; gap: 6px; margin-top: var(--anth-space-4); color: var(--anth-ink-soft); font-size: var(--anth-text-small-size); }
.suite-mode-selector-actions { display: flex; justify-content: flex-end; gap: var(--anth-space-2); margin: var(--anth-space-4) 0 var(--anth-space-5); }

@media (max-width: 900px) {
  .suite-flow-options { grid-template-columns: minmax(0, 1fr); }
}
</style>
