<template>
  <form class="co-composer" @submit.prevent="submit">
    <div class="co-composer__box">
      <textarea
        ref="field"
        v-model="text"
        class="co-composer__input"
        rows="1"
        :maxlength="LIMIT"
        :disabled="disabled"
        :placeholder="t('companion.placeholder', { name })"
        :aria-label="t('companion.message-label')"
        @input="grow"
        @keydown.enter="onEnter"
      ></textarea>
      <div class="co-composer__bar">
        <span class="co-composer__count" :class="{ 'is-near': text.length > LIMIT - 200 }">{{ text.length }}/{{ LIMIT }}</span>
        <span class="co-composer__hint">{{ t('companion.send-hint') }}</span>
        <button v-if="sending" class="btn btn-secondary btn-sm co-composer__stop" type="button" @click="$emit('stop')">■ {{ t('companion.stop') }}</button>
        <button v-else class="btn btn-primary btn-sm" type="submit" :disabled="!canSend">{{ t('companion.send') }}</button>
      </div>
    </div>
  </form>
</template>

<script setup>
import { computed, nextTick, ref } from 'vue'
import { t } from '@/i18n/index.js'

const LIMIT = 4000

const props = defineProps({
  sending: { type: Boolean, default: false },
  disabled: { type: Boolean, default: false },
  name: { type: String, default: '' }
})
const emit = defineEmits(['send', 'stop'])

const text = ref('')
const field = ref(null)
const canSend = computed(() => !props.sending && !props.disabled && text.value.trim().length > 0)

function grow() {
  const el = field.value
  if (!el) return
  el.style.height = 'auto'
  el.style.height = `${el.scrollHeight}px`
}

function submit() {
  if (!canSend.value) return
  emit('send', text.value.trim())
  text.value = ''
  nextTick(grow)
}

// Enter sends; Shift+Enter breaks the line; an IME confirming a candidate never sends.
function onEnter(event) {
  if (event.shiftKey || event.isComposing || event.keyCode === 229) return
  event.preventDefault()
  submit()
}

defineExpose({ focus: () => field.value?.focus() })
</script>
