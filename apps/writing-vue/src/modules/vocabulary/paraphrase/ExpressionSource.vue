<script setup>
import { ref } from 'vue'
import { t } from '@/i18n/index.js'
import { useModal } from '@/composables/useModal.js'
import { expressionTitle } from './labels.js'

defineProps({ detail: { type: Object, required: true } })
const emit = defineEmits(['close'])
const root = ref(null)
const { scrim } = useModal({ root, close: () => emit('close'), escape: true })
</script>

<template>
  <div ref="root" class="dialog-overlay" role="dialog" aria-modal="true" :aria-label="t('expressions.origin')" v-on="scrim">
    <div class="dialog dialog-lg">
      <header class="dialog-header">
        <h3>{{ detail.row.from }} → {{ detail.row.to }}</h3>
        <button class="btn btn-secondary btn-sm" type="button" data-autofocus @click="emit('close')">{{ t('common.close') }}</button>
      </header>
      <div class="dialog-body">
        <p class="section-meta">{{ expressionTitle(detail.row) }}</p>
        <p>{{ detail.unavailable ? t('expressions.cannot-read-question') : detail.stem }}</p>
        <p>{{ detail.passage }}</p>
        <b>{{ detail.row.why }}</b>
        <p>{{ detail.question?.answer }} {{ detail.question?.explanation || detail.explanation }}</p>
        <details v-if="detail.row.detail?.other">
          <summary>{{ t('expressions.other-origin') }} · {{ detail.row.detail.other.title }}</summary>
          <p>{{ detail.row.detail.other.passage }}</p>
          <p>{{ detail.row.detail.other.gist }}</p>
          <p>{{ detail.row.detail.other.logic }}</p>
        </details>
        <RouterLink v-if="detail.row.id" class="btn btn-link" :to="{ name: 'ReadingRecall', params: { assetId: detail.row.sourceId }, query: { question: detail.row.id } }">{{ t('expressions.open-question') }} →</RouterLink>
      </div>
    </div>
  </div>
</template>

<style scoped>
.dialog-body { padding-bottom: var(--anth-space-5); line-height: 1.6; overflow-wrap: anywhere; }
</style>
