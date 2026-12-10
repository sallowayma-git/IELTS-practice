<template>
  <section id="settings-ai" class="card settings-card ai-settings-panel" aria-labelledby="settings-ai-title">
    <div class="panel-header">
      <div class="settings-card__head">
        <h2 id="settings-ai-title">{{ t('settings.ai-and-evaluation') }}</h2>
        <p class="field-help">{{ t('settings.configure-models-custom-instructions-and-temperature-api') }}</p>
      </div>
    </div>
    <div class="setting-row">
      <div class="setting-row__copy">
        <strong>{{ t('settings.evaluation-channel') }}</strong>
        <span>{{ t('settings.provider-default-model-api-key-and-temperature') }}</span>
      </div>
      <div class="setting-row__control">
        <button class="btn btn-secondary" type="button" data-tour="settings-ai-config" data-settings-open="api" @click="openConfigDialog('api')">{{ t('settings.configure') }}</button>
      </div>
    </div>
    <div class="setting-row">
      <div class="setting-row__copy">
        <strong>{{ t('settings.provider-sign-in') }}</strong>
        <span>{{ t('settings.sign-in-with-a-subscription-account-without') }}</span>
      </div>
      <div class="setting-row__control">
        <button class="btn btn-secondary" type="button" data-tour="settings-subscription" data-settings-open="subscription" @click="openSubscriptions">{{ t('subscriptions.sign-in') }}</button>
      </div>
    </div>
    <div class="setting-row">
      <div class="setting-row__copy">
        <strong id="coach-auto-save-title">{{ t('settings.automatically-save-coaching-preferences') }}</strong>
        <span id="coach-auto-save-help">{{ t('settings.eligible-explicit-preferences-are-saved-automatically-72') }}</span>
        <span v-if="coachAutoSaveError" role="alert">{{ coachAutoSaveError }}</span>
      </div>
      <div class="setting-row__control">
        <label class="check-label">
          <SettingSwitch :model-value="coachAutoSave ?? true" :disabled="coachAutoSaveBusy || coachAutoSave === null"
            aria-labelledby="coach-auto-save-title" aria-describedby="coach-auto-save-help"
            @update:model-value="saveCoachAutoSave" />
          <span>{{ coachAutoSave === null ? t('settings.loading-setting') : coachAutoSave ? t('settings.on') : t('settings.off') }}</span>
        </label>
        <button v-if="coachAutoSave === null && coachAutoSaveError" class="btn btn-secondary btn-sm" type="button"
          @click="saveCoachAutoSave()">{{ t('settings.try-again') }}</button>
      </div>
    </div>
    <CoachNameRow />
    <div class="setting-row">
      <div class="setting-row__copy">
        <strong>{{ t('settings.custom-instructions') }}</strong>
        <span>{{ t('settings.add-ai-instructions-for-individual-features-atlas') }}</span>
      </div>
      <div class="setting-row__control">
        <button class="btn btn-secondary" type="button" data-tour="settings-prompts" data-settings-open="prompts" @click="promptsOpen = true">{{ t('settings.manage') }}</button>
      </div>
    </div>
    <div class="settings-stats">
      <div class="stat">
        <span class="stat-label">{{ t('settings.enabled-configurations') }}</span>
        <span class="stat-value">{{ enabledConfigCount }}</span>
      </div>
      <div class="stat">
        <span class="stat-label">{{ t('settings.all-configurations') }}</span>
        <span class="stat-value">{{ totalConfigCount }}</span>
      </div>
      <div class="stat">
        <span class="stat-label">{{ t('settings.active-snapshot') }}</span>
        <span class="stat-value stat-value--text">{{ activeProfile ? profileLabel(activeProfile) : t('settings.no-snapshot') }}</span>
      </div>
    </div>
  </section>

  <AiConfigDialog
    v-if="configDialog.open"
    :key="configDialog.nonce"
    :initial-tab="configDialog.tab"
    :focus-form="configDialog.focusForm"
    @close="configDialog.open = false"
    @subscriptions="openSubscriptions"
  />
  <PromptManagerDialog v-if="promptsOpen" @close="promptsOpen = false" />
  <SubscriptionDialog
    v-if="subscriptionsOpen"
    :configs="apiConfigs"
    @close="subscriptionsOpen = false"
    @api-key="openApiKeySetup"
    @changed="loadApiConfigs"
  />
</template>

<script setup>
import { t, formatUiError } from '@/i18n/index.js'
import { onMounted, reactive, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import SubscriptionDialog from '@/components/SubscriptionDialog.vue'
import { notebookPreferenceQueue } from '@/api/memory-repository.js'
import AiConfigDialog from './AiConfigDialog.vue'
import CoachNameRow from './CoachNameRow.vue'
import PromptManagerDialog from './PromptManagerDialog.vue'
import SettingSwitch from './SettingSwitch.vue'
import { useAiConfigs } from './useAiConfigs.js'
import { profileLabel, usePromptProfiles } from './usePromptProfiles.js'

const props = defineProps({
  /** Bumped by the page after a restore replaced the stored data. */
  reloadToken: { type: Number, default: 0 }
})

const router = useRouter()
const route = useRoute()
const { apiConfigs, enabledConfigCount, totalConfigCount, loadApiConfigs, resetApiForm } = useAiConfigs()
const { activeProfile, load: loadPromptProfiles } = usePromptProfiles()

const configDialog = reactive({ open: false, nonce: 0, tab: 'api', focusForm: false })
const promptsOpen = ref(false)
const subscriptionsOpen = ref(false)
const coachAutoSave = ref(null)
const coachAutoSaveError = ref('')
const coachAutoSaveBusy = ref(false)

async function saveCoachAutoSave(enabled) {
  const previous = coachAutoSave.value
  const updating = typeof enabled === 'boolean'
  if (updating) coachAutoSave.value = enabled
  coachAutoSaveBusy.value = true
  coachAutoSaveError.value = ''
  try {
    const state = await notebookPreferenceQueue(updating ? { kind: 'enable', enabled } : { kind: 'list' })
    coachAutoSave.value = state.enabled
  } catch (failure) {
    coachAutoSave.value = previous
    coachAutoSaveError.value = formatUiError(failure, 'settings.could-not-update-preferences-try-again')
  } finally {
    coachAutoSaveBusy.value = false
  }
}

function openConfigDialog(tab, focusForm = false) {
  Object.assign(configDialog, { open: true, nonce: configDialog.nonce + 1, tab, focusForm })
}

function openSubscriptions() {
  configDialog.open = false
  subscriptionsOpen.value = true
}

function openApiKeySetup() {
  subscriptionsOpen.value = false
  resetApiForm()
  openConfigDialog('api', true)
}

function consumeApiKeySetup() {
  if (route.query.setup !== 'api-key') return
  const query = { ...route.query }
  delete query.setup
  void router.replace({ path: route.path, query, hash: route.hash })
  openApiKeySetup()
}

function reload() {
  void saveCoachAutoSave()
  loadApiConfigs()
  loadPromptProfiles()
}

onMounted(() => {
  reload()
  consumeApiKeySetup()
})

watch(() => route.query.setup, consumeApiKeySetup)
watch(() => props.reloadToken, reload)
</script>
