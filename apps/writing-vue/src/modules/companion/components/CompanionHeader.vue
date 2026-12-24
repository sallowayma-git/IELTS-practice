<template>
  <header class="co-head">
    <NinaSeal :name="name" :size="34" />
    <div class="co-head__titles">
      <form v-if="editing" class="co-head__edit" @submit.prevent="commit">
        <input ref="field" v-model="draft" class="input" maxlength="80" :aria-label="t('companion.rename')" @keydown.esc="editing = false" @blur="commit" />
      </form>
      <button v-else class="co-head__title" type="button" :disabled="!thread || readOnly" :title="thread && !readOnly ? t('companion.rename') : ''" @click="start">
        {{ thread?.title || t('companion.new-thread-title', { name }) }}
      </button>
      <p v-if="thread?.source" class="co-head__sub">
        <span class="co-dot" :class="`co-dot--${thread.source.activity}`" aria-hidden="true"></span>{{ thread.source.label }}
      </p>
      <p v-else-if="thread" class="co-head__sub">{{ t('companion.subtitle', { name }) }}</p>
    </div>
    <slot />
  </header>
</template>

<script setup>
import { nextTick, ref } from 'vue'
import { t } from '@/i18n/index.js'
import NinaSeal from './NinaSeal.vue'

const props = defineProps({
  thread: { type: Object, default: null },
  name: { type: String, default: '' },
  readOnly: { type: Boolean, default: false }
})
const emit = defineEmits(['rename'])

const editing = ref(false)
const draft = ref('')
const field = ref(null)

async function start() {
  draft.value = props.thread.title
  editing.value = true
  await nextTick()
  field.value?.select()
}

function commit() {
  if (!editing.value) return
  editing.value = false
  const title = draft.value.trim()
  if (title && title !== props.thread.title) emit('rename', props.thread.id, title)
}
</script>
