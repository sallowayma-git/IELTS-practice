<template>
  <div class="dictation-clue">
    <p v-if="showWord" class="dictation-clue__word" lang="en">{{ item.term }}</p>
    <p v-if="showPhonetic && item.phonetic" class="dictation-clue__phonetic" lang="en">{{ item.phonetic }}</p>
    <p v-if="meaning" class="dictation-clue__meaning">{{ meaning }}</p>
    <p v-if="segments.length" class="dictation-clue__example" lang="en">
      <template v-for="(part, index) in segments" :key="index">
        <mark v-if="part.hit" :class="{ 'dictation-clue__blank': !reveal }">{{ part.text }}</mark>
        <template v-else>{{ part.text }}</template>
      </template>
    </p>
  </div>
</template>

<script setup>
import { computed } from 'vue'
import { exampleSegments, maskMeaning } from './meaningMask.js'

const props = defineProps({
  item: { type: Object, required: true },
  showWord: { type: Boolean, default: false },
  showPhonetic: { type: Boolean, default: false },
  showMeaning: { type: Boolean, default: false },
  showExample: { type: Boolean, default: false },
  reveal: { type: Boolean, default: false }
})

const meaning = computed(() => (props.showMeaning && props.item.definition ? maskMeaning(props.item.definition) : ''))
const segments = computed(() => (props.showExample ? exampleSegments(props.item.example, props.item.term, props.reveal) : []))
</script>

<style scoped>
.dictation-clue { display: grid; gap: var(--anth-space-2); justify-items: center; text-align: center; }
.dictation-clue p { margin: 0; }
.dictation-clue__word { font-family: var(--anth-font-serif); font-size: var(--anth-text-xl); overflow-wrap: anywhere; }
.dictation-clue__phonetic { color: var(--anth-ink-muted); }
.dictation-clue__meaning { font-size: var(--anth-text-body-lg-size); }
.dictation-clue__example { color: var(--anth-ink-muted); max-width: 40rem; }
.dictation-clue mark { background: transparent; color: var(--anth-accent); font-weight: var(--anth-weight-semibold); }
.dictation-clue__blank { letter-spacing: 0.1em; }
</style>
