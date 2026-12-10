<template>
  <button class="btn btn-secondary" type="button" :disabled="Boolean(busy)" @click="open">{{ t('providers.idictation.open-reading-favourites') }}</button>
  <dialog ref="dialog" class="reader-collections" aria-labelledby="reader-collections-title">
    <header>
      <h2 id="reader-collections-title">{{ t('providers.idictation.idictation-reading-favourites') }}</h2>
      <button class="btn btn-ghost" type="button" :aria-label="t('providers.idictation.close-reading-favourites')" @click="dialog.close()">×</button>
    </header>
    <label>{{ t('providers.idictation.favourite-type') }}
      <select v-model="kind" class="select" :disabled="Boolean(busy)" @change="load(1)">
        <option value="all">{{ t('providers.idictation.all') }}</option>
        <option value="bookmark">{{ t('providers.idictation.bookmarks') }}</option>
        <option value="highlight">{{ t('providers.idictation.highlights') }}</option>
        <option value="note">{{ t('providers.idictation.notes') }}</option>
      </select>
    </label>
    <p v-if="busy" role="status">{{ busy }}</p>
    <p v-if="error" role="alert">{{ error }}</p>
    <button v-if="error && !result" class="btn btn-secondary" type="button" :disabled="Boolean(busy)" @click="load(1)">{{ t('providers.idictation.retry') }}</button>
    <p v-if="result && !result.items.length" role="status">{{ t('providers.idictation.there-are-no-reading-favourites-of-this') }}</p>
    <div v-if="result?.items.length" class="list">
      <article v-for="entry in result.items" :key="entry.key" class="list-row reader-collections__entry">
        <div>
          <strong>{{ entry.title || t('providers.idictation.saved-reading-sentence') }}</strong>
          <p>{{ entry.text || t('providers.idictation.the-original-passage-is-unavailable') }}</p>
          <p v-if="entry.translation" class="section-meta">{{ entry.translation }}</p>
        </div>
        <button class="btn btn-secondary btn-sm" type="button" :disabled="Boolean(busy) || !entry.available" @click="show(entry.key)">
          {{ entry.available ? t('providers.idictation.find-in-passage') : t('providers.idictation.passage-unavailable') }}
        </button>
      </article>
    </div>
    <nav v-if="result && (result.page > 1 || result.total > result.pageSize)" :aria-label="t('providers.idictation.reading-favourites-pagination')">
      <button class="btn btn-secondary btn-sm" type="button" :disabled="Boolean(busy) || result.page <= 1" @click="load(result.page - 1)">{{ t('providers.idictation.previous') }}</button>
      <span>{{ t('providers.idictation.page') }} {{ result.page }} {{ t('providers.idictation.in-favourites') }}</span>
      <button class="btn btn-secondary btn-sm" type="button" :disabled="Boolean(busy) || result.page * result.pageSize >= result.total" @click="load(result.page + 1)">{{ t('providers.idictation.next') }}</button>
    </nav>
  </dialog>
</template>

<script setup>
import { t } from '../../apps/writing-vue/src/i18n/index.js'
import { onBeforeUnmount, ref } from 'vue'
import { useRouter } from 'vue-router'
import { idictation } from '@/api/idictation.js'

const router = useRouter()
const dialog = ref(null)
const kind = ref('all')
const result = ref(null)
const error = ref('')
const busy = ref('')
let active = true

async function run(message, action) {
  if (busy.value) return
  busy.value = message
  error.value = ''
  try { await action() }
  catch (failure) { if (active) error.value = failure?.message || String(failure) }
  finally { if (active) busy.value = '' }
}

function load(page) {
  result.value = null
  return run(t('providers.idictation.loading-favourites'), async () => {
    const response = await idictation.readerCollections(kind.value, page)
    if (active) result.value = response
  })
}

function open() {
  dialog.value.showModal()
  return load(1)
}

function show(key) {
  return run(t('providers.idictation.checking-the-passage-version'), async () => {
    const { assetId, sentenceId } = await idictation.openReaderCollection(key)
    if (!active || !dialog.value?.open) return
    await router.push({ name: 'PracticeReading', params: { assetId }, query: { sentenceId } })
  })
}

onBeforeUnmount(() => { active = false })
</script>

<style scoped>
.reader-collections {
  width: min(44rem, 90vw);
  max-height: 82vh;
  margin: auto;
  padding: 1.25rem;
  border: 1px solid var(--anth-rule);
  border-radius: var(--anth-radius-card);
  background: var(--anth-surface);
  color: var(--anth-ink);
}
.reader-collections::backdrop { background: var(--anth-scrim); }
.reader-collections header, .reader-collections nav { display: flex; align-items: center; gap: .6rem; }
.reader-collections header { justify-content: space-between; }
.reader-collections__entry p { margin: .3rem 0; overflow-wrap: anywhere; }
</style>
