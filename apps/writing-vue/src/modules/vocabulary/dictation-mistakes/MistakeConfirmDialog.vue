<template>
  <dialog ref="dialog" class="mconfirm" :aria-labelledby="titleId" :aria-describedby="messageId" @close="onClose" @cancel.prevent="$emit('cancel')">
    <form method="dialog" @submit.prevent="$emit('confirm', checked)">
      <h3 :id="titleId">{{ title }}</h3>
      <p :id="messageId">{{ message }}</p>
      <label v-if="checkboxLabel" class="mconfirm__check">
        <input v-model="checked" type="checkbox"><span>{{ checkboxLabel }}</span>
      </label>
      <div class="mconfirm__actions">
        <button type="button" class="btn btn-secondary" :autofocus="destructive" @click="$emit('cancel')">{{ t('dictation-mistakes.cancel') }}</button>
        <button type="submit" class="btn btn-primary" :autofocus="!destructive">{{ t('dictation-mistakes.confirm') }}</button>
      </div>
    </form>
  </dialog>
</template>

<script setup>
import { onMounted, ref, watch } from 'vue'
import { t } from '../../../i18n/index.js'

const props = defineProps({
  open: { type: Boolean, default: false },
  title: { type: String, required: true },
  message: { type: String, required: true },
  checkboxLabel: { type: String, default: '' },
  destructive: { type: Boolean, default: false }
})
const emit = defineEmits(['confirm', 'cancel'])
const dialog = ref(null)
const checked = ref(false)
const uid = Math.random().toString(36).slice(2, 8)
const titleId = `mconfirm-${uid}`
const messageId = `mconfirm-msg-${uid}`

function sync() {
  const el = dialog.value
  if (!el) return
  if (props.open && !el.open) { checked.value = false; el.showModal() }
  if (!props.open && el.open) el.close()
}
const onClose = () => { if (props.open) emit('cancel') }
watch(() => props.open, sync)
onMounted(sync)
</script>

<style scoped>
.mconfirm { max-width: 26rem; padding: var(--anth-space-5, 1.5rem); border: 1px solid var(--anth-rule); border-radius: var(--anth-radius-card); background: var(--anth-surface-raised); color: var(--anth-ink); }
.mconfirm::backdrop { background: rgb(0 0 0 / 0.35); }
.mconfirm h3, .mconfirm p { margin: 0 0 var(--anth-space-3); }
.mconfirm__check { display: flex; align-items: center; gap: var(--anth-space-2); margin-bottom: var(--anth-space-3); }
.mconfirm__actions { display: flex; justify-content: flex-end; gap: var(--anth-space-2); }
</style>
