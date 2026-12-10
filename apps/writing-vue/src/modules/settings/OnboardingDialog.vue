<template>
  <div ref="root" class="dialog-overlay" role="dialog" aria-modal="true" aria-labelledby="onboarding-title" v-on="scrim">
    <div class="dialog dialog-sm onboarding-dialog">
      <p class="settings-detail-eyebrow">{{ t('settings.quick-guide') }} {{ step + 1 }} / {{ STEPS.length }}</p>
      <h3 id="onboarding-title">{{ STEPS[step].title }}</h3>
      <p>{{ STEPS[step].body }}</p>
      <div class="dialog-actions">
        <button class="btn btn-secondary" type="button" :disabled="step === 0" @click="step -= 1">{{ t('settings.back') }}</button>
        <button class="btn btn-primary" type="button" @click="advance">
          {{ step === STEPS.length - 1 ? t('settings.done') : t('settings.next') }}
        </button>
      </div>
    </div>
  </div>
</template>

<script setup>
import { t } from '@/i18n/index.js'
import { ref } from 'vue'
import { useDialogFocus } from './useDialogFocus.js'
import { useScrimDismiss } from './useScrimDismiss.js'
import { useEscapeClose } from './useEscapeClose.js'

const emit = defineEmits(['close'])
const root = ref(null)
const scrim = useScrimDismiss(() => emit('close'))
useDialogFocus(root)
useEscapeClose(() => emit('close'))

const STEPS = [
  { title: t('settings.choose-a-practice'), body: t('settings.start-in-the-reading-or-writing-bank') },
  { title: t('settings.configure-ai'), body: t('settings.add-your-provider-key-in-api-configuration') },
  { title: t('settings.view-your-results'), body: t('settings.after-submitting-open-history-to-see-scores') }
]
const step = ref(0)

function advance() {
  if (step.value < STEPS.length - 1) step.value += 1
  else emit('close')
}
</script>
