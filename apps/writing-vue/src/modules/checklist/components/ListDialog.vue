<template>
  <Teleport to="body">
    <div class="atlas-paper" @keydown.esc="$emit('close')">
      <div class="dialog-overlay" role="presentation" v-on="scrim">
        <form class="dialog dialog-sm" role="dialog" aria-modal="true" :aria-label="heading" data-list-dialog @submit.prevent="save">
          <header class="dialog-header"><h3>{{ heading }}</h3></header>
          <div class="dialog-body cl-list-form">
            <label>{{ t('checklist.list-name') }}<input ref="field" v-model="name" class="input" maxlength="20" required /></label>
            <fieldset class="cl-colors">
              <legend>{{ t('checklist.list-color') }}</legend>
              <label v-for="item in LIST_COLORS" :key="item" :data-tone="item" :title="t(`checklist.color-${item}`)">
                <input v-model="color" type="radio" name="list-color" :value="item" :aria-label="t(`checklist.color-${item}`)" /><i class="cl-dot" aria-hidden="true"></i>
              </label>
            </fieldset>
            <p v-if="failed" class="inline-message inline-message-error" role="alert">{{ store.error }}</p>
          </div>
          <footer class="dialog-footer">
            <button v-if="list.id" type="button" class="btn btn-ghost btn-sm cl-list-form__delete" data-delete-list @click="remove">{{ t(confirming ? 'checklist.delete-list-confirm' : 'checklist.delete-list') }}</button>
            <button v-if="!confirming" type="button" class="btn btn-secondary btn-sm" @click="$emit('close')">{{ t('checklist.cancel') }}</button>
            <button v-if="!confirming" class="btn btn-primary btn-sm" :disabled="!name.trim()">{{ t('checklist.save') }}</button>
            <button v-else type="button" class="btn btn-secondary btn-sm" @click="confirming = false">{{ t('checklist.cancel') }}</button>
          </footer>
        </form>
      </div>
    </div>
  </Teleport>
</template>

<script setup>
import { computed, onMounted, ref } from 'vue'
import { t } from '@/i18n/index.js'
import { useScrimDismiss } from '@/modules/settings/useScrimDismiss.js'
import { LIST_COLORS } from '../checklistCore.js'
import { useChecklist } from '../useChecklist.js'

const props = defineProps({ list: { type: Object, required: true } })
const emit = defineEmits(['close', 'created'])
const store = useChecklist()
const field = ref(null)
const name = ref(props.list.name || '')
const color = ref(props.list.color || 'sky')
const confirming = ref(false)
const failed = ref(false)
const scrim = useScrimDismiss(() => emit('close'))
const heading = computed(() => t(props.list.id ? 'checklist.edit-list' : 'checklist.add-list'))

async function send(action) {
  const result = await store.run(action)
  failed.value = !result
  if (!result) return
  if (result.createdId) emit('created', result.createdId)
  emit('close')
}

function save() {
  const { id } = props.list
  return send({ kind: id ? 'updateList' : 'addList', ...(id ? { id } : {}), name: name.value.trim(), color: color.value })
}

function remove() {
  if (!confirming.value) confirming.value = true
  else void send({ kind: 'removeList', id: props.list.id })
}

onMounted(() => field.value.focus())
</script>
