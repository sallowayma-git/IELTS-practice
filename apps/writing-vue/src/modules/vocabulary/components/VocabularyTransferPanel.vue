<template>
  <section class="vtransfer" aria-labelledby="vtransfer-title" @keydown.esc="handleEscape">
    <header class="vtransfer__head">
      <h2 id="vtransfer-title" ref="titleEl" tabindex="-1">{{ modeTitle }}</h2>
      <button class="btn btn-secondary" type="button" :disabled="Boolean(lib.mutating)" @click="emit('close')">{{ t('vocabulary.back-to-settings') }}</button>
    </header>

    <section class="card vtransfer__tools" :aria-label="modeTitle">
      <template v-if="mode === 'import'">
        <button v-if="!lanHides('idictation')" class="btn btn-secondary" type="button" :disabled="lib.mutating" @click="lib.importMistakes">
          {{ lib.mutating === 'mistakes' ? t('vocabulary.importing-missed-words') : t('vocabulary.import-idictation-mistakes') }}
        </button>
        <label class="btn btn-secondary file-import" :class="{ 'is-disabled': !lib.canPickImport }">
          <input class="sr-only" type="file" accept=".json,.csv,.txt,.tsv,.xlsx,application/json,text/plain,text/csv"
            :aria-label="t('vocabulary.import-vocabulary-file')" :disabled="!lib.canPickImport" @change="lib.importFile">
          {{ t('vocabulary.import-vocabulary-file') }}
        </label>
        <label v-if="!lanHides('vocab-restore')" class="btn btn-secondary file-import" :class="{ 'is-disabled': Boolean(lib.mutating || lib.loading) }">
          <input class="sr-only" type="file" accept=".json,application/json" :aria-label="t('vocabulary.restore-learning-progress')"
            :disabled="Boolean(lib.mutating || lib.loading)" @change="lib.prepareProgressRestore">
          {{ t('vocabulary.restore-learning-progress') }}
        </label>
      </template>
      <template v-else>
        <button class="btn btn-secondary" type="button" :disabled="blocked || !lib.canExportProgress"
          :title="lib.canExportProgress ? undefined : t('vocabulary.choose-a-local-list-with-words')" @click="lib.exportProgress">{{ t('vocabulary.export-learning-progress') }}</button>
        <button class="btn btn-secondary" type="button" :disabled="blocked || !lib.scopedItems.length" @click="lib.exportWordList">{{ t('vocabulary.share-this-list') }}</button>
        <button class="btn btn-secondary" type="button" :disabled="blocked || !lib.rows.length" @click="lib.exportWords">{{ t('vocabulary.export-filtered-results') }}</button>
      </template>
    </section>

    <p v-if="lib.actionError" class="inline-message inline-message-error" role="alert">{{ lib.actionError }}</p>
    <p v-if="lib.notice" class="inline-message inline-message-success" role="status">{{ lib.notice }}</p>

    <template v-if="mode === 'import'">
      <details class="card vtransfer__manual">
        <summary>{{ t('vocabulary.create-a-custom-word-list') }}</summary>
        <form class="vtransfer__form" @submit.prevent="lib.createList">
          <label>{{ t('vocabulary.word-list-name') }}<input v-model.trim="lib.listName" class="input" required maxlength="40" autocomplete="off"></label>
          <button class="btn btn-primary" type="submit" :disabled="Boolean(lib.mutating || lib.loading)">{{ t('vocabulary.create-list') }}</button>
        </form>
      </details>

      <details class="card vtransfer__manual">
        <summary>{{ t('vocabulary.add-a-word-manually') }}</summary>
        <form class="vtransfer__form" @submit.prevent="lib.addWord">
          <label>{{ t('vocabulary.word') }}<input v-model.trim="lib.manualTerm" class="input" required maxlength="120" autocomplete="off"></label>
          <label>{{ t('vocabulary.definition') }}<input v-model.trim="lib.manualMeaning" class="input" maxlength="800" autocomplete="off"></label>
          <button class="btn btn-primary" type="submit" :disabled="Boolean(lib.mutating || lib.loading)">{{ lib.mutating === 'manual' ? t('vocabulary.saving') : t('vocabulary.add') }}</button>
        </form>
      </details>

      <details class="card vtransfer__manual">
        <summary>{{ t('vocabulary.paste-wordlist') }}</summary>
        <form class="vtransfer__form" @submit.prevent="lib.stagePastedWords">
          <label>{{ t('vocabulary.paste-wordlist-help') }}
            <textarea v-model="lib.pastedWords" class="input" rows="5" required />
          </label>
          <button class="btn btn-secondary" type="submit" :disabled="!lib.canPickImport">{{ t('vocabulary.preview-pasted-words') }}</button>
        </form>
      </details>
    </template>

    <section class="card vtransfer__list" :aria-label="t('vocabulary.word-lists')">
      <p class="section-meta">{{ mode === 'export' ? t('vocabulary.choose-a-list-to-export-progress-from') : t('vocabulary.choose-the-destination-list-for-imports-and') }}</p>
      <h3>{{ lib.scopeTitle }} <span class="section-meta">{{ lib.scopedItems.length }} {{ t('vocabulary.words-2') }}</span></h3>
      <VocabularyScopeSelect :lib="lib" @choose="lib.chooseScope" @unit="lib.chooseUnit" />
      <p v-if="lib.loading" class="section-meta" role="status">{{ t('vocabulary.loading-word-list') }}</p>
      <div v-else-if="lib.loadError" role="alert">
        <p class="inline-message inline-message-error">{{ lib.loadError }}</p>
        <button class="btn btn-secondary" type="button" @click="lib.load">{{ t('vocabulary.retry') }}</button>
      </div>
    </section>

    <dialog ref="importDialog" class="card remove-dialog" aria-labelledby="vocab-import-title" @close="lib.pendingImport = null"
      @cancel="lib.mutating === 'apply-file' && $event.preventDefault()">
      <h3 id="vocab-import-title">{{ t('vocabulary.import-word-list') }}</h3>
      <p>{{ t('vocabulary.import-to') }}{{ lib.pendingImport?.title }}」</p>
      <p>{{ t('vocabulary.new-2') }} {{ lib.importCounts.added }} {{ t('vocabulary.updated') }} {{ lib.importCounts.updated }} {{ t('vocabulary.unchanged') }} {{ lib.importCounts.unchanged }} {{ t('vocabulary.entries') }}</p>
      <p v-if="lib.importError" class="inline-message inline-message-error" role="alert">{{ lib.importError }}</p>
      <div class="vtransfer__tools-row">
        <button class="btn btn-secondary" type="button" :disabled="Boolean(lib.mutating)" @click="importDialog?.close()">{{ t('vocabulary.cancel') }}</button>
        <button class="btn btn-primary" type="button" :disabled="Boolean(lib.mutating)" @click="lib.applyVocabularyImport">{{ t('vocabulary.confirm-import') }}</button>
      </div>
    </dialog>

    <dialog ref="progressDialog" class="card remove-dialog" aria-labelledby="vocab-restore-title" @cancel="lib.cancelProgressRestore">
      <h3 id="vocab-restore-title">{{ t('vocabulary.restore-learning-progress') }}</h3>
      <p>{{ t('vocabulary.restore') }}{{ lib.progressTitle }}{{ t('vocabulary.from-backup-including') }} {{ lib.progressWordCount }} {{ t('vocabulary.words-and-the-study-plan') }}</p>
      <p v-if="lib.progressDuplicateCount">{{ t('vocabulary.merge-progress-duplicates', { count: lib.progressDuplicateCount }) }}</p>
      <p>{{ t('vocabulary.words-included-in-the-backup-will-use') }}</p>
      <div class="vtransfer__tools-row">
        <button class="btn btn-secondary" type="button" @click="lib.cancelProgressRestore">{{ t('vocabulary.cancel') }}</button>
        <button class="btn btn-primary" type="button" @click="lib.applyProgressRestore">{{ t('vocabulary.confirm-restore') }}</button>
      </div>
    </dialog>
  </section>
</template>

<script setup>
import { lanHides } from '@/utils/lan-mode.js'
import { computed, onMounted, reactive, ref } from 'vue'
import { t } from '../../../i18n/index.js'
import { useVocabularyLibrary } from '../useVocabularyLibrary.js'
import { useDeviceSyncRefresh } from '@/composables/useDeviceSyncRefresh.js'
import VocabularyScopeSelect from './VocabularyScopeSelect.vue'

const props = defineProps({
  mode: { type: String, required: true },
  initialListId: { type: String, default: 'all' },
  masteryCount: { type: Number, default: 4 },
  initialImportFile: { type: File, default: null }
})
const emit = defineEmits(['close', 'changed', 'restored'])
defineExpose({ isMutating: () => Boolean(library.mutating.value) })
const library = useVocabularyLibrary({
  initialListId: props.initialListId, masteryCount: props.masteryCount,
  onChanged: () => emit('changed'), onRestored: listId => emit('restored', listId)
})
const lib = reactive(library)
useDeviceSyncRefresh(() => library.load({ silent: true }), { busy: () => library.busy.value })
const { importDialog, progressDialog } = library
const titleEl = ref(null)
const modeTitle = computed(() => props.mode === 'import' ? t('vocabulary.import-word-list') : t('vocabulary.export-progress'))
const blocked = computed(() => lib.loading || Boolean(lib.loadError || lib.mutating))

function handleEscape(event) {
  if (event.defaultPrevented || event.target.closest('dialog[open]') || lib.mutating) return
  event.preventDefault()
  emit('close')
}

onMounted(async () => {
  titleEl.value?.focus()
  await lib.start()
  if (props.initialImportFile) await lib.stagePickedFile(props.initialImportFile)
})
</script>

<style scoped>
.vtransfer { display: grid; gap: var(--anth-space-4); }
.vtransfer__head, .vtransfer__tools, .vtransfer__tools-row { display: flex; align-items: center; flex-wrap: wrap; gap: var(--anth-space-2); }
.vtransfer__head { justify-content: space-between; }
.vtransfer__head h2, .vtransfer__list h3 { margin: 0; }
.vtransfer__tools, .vtransfer__manual, .vtransfer__list { padding: var(--anth-space-4); }
.vtransfer__list { display: grid; gap: var(--anth-space-3); }
.vtransfer__list .section-meta { margin-inline-start: .35rem; font-weight: normal; }
.vtransfer__manual summary { cursor: pointer; font-weight: 600; }
.vtransfer__form { display: flex; flex-wrap: wrap; align-items: end; gap: var(--anth-space-2); margin-block-start: var(--anth-space-3); }
.vtransfer__form label { display: grid; gap: .25rem; flex: 1 1 10rem; }
.file-import { cursor: pointer; }
.file-import:focus-within { outline: 2px solid var(--anth-accent); outline-offset: 2px; }
.file-import.is-disabled { opacity: .5; cursor: default; }
.remove-dialog { max-width: min(28rem, calc(100vw - 2rem)); }
.remove-dialog::backdrop { background: #1f1d1a70; }
</style>
