<template>
  <label class="field" :data-path="path">
    <span class="field-label">{{ label }}</span>
    <textarea class="textarea markup-field" :rows="rows" :data-markup="path" :value="toDisplay(text, numbers)"
      @input="input($event.target.value)"></textarea>
  </label>
</template>

<script setup>
import { computed, inject } from 'vue'
import { fromDisplay, getAt, setAt, toDisplay } from './paper.js'

const props = defineProps({
  path: { type: String, required: true },
  label: { type: String, required: true },
  rows: { type: Number, default: 2 }
})

const editor = inject('examEditor')
const text = computed(() => getAt(editor.paper.value, props.path) ?? '')
const numbers = editor.numbers

function input(value) {
  editor.edit((paper) => setAt(paper, props.path, fromDisplay(value, numbers.value)), props.path)
}
</script>

<style scoped>
.atlas-paper .field textarea.markup-field { min-height: 0; }
</style>
