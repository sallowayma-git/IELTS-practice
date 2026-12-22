<template>
  <fieldset class="options" :data-path="path">
    <legend class="field-label">{{ legend }}</legend>
    <div v-for="(option, index) in options" :key="index" class="option" :data-path="`${path}.${index}`">
      <input v-if="question && points === 1" type="radio" :name="`correct-${question.id}`" :checked="ticked.includes(option.label)"
        :aria-label="t('authoring.correct-option', { label: option.label })" @change="tick([option.label])" />
      <input v-else-if="question" type="checkbox" :checked="ticked.includes(option.label)"
        :disabled="!ticked.includes(option.label) && ticked.length >= points"
        :aria-label="t('authoring.correct-option', { label: option.label })" @change="toggle(option.label, $event.target.checked)" />
      <span class="option__label">{{ option.label }}</span>
      <input class="input" type="text" :value="option.text" :aria-label="t('authoring.option-n', { label: option.label })"
        @input="editor.edit((paper) => setAt(paper, `${path}.${index}.text`, $event.target.value), `${path}.${index}.text`)" />
      <ItemActions :name="t('authoring.option-n', { label: option.label })" :index="index" :count="options.length"
        @move="editor.edit((paper) => moveOption(paper, g, q, index, $event))"
        @remove="editor.edit((paper) => removeOption(paper, g, q, index))" />
    </div>
    <div>
      <button class="btn btn-ghost btn-sm" type="button" @click="editor.edit((paper) => addOption(paper, g, q))">
        {{ t('authoring.add-option') }}
      </button>
    </div>
  </fieldset>
</template>

<script setup>
import { computed, inject } from 'vue'
import { t } from '@/i18n/index.js'
import ItemActions from './ItemActions.vue'
import { addOption, moveOption, removeOption, setAt, tickedLabels, toggleLabel } from './paper.js'

// The shared bank of group `g`, or with `q` that question's own choices, ticked in place.
const props = defineProps({
  g: { type: Number, required: true },
  q: { type: Number, default: null },
  legend: { type: String, required: true }
})

const editor = inject('examEditor')
const group = computed(() => editor.paper.value.groups[props.g])
const question = computed(() => props.q == null ? null : group.value.questions[props.q])
const options = computed(() => question.value ? question.value.options : group.value.options)
const path = computed(() => props.q == null ? `groups.${props.g}.options` : `groups.${props.g}.questions.${props.q}.options`)
const points = computed(() => question.value?.points ?? 1)
const answer = computed(() => question.value?.answer ?? [])
const ticked = computed(() => tickedLabels(options.value, answer.value))

function tick(labels) {
  editor.edit((paper) => setAt(paper, `groups.${props.g}.questions.${props.q}.answer`, labels))
}

function toggle(label, checked) {
  tick(toggleLabel(options.value, answer.value, label, checked))
}
</script>

<style scoped>
.options { display: flex; flex-direction: column; gap: var(--anth-space-2); min-width: 0; margin: 0; padding: 0; border: 0; }
.option { display: flex; align-items: center; gap: var(--anth-space-2); }
.option__label { min-width: 2.5em; font-weight: var(--anth-weight-medium); }
</style>
