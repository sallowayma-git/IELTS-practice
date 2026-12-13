<template>
  <svg class="doodle-icon" :class="`doodle-icon--${tone}`" viewBox="0 0 24 24"
    width="24" height="24" aria-hidden="true" focusable="false">
    <circle v-if="tone !== 'plain'" cx="12" cy="12" r="12" class="doodle-icon__disc" />
    <path :d="paths[name] || arrow" :transform="rotations[name]"
      fill="none" stroke="currentColor" stroke-width="2"
      stroke-linecap="round" stroke-linejoin="round" />
  </svg>
</template>

<script setup>
defineProps({
  name: { type: String, default: 'right' },
  tone: { type: String, default: 'mustard' }
})

const arrow = 'M5 12h14m0 0c-4 0-6-3-6-6m6 6c-4 0-6 3-6 6'
const rotations = {
  left: 'rotate(180 12 12)',
  up: 'rotate(-90 12 12)',
  down: 'rotate(90 12 12)'
}
const paths = {
  spark: 'M12 5v14M5 12h14M7 7l10 10M17 7 7 17',
  plus: 'M12 6v12M6 12h12',
  close: 'm7 7 10 10M17 7 7 17',
  overview: 'M6 6h4v4H6zm8 0h4v4h-4zm-8 8h4v4H6zm8 0h4v4h-4z',
  checklist: 'm5 7 1.500 1.500L9 6m-4 6.500L6.500 14 9 11.500M5 18h.1M12 7.500h7m-7 5.500h7m-7 5h7',
  browse: 'M5 7c3-1 5-1 7 1 2-2 4-2 7-1v10c-3-1-5-1-7 1-2-2-4-2-7-1Zm7 1v10',
  coach: 'M5 6h14v9H11l-4 3v-3H5zm4 4h6',
  learner: 'M6 17v-4m6 4V9m6 8V6',
  notebook: 'M7 5h11v14H7zm-2 4h4m-4 6h4m3-6h3m-3 6h3',
  vocabulary: 'm5 17 5-10 5 10m-8-3h6m5-4v7',
  history: 'M19 12a7 7 0 1 1-14 0 7 7 0 0 1 14 0Zm-7-4v4l3 2',
  more: 'M6 12h.1m5.9 0h.1m5.9 0h.1',
  settings: 'M6 7h12M6 12h12M6 17h12M9 5v4m6 1v4m-5 1v4'
}
</script>

<style scoped>
.doodle-icon {
  display: inline-block;
  flex: none;
  inline-size: var(--doodle-size, 1.25em);
  block-size: var(--doodle-size, 1.25em);
  vertical-align: middle;
  color: var(--ink-primary);
}

.doodle-icon__disc { fill: var(--accent-mustard); }
.doodle-icon--sky .doodle-icon__disc { fill: var(--accent-sky); }
.doodle-icon--pink .doodle-icon__disc { fill: var(--accent-pink); }
.doodle-icon--olive .doodle-icon__disc { fill: var(--accent-olive); }
.doodle-icon--vermilion .doodle-icon__disc { fill: var(--accent-vermilion); }
.doodle-icon--paper .doodle-icon__disc { fill: var(--bg-surface); }
.doodle-icon--plain { color: inherit; }
</style>
