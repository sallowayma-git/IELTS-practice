<template>
  <label class="btn btn-ghost btn-sm image-input">
    <input class="sr-only" type="file" :accept="IMAGE_ACCEPT" @change="choose" />
    {{ label }}
  </label>
</template>

<script setup>
import { inject } from 'vue'
import { t } from '@/i18n/index.js'
import { IMAGE_ACCEPT, readImage } from './images.js'

// `target` is what the picture is for when chosen; it comes back with the picture.
const props = defineProps({
  label: { type: String, required: true },
  target: { type: Object, default: null }
})
const emit = defineEmits(['image'])
const editor = inject('examEditor')

async function choose(event) {
  const input = event.target
  const file = input.files?.[0]
  if (!file) return
  const target = props.target
  try {
    emit('image', await readImage(file), target)
  } catch {
    editor.fail(t('authoring.image-failed'))
  }
  input.value = ''
}
</script>

<style scoped>
.image-input { position: relative; }
.image-input:focus-within { outline: 2px solid var(--anth-accent); outline-offset: 2px; }
</style>
