<template>
  <div
    v-if="open"
    id="suite-mode-selector-modal"
    class="theme-modal suite-mode-selector-modal show"
    @click.self="$emit('close')"
    @keydown.esc.stop="$emit('close')"
  >
    <div ref="dialog" class="dialog dialog-lg theme-modal-content suite-mode-selector-content"
      role="dialog" aria-modal="true" aria-labelledby="suite-mode-selector-title" :aria-busy="busy"
      tabindex="-1" @keydown.tab="trapTab">
      <div class="dialog-header theme-modal-header">
        <div>
          <h3 id="suite-mode-selector-title">{{ title }}</h3>
          <p v-if="subtitle" class="suite-mode-selector-subtitle">{{ subtitle }}</p>
        </div>
        <button class="btn btn-icon theme-modal-close" type="button" data-suite-flow-cancel="1"
          :aria-label="t('reading.close-set-builder')" :disabled="busy" @click="$emit('close')">×</button>
      </div>
      <div class="dialog-body theme-modal-body suite-mode-selector-body">
        <div class="segmented suite-methods" role="group" :aria-label="t('reading.suite-method')">
          <button v-for="option in METHODS" :key="option" type="button" class="segmented-item"
            :class="{ active: method === option }" :aria-pressed="method === option" :disabled="busy"
            :data-suite-method="option" @click="$emit('update:method', option)">
            {{ t(option === 'custom' ? 'reading.suite-custom' : 'reading.suite-random') }}
          </button>
        </div>
        <template v-if="method === 'random'">
          <label v-if="scopes.length" class="suite-frequency-selector" for="suite-frequency-scope">
            <span>{{ t('reading.passage-selection-scope') }}</span>
            <select id="suite-frequency-scope" class="select" :value="scope" :disabled="busy"
              @change="$emit('update:scope', $event.target.value)">
              <option v-for="option in scopes" :key="option.value" :value="option.value">{{ option.label }}</option>
            </select>
          </label>
          <label v-if="sources.length" class="suite-frequency-selector" for="suite-source-scope">
            <span>{{ t('providers.jiufen.source') }}</span>
            <select id="suite-source-scope" class="select" :value="source" :disabled="busy"
              @change="$emit('update:source', $event.target.value)">
              <option v-for="option in sources" :key="option.value" :value="option.value">{{ option.label }}</option>
            </select>
          </label>
        </template>
        <div v-if="modes.length" class="suite-flow-options" role="group" :aria-label="t('reading.set-practice-mode')">
          <button v-for="option in modes" :key="option.value" class="suite-flow-option"
            :class="{ active: mode === option.value }" type="button" :disabled="busy"
            :data-suite-flow-mode="option.value" :aria-pressed="mode === option.value"
            @click="$emit('update:mode', option.value)">
            <span>{{ option.label }}</span>
            <small>{{ option.description }}</small>
          </button>
        </div>
        <p v-if="note" class="suite-mode-selector-subtitle">{{ note }}</p>
        <p v-if="busy" class="section-meta" role="status">{{ t('reading.building-the-set') }}</p>
        <p v-if="blocker" class="inline-message inline-message-warning" role="status" data-suite-blocker>{{ blocker }}</p>
        <p v-if="error" class="inline-message inline-message-error" role="alert">{{ error }}</p>
        <div class="suite-mode-selector-actions">
          <div class="suite-mode-selector-extra"><slot name="footer" /></div>
          <button class="btn btn-secondary" type="button" data-suite-flow-cancel="1" :disabled="busy" @click="$emit('close')">{{ t('reading.cancel') }}</button>
          <button class="btn btn-primary" type="button" data-suite-confirm :disabled="busy || Boolean(blocker)" @click="$emit('confirm')">
            {{ t(method === 'custom' ? 'reading.suite-pick-cards' : 'reading.suite-start') }}
          </button>
        </div>
      </div>
    </div>
  </div>
</template>

<script setup>
import { nextTick, ref, watch } from 'vue'
import { t } from '@/i18n/index.js'

const METHODS = ['random', 'custom']

const props = defineProps({
  open: Boolean,
  title: { type: String, required: true },
  subtitle: { type: String, default: '' },
  note: { type: String, default: '' },
  method: { type: String, required: true },
  scopes: { type: Array, default: () => [] },
  scope: { type: String, default: 'all' },
  // Empty for a subject without a choice of local libraries.
  sources: { type: Array, default: () => [] },
  source: { type: String, default: '' },
  modes: { type: Array, default: () => [] },
  mode: { type: String, default: '' },
  blocker: { type: String, default: '' },
  busy: Boolean,
  error: { type: String, default: '' }
})

defineEmits(['close', 'confirm', 'update:method', 'update:scope', 'update:source', 'update:mode'])

const dialog = ref(null)
let opener
watch(() => props.open, async (open) => {
  if (open) {
    opener = document.activeElement
    await nextTick()
    dialog.value?.focus()
  } else {
    opener?.focus()
  }
})

function trapTab(event) {
  const controls = [...dialog.value.querySelectorAll('button:not(:disabled), select:not(:disabled), a[href]')]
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
.suite-methods { align-self: flex-start; }
.suite-flow-options { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 0 var(--anth-space-4); margin-top: var(--anth-space-4); border-bottom: 1px solid var(--anth-rule); }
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
.suite-mode-selector-actions { display: flex; flex-wrap: wrap; align-items: center; justify-content: flex-end; gap: var(--anth-space-2); margin: var(--anth-space-4) 0 var(--anth-space-5); }
.suite-mode-selector-extra { margin-inline-end: auto; }

@media (max-width: 900px) {
  .suite-flow-options { grid-template-columns: minmax(0, 1fr); }
}
</style>
