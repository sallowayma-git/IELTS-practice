<template>
  <section class="section" data-path="passage">
    <div class="section-head">
      <h2>{{ t('authoring.passage') }}</h2>
      <button class="btn btn-ghost btn-sm" type="button" @click="editor.edit((paper) => letterParagraphs(paper, !lettered))">
        {{ lettered ? t('authoring.remove-letters') : t('authoring.letter-paragraphs') }}
      </button>
    </div>

    <ol class="paragraphs">
      <li v-for="(paragraph, index) in paragraphs" :key="index" class="card paragraph" :data-path="`${LIST}.${index}`">
        <div class="paragraph__head">
          <strong>{{ t('authoring.paragraph-n', { n: index + 1 }) }}</strong>
          <label class="paragraph__letter">
            <span class="field-label">{{ t('authoring.letter') }}</span>
            <input class="input" type="text" maxlength="3" :value="paragraph.label ?? ''"
              @input="set(`${LIST}.${index}.label`, $event.target.value.trim() || null)" />
          </label>
          <ItemActions :name="t('authoring.paragraph-n', { n: index + 1 })" :index="index" :count="paragraphs.length"
            @move="editor.edit((paper) => moveItem(paper, LIST, index, $event))"
            @remove="editor.edit((paper) => removeItem(paper, LIST, index))" />
        </div>
        <MarkupField :path="`${LIST}.${index}.text`" :label="t('authoring.paragraph-text')" :rows="5" />
        <div v-if="paragraph.imageId" class="paragraph__image">
          <img :src="editor.paper.value.images[paragraph.imageId]" :alt="t('authoring.picture')" />
          <button class="btn btn-danger-ghost btn-sm" type="button" @click="set(`${LIST}.${index}.imageId`, null)">
            {{ t('authoring.remove-picture') }}
          </button>
        </div>
        <ImageInput v-else :label="t('authoring.add-picture')" :target="paragraph" @image="attach" />
      </li>
    </ol>

    <div>
      <button class="btn btn-secondary btn-sm" type="button" @click="editor.edit((paper) => insertItem(paper, LIST, newParagraph()))">
        {{ t('authoring.add-paragraph') }}
      </button>
    </div>
  </section>
</template>

<script setup>
import { computed, inject } from 'vue'
import { t } from '@/i18n/index.js'
import ImageInput from './ImageInput.vue'
import ItemActions from './ItemActions.vue'
import MarkupField from './MarkupField.vue'
import { addImage, insertItem, letterParagraphs, moveItem, newParagraph, removeItem, setAt } from './paper.js'

const LIST = 'passage.paragraphs'
const editor = inject('examEditor')
const paragraphs = computed(() => editor.paper.value.passage?.paragraphs ?? [])
const lettered = computed(() => paragraphs.value.some((paragraph) => paragraph.label))

const set = (path, value) => editor.edit((paper) => setAt(paper, path, value), path)

function attach(dataUrl, paragraph) {
  const index = paragraphs.value.indexOf(paragraph)
  // Edited or removed while the picture loaded: do not guess another paragraph.
  if (index < 0) return editor.fail(t('authoring.picture-paragraph-changed'))
  editor.edit((paper) => {
    const added = addImage(paper, dataUrl)
    return setAt(added.paper, `${LIST}.${index}.imageId`, added.id)
  })
}
</script>

<style scoped>
.paragraphs { display: flex; flex-direction: column; gap: var(--anth-space-3); margin: 0; padding: 0; list-style: none; }
.paragraph { display: flex; flex-direction: column; gap: var(--anth-space-3); }
.paragraph > .image-input { align-self: flex-start; }
.paragraph__head { display: flex; align-items: center; flex-wrap: wrap; gap: var(--anth-space-3); }
.paragraph__head > :last-child { margin-left: auto; }
.paragraph__letter { display: flex; align-items: center; gap: var(--anth-space-2); }
.paragraph__letter .input { width: 64px; }
.paragraph__image img { display: block; max-width: 100%; max-height: 240px; }
</style>
