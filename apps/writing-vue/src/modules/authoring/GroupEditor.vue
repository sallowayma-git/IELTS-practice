<template>
  <article class="card group" :data-path="path" @focusin="remember" @keydown.alt="shortcut">
    <div class="group__head">
      <h3>{{ name }} <span class="section-meta">{{ range }}</span></h3>
      <ItemActions :name="name" :index="g" :count="editor.paper.value.groups.length"
        @move="editor.edit((paper) => moveItem(paper, 'groups', g, $event))"
        @remove="editor.edit((paper) => removeGroup(paper, g))" />
    </div>

    <div class="group__settings">
      <label class="field">
        <span class="field-label">{{ t('authoring.task-type') }}</span>
        <select class="select" :value="group.taskType" @change="editor.edit((paper) => changeType(paper, g, $event.target.value))">
          <option v-for="type in taskTypes(editor.paper.value.activity)" :key="type" :value="type">{{ t(`authoring.type-${type}`) }}</option>
        </select>
      </label>
      <label v-if="listening" class="field">
        <span class="field-label">{{ t('authoring.part') }}</span>
        <select class="select" :value="group.section" @change="editor.edit((paper) => setAt(paper, `${path}.section`, Number($event.target.value)))">
          <option v-for="part in 4" :key="part" :value="part">{{ t('authoring.part-n', { n: part }) }}</option>
        </select>
      </label>
    </div>

    <MarkupField :path="`${path}.instructions`" :label="t('authoring.instructions')" />

    <section v-if="showContent" class="group__section" :data-path="`${path}.content`">
      <h4>{{ t('authoring.content') }}</h4>
      <p class="field-help">{{ t('authoring.content-help') }}</p>
      <BlockEditor v-for="(block, index) in group.content" :key="index" :block="block" :list="`${path}.content`"
        :index="index" :count="group.content.length" />
      <div class="group__add">
        <button v-for="kind in BLOCK_KINDS" :key="kind" class="btn btn-ghost btn-sm" type="button"
          @click="editor.edit((paper) => insertItem(paper, `${path}.content`, newBlock(kind)))">
          {{ t('authoring.add-block', { name: t(`authoring.block-${kind}`) }) }}
        </button>
        <ImageInput :label="t('authoring.add-picture')" @image="addPicture" />
      </div>
    </section>

    <div v-if="canBlank">
      <button class="btn btn-secondary btn-sm" type="button" :disabled="!cursor" @mousedown.prevent @click="addBlank">
        {{ t('authoring.insert-blank') }}
      </button>
      <span class="field-help group__hint">{{ t('authoring.insert-blank-help') }}</span>
    </div>

    <template v-if="group.options.length || (bankAllowed(group.taskType) && answerKind(group.taskType) === 'bank')">
      <OptionList :g="g" :legend="t('authoring.choices')" />
      <label class="group__check">
        <input type="checkbox" :checked="group.allowReuse" @change="editor.edit((paper) => setAt(paper, `${path}.allowReuse`, $event.target.checked))" />
        {{ t('authoring.allow-reuse') }}
      </label>
    </template>
    <div v-else-if="bankAllowed(group.taskType)" :data-path="`${path}.options`">
      <button class="btn btn-ghost btn-sm" type="button" @click="editor.edit((paper) => addOption(paper, g, null))">
        {{ t('authoring.add-word-list') }}
      </button>
    </div>

    <ol class="group__questions" :data-path="`${path}.questions`">
      <QuestionEditor v-for="(question, index) in group.questions" :key="question.id" :g="g" :q="index" />
    </ol>
    <div>
      <button class="btn btn-secondary btn-sm" type="button" @click="editor.edit((paper) => addQuestion(paper, g))">
        {{ t('authoring.add-question') }}
      </button>
    </div>
  </article>
</template>

<script setup>
import { computed, inject, nextTick, shallowRef } from 'vue'
import { t } from '@/i18n/index.js'
import BlockEditor from './BlockEditor.vue'
import ImageInput from './ImageInput.vue'
import ItemActions from './ItemActions.vue'
import MarkupField from './MarkupField.vue'
import OptionList from './OptionList.vue'
import QuestionEditor from './QuestionEditor.vue'
import {
  addImage, addOption, addQuestion, answerKind, bankAllowed, caretAfterBlank, changeType, fromDisplay, insertBlank,
  insertItem, isCompletion, moveItem, newBlock, removeGroup, setAt, takesBlanks, taskTypes
} from './paper.js'

const BLOCK_KINDS = ['text', 'heading', 'list', 'table', 'flow']

const props = defineProps({ g: { type: Number, required: true } })
const editor = inject('examEditor')
const group = computed(() => editor.paper.value.groups[props.g])
const path = computed(() => `groups.${props.g}`)
const name = computed(() => t('authoring.group-n', { n: props.g + 1 }))
const listening = computed(() => editor.paper.value.activity === 'listening')
const showContent = computed(() => isCompletion(group.value.taskType) || group.value.content.length > 0)
const canBlank = computed(() => takesBlanks(group.value.taskType) && (showContent.value || group.value.taskType === 'short_answer'))
const range = computed(() => {
  const questions = group.value.questions
  if (!questions.length) return ''
  const from = editor.numbers.value.get(questions[0].id).from
  const to = editor.numbers.value.get(questions.at(-1).id).to
  return from === to ? t('authoring.question-n', { n: from }) : t('authoring.questions-range', { from, to })
})

// The text field the cursor was last in, where "insert a blank" puts it.
const cursor = shallowRef(null)

function remember(event) {
  const field = event.target
  if (field.tagName !== 'TEXTAREA') return
  const target = field.dataset.markup
  cursor.value = target && /\.(content|prompt)/.test(target) ? field : null
}

// Tabbing to the button passes other fields, so the keyboard inserts from the field itself.
function shortcut(event) {
  if (!canBlank.value || event.code !== 'KeyB' || event.ctrlKey || event.metaKey) return
  if (event.isComposing || event.target !== cursor.value) return
  event.preventDefault()
  if (event.repeat) return
  addBlank()
}

async function addBlank() {
  const field = cursor.value
  if (!field?.isConnected) {
    cursor.value = null
    return
  }
  // Never split a blank that is already there.
  let at = field.selectionStart
  for (const match of field.value.matchAll(/\[\[[^[\]]+\]\]/g)) {
    if (at > match.index && at < match.index + match[0].length) at = match.index + match[0].length
  }
  const target = field.dataset.markup
  const numbers = editor.numbers.value
  const before = fromDisplay(field.value.slice(0, at), numbers)
  const after = fromDisplay(field.value.slice(at), numbers)
  editor.edit((paper) => insertBlank(paper, props.g, target, before, after))
  const caret = caretAfterBlank(editor.paper.value, target, after)
  // Writing the new text moves the caret to the end. This does not take the focus.
  await nextTick()
  field.setSelectionRange(caret, caret)
}

function addPicture(dataUrl) {
  editor.edit((paper) => {
    const added = addImage(paper, dataUrl)
    return insertItem(added.paper, `${path.value}.content`, { type: 'image', imageId: added.id, alt: '' })
  })
}
</script>

<style scoped>
.group { display: flex; flex-direction: column; gap: var(--anth-space-4); }
.group__head { display: flex; align-items: center; justify-content: space-between; gap: var(--anth-space-3); }
.group__head h3 { margin: 0; }
.group__settings { display: flex; flex-wrap: wrap; gap: var(--anth-space-3); }
.group__settings > .field { min-width: 220px; }
.group__section { display: flex; flex-direction: column; gap: var(--anth-space-3); }
.group__section h4, .group__section p { margin: 0; }
.group__add { display: flex; flex-wrap: wrap; align-items: flex-end; gap: var(--anth-space-2); }
.group__hint { margin-left: var(--anth-space-2); }
.group__check { display: inline-flex; align-items: center; gap: var(--anth-space-2); }
.group__questions { display: flex; flex-direction: column; gap: var(--anth-space-4); margin: 0; padding: 0; list-style: none; }
</style>
