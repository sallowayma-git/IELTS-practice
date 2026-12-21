<template>
  <div id="more-view" :class="['view', 'hero-section', { active: activeView === 'more' }]" data-reading-more>
    <p class="more-view-subtitle">{{ t('reading.find-additional-tools-for-practice') }}</p>
    <div class="more-tools-grid">
      <router-link v-if="!lanHides('expressions')" class="card is-interactive tool-card" to="/vocabulary?mode=paraphrase&from=more">
        <div class="list-row-main tool-card-content">
          <h2>{{ t('expressions.pairs') }}</h2>
          <p>{{ t('expressions.description') }}</p>
        </div>
        <span class="list-row-trail tool-card-arrow" aria-hidden="true"><DoodleIcon name="right" tone="olive" /></span>
      </router-link>
      <button class="card is-interactive tool-card" type="button" data-action="open-clock" @click="openFocusClock()">
        <div class="list-row-main tool-card-content">
          <h2>{{ t('reading.full-screen-clock') }}</h2>
          <p>{{ t('reading.a-full-screen-clock-that-displays') }}</p>
        </div>
        <span class="list-row-trail tool-card-arrow" aria-hidden="true"><DoodleIcon name="right" tone="sky" /></span>
      </button>
      <button class="card is-interactive tool-card" type="button" data-action="open-countdown" @click="openFocusClock({ mode: 'down' })">
        <div class="list-row-main tool-card-content">
          <h2>{{ t('focus.countdown') }}</h2>
          <p>{{ t('focus.countdown-help') }}</p>
        </div>
        <span class="list-row-trail tool-card-arrow" aria-hidden="true"><DoodleIcon name="right" tone="olive" /></span>
      </button>
      <router-link class="card is-interactive tool-card" data-action="open-reading-memorize" :to="{ name: 'ReadingRecall' }">
        <div class="list-row-main tool-card-content">
          <h2>{{ t('reading.reading-memorisation') }}</h2>
          <p>{{ t('reading.view-answers-explanations-and-evidence-highlights') }}</p>
        </div>
        <span class="list-row-trail tool-card-arrow" aria-hidden="true"><DoodleIcon name="right" /></span>
      </router-link>
      <router-link v-if="!lanHides('idictation')" class="card is-interactive tool-card" data-action="open-idictation-speaking" :to="{ name: 'IdictationSpeaking' }">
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
import { lanHides } from '@/utils/lan-mode.js'
import DoodleIcon from '@/components/DoodleIcon.vue'
import { openFocusClock } from '@/modules/focus-clock/focusClock.js'
defineProps({
  activeView: { type: String, required: true },
  icons: { type: Object, required: true }
})
</script>
