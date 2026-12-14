<template>
  <form class="co-composer" @submit.prevent="submit">
    <div class="co-composer__box">
      <HeartShower v-if="shower" @done="shower = false" />
      <MentionMenu v-if="mention" ref="menu" :query="mention.query" @choose="choose" />
      <input ref="picker" hidden type="file" :accept="fileTypes" @change="pickFile" @cancel="field?.focus()" />
      <div v-if="references.length" class="co-attachments">
        <button
          v-for="(item, i) in references"
          :key="item.label"
          type="button"
          class="co-attachment-chip"
          :data-ref-kind="item.kind"
          :aria-label="t('companion.remove-ref', { label: item.label })"
          @click="references.splice(i, 1); problem = ''"
        >
          <span class="co-attachment-chip__label">@{{ item.label }}</span>
          <span class="co-attachment-chip__close" aria-hidden="true">×</span>
        </button>
      </div>
      <small v-if="problem || busy" role="status">{{ problem || t('companion.loading-ref') }}</small>
      <textarea
        ref="field"
        v-model="text"
        class="co-composer__input"
        rows="1"
        :maxlength="LIMIT"
        :disabled="disabled"
        :placeholder="t('companion.placeholder', { name })"
        :aria-label="t('companion.message-label')"
        :readonly="busy"
        aria-haspopup="listbox"
        @input="onInput"
        @click="syncMention"
        @blur="mention = null"
        @keydown="onKey"
        @keyup.left="syncMention"
        @keyup.right="syncMention"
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

import HeartShower from './HeartShower.vue'
import MentionMenu from './MentionMenu.vue'
import { fileTypes, mentionAt, readTextFile } from '../mentions.js'

const LIMIT = 4000
const menu = ref(null)
const mention = ref(null)
const picker = ref(null)
const references = ref([])
const problem = ref('')
const busy = ref(false)
const shower = ref(false)

const props = defineProps({
  sending: { type: Boolean, default: false },
  disabled: { type: Boolean, default: false },
  name: { type: String, default: '' }
})
const emit = defineEmits(['send', 'stop'])

const text = ref('')
const field = ref(null)
const canSend = computed(() => !busy.value && !props.sending && !props.disabled && text.value.trim().length > 0)

function grow() {
  const el = field.value
  if (!el) return
  el.style.height = 'auto'
  el.style.height = `${el.scrollHeight}px`
}

function submit() {
  if (!canSend.value) return
  mention.value = null
  problem.value = ''
  const question = text.value.trim()
  if (question === '马梓恒') {
    shower.value = true
  } else {
    emit('send', question, references.value.length ? references.value : undefined)
    references.value = []
  }
  text.value = ''
  nextTick(grow)
}

function syncMention() {
  const el = field.value
  mention.value = el.selectionStart === el.selectionEnd ? mentionAt(el.value, el.selectionStart) : null
}

function onInput(event) {
  grow()
  if (!event.isComposing) syncMention()
}

function onKey(event) {
  if (event.isComposing || event.keyCode === 229 || event.shiftKey) return
  const key = event.key
  if (mention.value && ['Escape', 'ArrowUp', 'ArrowDown', 'Enter', 'Tab'].includes(key)) {
    event.preventDefault()
    if (key === 'Escape') mention.value = null
    else menu.value?.navigate(key)
  } else if (key === 'Enter') {
    event.preventDefault()
    submit()
  }
}

function choose(item) {
  const { start, end } = mention.value
  mention.value = null
  text.value = text.value.slice(0, start) + text.value.slice(end)
  problem.value = ''
  nextTick(() => {
    grow()
    field.value?.setSelectionRange(start, start)
  })
  if (item.kind === 'file') picker.value.click()
  else {
    const label = item.kind === 'writing' ? t('companion.writing') + ' · ' + item.id : item.id + ' · ' + item.title
    attach({ kind: item.kind, id: item.id, label: label.slice(0, 96) })
  }
}

function attach(item) {
  const items = references.value
  if (items.some(ref => ref.label === item.label)) problem.value = t('companion.ref-duplicate')
  else if (items.length >= 4) problem.value = t('companion.ref-limit')
  else items.push(item)
}

async function pickFile(event) {
  const file = event.target.files[0]
  event.target.value = ''
  if (!file) return
  busy.value = true
  try {
    const body = await readTextFile(file)
    if (body) attach({ kind: 'file', label: file.name.slice(0, 150), text: body })
    else problem.value = t(body === null ? 'companion.bad-file' : 'companion.ref-error')
  } catch {
    problem.value = t('companion.ref-error')
  } finally {
    busy.value = false
    field.value?.focus()
  }
}

defineExpose({ focus: () => field.value?.focus() })
</script>

<style scoped>
.co-composer__box { position: relative; }
.co-attachments {
  padding: 10px 14px 2px;
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}
.co-attachment-chip {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  max-width: 100%;
  padding: 4px 10px 4px 12px;
  border: var(--co-line);
  border-radius: 999px;
  background: var(--co-wash-cobalt);
  color: var(--ink-primary);
  font: inherit;
  font-size: 12.5px;
  font-weight: 600;
  line-height: 1.4;
  cursor: pointer;
  transition: transform 120ms ease, box-shadow 120ms ease, background-color 120ms ease;
}
.co-attachment-chip[data-ref-kind="writing"] { background: var(--co-wash-vermilion); }
.co-attachment-chip[data-ref-kind="listening"] { background: var(--co-wash-grass); }
.co-attachment-chip[data-ref-kind="file"] { background: var(--co-wash-mustard); }
.co-attachment-chip:hover {
  box-shadow: var(--shadow-sm);
  transform: translate(-1px, -1px);
}
.co-attachment-chip__label {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.co-attachment-chip__close {
  display: inline-grid;
  place-items: center;
  width: 16px;
  height: 16px;
  border-radius: 50%;
  background: rgba(31, 29, 26, 0.1);
  font-size: 12px;
  line-height: 1;
  flex: none;
}
.co-attachment-chip:hover .co-attachment-chip__close {
  background: var(--ink-primary);
  color: var(--bg-surface-raised);
}
small[role=status] { display: block; padding: 8px 14px 0; color: var(--accent-vermilion); font-size: 12.5px; }
</style>
