<template>
  <div class="setting-row">
    <div class="setting-row__copy">
      <label for="coach-name-input"><strong>{{ t('companion.settings-name') }}</strong></label>
      <span id="coach-name-help">{{ t('companion.settings-name-help') }}</span>
      <span v-if="error" role="alert">{{ error }}</span>
    </div>
    <form class="setting-row__control coach-name" @submit.prevent="save">
      <input id="coach-name-input" v-model="draft" class="input" maxlength="16" aria-describedby="coach-name-help" :disabled="busy" />
      <button class="btn btn-secondary" type="submit" :disabled="!canSave">{{ saved ? t('companion.settings-saved') : t('companion.settings-save') }}</button>
    </form>
  </div>
</template>

<script setup>
import { computed, onMounted, ref, watch } from 'vue'
import { t, formatUiError } from '@/i18n/index.js'
import { loadCompanionProfile, saveCompanionName, useCompanionProfile } from '@/modules/companion/composables/useCompanionProfile.js'

const { profile } = useCompanionProfile()
const draft = ref('')
const busy = ref(false)
const saved = ref(false)
const error = ref('')

const trimmed = computed(() => draft.value.trim())
const canSave = computed(() => !busy.value && trimmed.value.length >= 1 && trimmed.value !== profile.value?.name)

watch(profile, (value) => { if (value) draft.value = value.name }, { immediate: true })
watch(draft, () => { saved.value = false })
onMounted(() => { loadCompanionProfile() })

async function save() {
  if (!canSave.value) return
  busy.value = true
  error.value = ''
  try {
    await saveCompanionName(trimmed.value)
    saved.value = true
  } catch (failure) {
    error.value = formatUiError(failure, 'companion.settings-failed')
  } finally {
    busy.value = false
  }
}
</script>

<style scoped>
.coach-name { flex-wrap: nowrap; }
.coach-name .input { width: 9rem; min-width: 0; }
.coach-name button { flex: none; }
</style>
