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
          <h3 id="suite-mode-selector-title">选择套题流程</h3>
          <p class="suite-mode-selector-subtitle">本次会话将锁定所选流程，答题中不再切换。</p>
        </div>
        <button
          class="btn btn-icon theme-modal-close"
          type="button"
          data-suite-flow-cancel="1"
          aria-label="关闭组卷"
          :disabled="busy"
          @click="$emit('close-suite-mode-selector')"
        >
          ×
        </button>
      </div>
      <div class="dialog-body theme-modal-body suite-mode-selector-body">
        <div class="suite-flow-options" aria-label="套题流程">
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
          <span>抽题范围</span>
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
        <label class="suite-frequency-selector" for="suite-source-scope">
          <span>题源</span>
          <select id="suite-source-scope" :value="sourceScope" :disabled="busy" @change="$emit('update:sourceScope', $event.target.value)">
            <option value="all">全部本地</option>
            <option value="builtin">内置题库</option>
            <option value="imported">已导入题库</option>
          </select>
        </label>
        <p v-if="busy" role="status">正在组卷…</p>
        <p v-if="error" class="inline-message-error" role="alert">{{ error }}</p>
        <div class="suite-mode-selector-actions">
          <button class="btn btn-secondary" type="button" data-suite-flow-cancel="1" :disabled="busy" @click="$emit('close-suite-mode-selector')">取消</button>
        </div>
      </div>
    </div>
  </div>
</template>

<script setup>
import { nextTick, ref, watch } from 'vue'

const props = defineProps({
  suiteModeSelectorOpen: { type: Boolean, default: false },
  suiteFlowOptions: { type: Array, required: true },
  selectedSuiteFlowMode: { type: String, required: true },
  suiteFrequencyOptions: { type: Array, required: true },
  selectedSuiteFrequencyScope: { type: String, required: true },
  sourceScope: { type: String, required: true },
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
