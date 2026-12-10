<template>
  <!-- Full-screen Options overlay: mirrors the rendered #settings-panel of the
       unified page (sticky 78px header, centered 760px column). The default
       slot carries host-only sections (coach, suite flow) in the same markup. -->
  <div
    id="settings-panel"
    class="is-open"
    role="dialog"
    aria-modal="true"
    aria-labelledby="options-title"
    tabindex="-1"
    @keydown="handleKeydown"
  >
    <header class="options-header">
      <h2 id="options-title" tabindex="-1">Options</h2>
      <button
        id="options-close-btn"
        class="options-close-button"
        type="button"
        aria-label="Close options"
        @click="$emit('close')"
      >
        <svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/></svg>
      </button>
    </header>
    <main class="options-content">
      <div v-if="readingControls" class="settings-section">
        <h3 class="settings-title">{{ t('reading.text-size-2') }}</h3>
        <div class="settings-options">
          <button
            v-for="size in fontSizes"
            :key="size.value"
            type="button"
            class="settings-option"
            :class="{ active: fontSize === size.value }"
            :data-size="size.value"
            @click="$emit('select-font', size.value)"
          >{{ size.label }}</button>
        </div>
      </div>
      <div v-if="readingControls" class="settings-section">
        <h3 class="settings-title">{{ t('reading.background-colour') }}</h3>
        <div class="settings-options">
          <button type="button" class="settings-option" :class="{ active: !darkMode }" data-mode="light" @click="$emit('set-dark', false)">{{ t('reading.light') }}</button>
          <button type="button" class="settings-option" :class="{ active: darkMode }" data-mode="dark" @click="$emit('set-dark', true)">{{ t('reading.dark') }}</button>
        </div>
      </div>
      <div v-if="readingControls" class="settings-section">
        <h3 class="settings-title">{{ t('reading.notes-and-highlights') }}</h3>
        <p class="settings-hint">{{ t('reading.a-answer-evidence-n-notes-h') }}</p>
        <div id="options-tools">
          <div id="reading-display-toggle-group" class="reading-display-toggle-group" :aria-label="t('reading.reading-display-controls')">
            <button
              v-for="toggle in annotationToggles"
              :key="toggle.key"
              type="button"
              class="reading-display-toggle"
              :class="{ 'is-on': annotations[toggle.key] }"
              :data-highlight-toggle="toggle.key"
              :title="toggle.title"
              :aria-pressed="annotations[toggle.key] ? 'true' : 'false'"
              @click="$emit('toggle-annotation', toggle.key)"
            >{{ toggle.label }}</button>
            <button
              id="reading-question-nav-toggle"
              type="button"
              class="reading-display-toggle"
              :class="{ 'is-on': !questionNavCollapsed }"
              data-question-nav-toggle
              :title="questionNavCollapsed ? t('reading.show-questions') : t('reading.hide-questions')"
              :aria-pressed="(!questionNavCollapsed).toString()"
              @click="$emit('toggle-question-nav')"
            >Q</button>
          </div>
        </div>
      </div>
      <slot />
      <div id="options-clear-answers-section" class="settings-section">
        <h3 class="settings-title">Actions</h3>
        <div class="settings-options">
          <button
            v-if="readingControls"
            id="options-clear-answers"
            class="settings-option"
            type="button"
            :disabled="clearDisabled"
            @click="$emit('clear-answers')"
          >{{ clearLabel }}</button>
          <slot name="actions" />
        </div>
      </div>
    </main>
  </div>
</template>

<script setup>
import { t } from '../../../i18n/index.js'
import { onMounted } from 'vue'

defineProps({
  readingControls: { type: Boolean, default: true },
  fontSize: { type: String, default: 'normal' },
  darkMode: { type: Boolean, default: false },
  annotations: { type: Object, default: () => ({}) },
  questionNavCollapsed: { type: Boolean, default: false },
  clearDisabled: { type: Boolean, default: false },
  clearLabel: { type: String, default: 'Clear answers' }
})

const emit = defineEmits([
  'close',
  'select-font',
  'set-dark',
  'toggle-annotation',
  'toggle-question-nav',
  'clear-answers'
])

const fontSizes = [
  { value: 'small', label: t('reading.small') },
  { value: 'normal', label: t('reading.medium') },
  { value: 'large', label: t('reading.large') }
]
const annotationToggles = [
  { key: 'locators', label: 'A', title: t('reading.show-or-hide-answer-evidence') },
  { key: 'notes', label: 'N', title: t('reading.show-or-hide-note-highlights') },
  { key: 'highlights', label: 'H', title: t('reading.show-or-hide-highlights') }
]

function handleKeydown(event) {
  if (event.key === 'Escape') {
    event.preventDefault()
    emit('close')
    return
  }
  // Focus circle: keep Tab cycling inside the full-screen overlay like the
  // original panel does. offsetParent is null inside a fixed container, so
  // visibility is probed via getClientRects instead.
  if (event.key !== 'Tab') return
  const panel = document.getElementById('settings-panel')
  if (!panel) return
  const focusable = Array.from(
    panel.querySelectorAll('button, [href], input, select, textarea, [tabindex]:not([tabindex="-1"])')
  ).filter((node) => !node.disabled && (node.getClientRects().length > 0 || node === document.activeElement))
  if (!focusable.length) return
  const first = focusable[0]
  const last = focusable[focusable.length - 1]
  const active = document.activeElement
  if (event.shiftKey && (active === first || !panel.contains(active))) {
    event.preventDefault()
    last.focus()
  } else if (!event.shiftKey && (active === last || !panel.contains(active))) {
    event.preventDefault()
    first.focus()
  }
}

onMounted(() => {
  document.getElementById('options-title')?.focus()
})
</script>
