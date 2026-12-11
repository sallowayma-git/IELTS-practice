<template>
  <span class="letter-diff" lang="en">
    <span v-for="(part, index) in diff" :key="index" :class="`letter-diff__${part.kind}`">{{ part.char }}</span>
  </span>
</template>

<script setup>
defineProps({ diff: { type: Array, required: true } })
</script>

<style scoped>
.letter-diff { font-family: var(--anth-font-serif); white-space: pre-wrap; overflow-wrap: anywhere; }
.letter-diff__wrong { color: var(--anth-danger); font-weight: var(--anth-weight-semibold); }
.letter-diff__extra { color: var(--anth-danger); text-decoration: line-through; }
.letter-diff__missing { color: var(--anth-danger); opacity: 0.5; text-decoration: underline; }
</style>
