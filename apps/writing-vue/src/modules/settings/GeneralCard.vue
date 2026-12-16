<template>
  <section id="settings-general" class="card settings-card system-management-panel" aria-labelledby="settings-general-title">
    <div class="panel-header">
      <div class="settings-card__head">
        <h2 id="settings-general-title">{{ t('settings.general') }}</h2>
        <p class="field-help">{{ t('settings.question-bank-accounts-and-onboarding') }}</p>
      </div>
    </div>
    <JiufenAccountPanel />
    <IdictationAccountPanel />
    <LanAccessCard />
    <DeviceSyncCard />
    <div class="setting-row">
      <div class="setting-row__copy">
        <strong>{{ t('settings.getting-started') }}</strong>
        <span>{{ t('settings.review-the-quick-guide') }}</span>
      </div>
      <div class="setting-row__control">
        <button class="btn btn-secondary" id="show-onboarding-btn" type="button" @click="emit('onboarding')">{{ t('settings.show-guide') }}</button>
      </div>
    </div>
  </section>
</template>

<script setup>
import { t } from '@/i18n/index.js'
import LanAccessCard from './LanAccessCard.vue'
import DeviceSyncCard from './DeviceSyncCard.vue'
import JiufenAccountPanel from '../../../../../plug/jiufen/JiufenAccountPanel.vue'
import IdictationAccountPanel from '../../../../../plug/idictation/IdictationAccountPanel.vue'

const emit = defineEmits(['onboarding'])
</script>
