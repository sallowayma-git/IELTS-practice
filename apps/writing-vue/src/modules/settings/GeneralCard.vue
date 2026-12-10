<template>
  <section id="settings-general" class="card settings-card system-management-panel" aria-labelledby="settings-general-title">
    <div class="panel-header">
      <div class="settings-card__head">
        <h2 id="settings-general-title">{{ t('settings.general') }}</h2>
        <p class="field-help">{{ t('settings.question-bank-accounts-onboarding-and-app-updates') }}</p>
      </div>
    </div>
    <JiufenAccountPanel />
    <IdictationAccountPanel />
    <div class="setting-row">
      <div class="setting-row__copy">
        <strong>{{ t('settings.getting-started') }}</strong>
        <span>{{ t('settings.review-the-quick-guide') }}</span>
      </div>
      <div class="setting-row__control">
        <button class="btn btn-secondary" id="show-onboarding-btn" type="button" @click="emit('onboarding')">{{ t('settings.show-guide') }}</button>
      </div>
    </div>
    <div class="setting-row">
      <div class="setting-row__copy">
        <strong>{{ t('settings.app-updates') }}</strong>
        <span>{{ t('settings.question-bank-updates-in-place-app-updates') }}</span>
      </div>
      <div class="setting-row__control">
        <button class="btn btn-secondary" id="check-updates-btn" type="button" data-update-action="open-modal" @click="emit('updates')">{{ t('settings.check-for-updates') }}</button>
      </div>
    </div>
    <div class="setting-row">
      <div class="setting-row__copy">
        <strong id="ota-auto-check-title">{{ t('settings.check-for-updates-automatically') }}</strong>
        <span id="ota-auto-check-help">{{ t('settings.when-enabled-atlas-checks-at-startup-at') }}</span>
      </div>
      <div class="setting-row__control">
        <label class="check-label">
          <SettingSwitch id="ota-auto-check" :model-value="otaAutoCheck" aria-labelledby="ota-auto-check-title"
            aria-describedby="ota-auto-check-help" @update:model-value="saveOtaAutoCheck" />
          <span>{{ otaAutoCheck ? t('settings.on') : t('settings.off') }}</span>
        </label>
      </div>
    </div>
  </section>
</template>

<script setup>
import { t } from '@/i18n/index.js'
import { ref } from 'vue'
import { AUTO_CHECK_KEY } from '@/composables/useAppUpdates.js'
import { useTauriPreferences } from '@/composables/useTauriPreferences.js'
import SettingSwitch from './SettingSwitch.vue'
import JiufenAccountPanel from '../../../../../plug/jiufen/JiufenAccountPanel.vue'
import IdictationAccountPanel from '../../../../../plug/idictation/IdictationAccountPanel.vue'

const emit = defineEmits(['onboarding', 'updates'])

const otaPreferences = useTauriPreferences()
const otaAutoCheck = ref(true)

otaPreferences.hydrate().then(() => {
  otaAutoCheck.value = otaPreferences.get(AUTO_CHECK_KEY, true) !== false
})

function saveOtaAutoCheck(enabled) {
  otaAutoCheck.value = enabled
  otaPreferences.set(AUTO_CHECK_KEY, enabled)
}
</script>
