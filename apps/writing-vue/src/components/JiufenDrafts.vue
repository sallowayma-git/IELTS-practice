<template>
  <details v-if="items.length || error" class="jiufen-drafts" open>
    <summary>{{ t('providers.jiufen.jiufen-unsubmitted-drafts') }}</summary>
    <p v-if="error" class="inline-message inline-message-error" role="alert">{{ error }} <button class="btn btn-secondary btn-sm" type="button" @click="refresh">{{ t('history.retry') }}</button></p>
    <ul v-else>
      <li v-for="item in items" :key="item.assetId">
        <router-link :to="{ name: practiceRoute, params: { assetId: item.assetId }, query: { resume: '1' } }">
          {{ t('providers.jiufen.continue') }} {{ item.title }}
        </router-link>
        <span v-if="item.updatedAt"> · {{ formatDate(item.updatedAt) }}</span>
      </li>
    </ul>
  </details>
</template>

<script setup>
import { t, formatUiDate } from '../i18n/index.js'
import { computed, onMounted, ref } from 'vue'
import { isTauri } from '@tauri-apps/api/core'
import { jiufen } from '@/api/jiufen.js'
import { resolveApiErrorMessage } from '@/api/client.js'

const props = defineProps({ channel: { type: String, required: true } })
const items = ref([])
const error = ref('')
const practiceRoute = computed(() => props.channel === 'reading' ? 'PracticeReading' : 'PracticeListening')

async function refresh() {
  if (!isTauri()) return
  error.value = ''
  try {
    items.value = await jiufen.draftAssets(props.channel)
  } catch (failure) {
    error.value = t('providers.jiufen.could-not-load-local-drafts', { p0: (resolveApiErrorMessage(typeof failure === 'string' ? { message: failure } : failure)) })
  }
}

function formatDate(value) {
  const date = new Date(value)
  return Number.isNaN(date.getTime()) ? '' : formatUiDate(date, { dateStyle: 'medium', timeStyle: 'short' })
}

onMounted(refresh)
</script>

<style scoped>
.jiufen-drafts { padding: .75rem 1rem; }
.jiufen-drafts summary { cursor: pointer; }
.jiufen-drafts li { margin-block: .35rem; }
</style>
