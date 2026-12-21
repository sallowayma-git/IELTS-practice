<template>
  <section class="co-welcome">
    <div class="co-welcome__badge">
      <NinaSeal :name="name" :size="64" />
      <span class="co-welcome__mascot" aria-hidden="true" inert><MoodMascot mood="joyful" :size="44" /></span>
    </div>
    <h2 class="co-welcome__title">{{ t('companion.welcome-title', { name }) }}</h2>
    <p class="co-welcome__greeting">{{ greeting }}</p>
    <p v-if="loadError" class="co-error" role="alert">
      {{ loadError }}
      <button class="btn btn-link btn-sm" type="button" @click="$emit('reload')">{{ t('companion.retry') }}</button>
    </p>
    <ul v-if="suggestions.length" class="co-suggest" :aria-label="t('companion.suggestions')">
      <li v-for="(text, index) in suggestions" :key="text">
        <button class="co-chip co-chip--suggest" :data-tone="tones[index % tones.length]" type="button" :disabled="disabled" @click="$emit('pick', text)">
          <span class="co-suggest__dot" aria-hidden="true"></span>
          <span>{{ text }}</span>
        </button>
      </li>
    </ul>
  </section>
</template>

<script setup>
import { computed } from 'vue'
import { t } from '@/i18n/index.js'
import MoodMascot from '@/components/mascot/MoodMascot.vue'
import NinaSeal from './NinaSeal.vue'
import { greetingText, suggestionText } from '../greeting.js'

const props = defineProps({
  profile: { type: Object, default: null },
  name: { type: String, default: '' },
  loadError: { type: String, default: '' },
  disabled: { type: Boolean, default: false }
})
defineEmits(['pick', 'reload'])

const tones = ['cobalt', 'vermilion', 'grass', 'mustard']
const greeting = computed(() =>
  greetingText(props.profile?.greeting, props.name) || t('companion.default-greeting', { name: props.name })
)
const suggestions = computed(() => (props.profile?.suggestions ?? []).map(suggestionText).filter(Boolean))
</script>
