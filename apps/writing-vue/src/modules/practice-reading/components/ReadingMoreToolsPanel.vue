<template>
  <div id="more-view" :class="['view', 'hero-section', { active: activeView === 'more' }]" data-reading-more>
    <p class="more-view-subtitle">{{ t('reading.find-additional-tools-for-practice') }}</p>
    <div class="more-tools-grid">
      <button class="card is-interactive tool-card" type="button" data-action="open-clock" @click="$emit('open-clock-tool', $event)">
        <div class="list-row-main tool-card-content">
          <h2>{{ t('reading.full-screen-clock') }}</h2>
          <p>{{ t('reading.a-full-screen-clock-that-displays') }}</p>
        </div>
        <span class="list-row-trail tool-card-arrow" aria-hidden="true"><DoodleIcon name="right" tone="sky" /></span>
      </button>
      <button class="card is-interactive tool-card" type="button" data-action="open-reading-memorize" @click="$emit('open-reading-memorize', $event)">
        <div class="list-row-main tool-card-content">
          <h2>{{ t('reading.reading-memorisation') }}</h2>
          <p>{{ t('reading.view-answers-explanations-and-evidence-highlights') }}</p>
        </div>
        <span class="list-row-trail tool-card-arrow" aria-hidden="true"><DoodleIcon name="right" /></span>
      </button>
      <router-link class="card is-interactive tool-card" data-action="open-idictation-speaking" :to="{ name: 'IdictationSpeaking' }">
        <div class="list-row-main tool-card-content">
          <h2>{{ t('reading.idictation-speaking-library') }}</h2>
          <p>{{ t('reading.browse-part-1-3-questions-prompts') }}</p>
        </div>
        <span class="list-row-trail tool-card-arrow" aria-hidden="true"><DoodleIcon name="right" tone="pink" /></span>
      </router-link>
    </div>
  </div>
</template>

<script setup>
import { t } from '../../../i18n/index.js'
import DoodleIcon from '@/components/DoodleIcon.vue'
defineProps({
  activeView: { type: String, required: true },
  icons: { type: Object, required: true }
})

defineEmits([
  'open-clock-tool',
  'open-reading-memorize'
])
</script>
