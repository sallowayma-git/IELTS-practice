<template>
  <section class="card dictation-panel" aria-labelledby="dictation-heading" data-vocab-dictation>
    <div class="dictation-panel__header">
      <h2 id="dictation-heading">{{ t('vocabulary.local-dictation') }}</h2>
    </div>

    <p v-if="error" class="inline-message inline-message-error" role="alert">{{ error }}</p>
    <p v-if="loading" class="section-meta" role="status">{{ t('vocabulary.loading-dictation-progress') }}</p>
    <button v-else-if="!ready" class="btn btn-secondary" type="button" @click="initialize">{{ t('vocabulary.retry-loading') }}</button>
    <DictationSetup
      v-else-if="setupOpen || !round" :study-lists="studyLists" :active-list-id="activeListId" :requested-list="requestedList"
      :books="books" :mistake-count="mistakeCount" :resumable="resumable" :busy="busy" :start-error="error"
      @configure="error = ''"
      @list-request-consumed="$emit('list-request-consumed', $event)"
      @start="startFromSetup" @resume="setupOpen = false" @discard="discardRound" @open-settings="settingsOpen = true" />
    <DictationStage
      v-else :key="round.sessionId" :round="round" :item-of="itemOf" :library="libraryItems" :player="player"
      :active="active" :suspended="wordListOpen || settingsOpen" :tip="tip"
      @back="leaveStage" @commit="commit" @flush="flush" @loop-tip="onLoopTip" @dismiss-tip="tip = false"
      @open-settings="settingsOpen = true" @toggle-word-list="wordListOpen = !wordListOpen"
      @mark-known="markCurrentKnown" @toggle-favorite="toggleFavorite" @retry-wrong="retryWrong" @next-batch="nextBatch" />

    <DictationWordList
      v-if="wordListOpen && round" :round="round" :item-of="itemOf" :current-id="currentId" :favorites="favorites"
      :known-ids="knownIds" :known-confirmed="knownConfirmed"
      @close="wordListOpen = false" @toggle-favorite="toggleFavorite" @set-known="setKnown"
      @confirmed="rememberKnownConfirmed" @play="word => player.playOnce(word)" />
    <DictationSettingsDialog v-if="settingsOpen" :open="settingsOpen" :mode="settings.mode" @close="settingsOpen = false" />
  </section>
</template>

<script setup>
import { t, formatUiError } from '../../../i18n/index.js'
import { computed, onBeforeUnmount, onMounted, ref, shallowRef, watch } from 'vue'
import { listBooks } from '@/api/vocabulary-books.js'
import {
  listVocabDictationKnownIds, listVocabDictationMistakes, recordVocabDictationAnswer, setVocabDictationKnown
} from '@/api/vocab-dictation-repository.js'
import { readPreferenceStrict, useTauriPreferences } from '@/composables/useTauriPreferences.js'
import { loadCustomVocabLists, VOCAB_CUSTOM_LISTS_KEY } from '@/modules/vocabulary/vocabStudyLists.js'
import { DICTATION_FAVORITES_ID, changeDictationFavorite } from '@/modules/vocabulary/vocabDictationCore.js'
import { ackAnswer, createRound, currentEntry, DICTATION_SNAPSHOT_KEY, failAnswer, hasNextBatch, isFinished, markKnown, restoreRound, selectBatch, serializeRound, summarize } from '../dictation/dictationQueue.js'
import { flushOutbox } from '../dictation/answerOutbox.js'
import { createWordPlayer } from '../dictation/dictationAudio.js'
import { loadPool, restorePoolItems } from '../dictation/dictationPools.js'
import { useDictationSettings } from '../dictation/dictationSettings.js'
import DictationSettingsDialog from '../dictation/DictationSettingsDialog.vue'
import DictationSetup from '../dictation/DictationSetup.vue'
import DictationStage from '../dictation/DictationStage.vue'
import DictationWordList from '../dictation/DictationWordList.vue'

const TIP_SEEN_KEY = 'vocabulary-dictation-loop-tip-seen'
const KNOWN_CONFIRMED_KEY = 'vocabulary-dictation-known-confirmed'
const RETRY_SAVE_MS = 5000

const props = defineProps({
  active: { type: Boolean, default: true },
  items: { type: Array, required: true },
  studyLists: { type: Array, required: true },
  activeListId: { type: String, required: true },
  requestedList: { type: Object, default: null },
  requestedRound: { type: Object, default: null }
})
const emit = defineEmits(['favorites-changed', 'round-request-consumed', 'list-request-consumed'])
const preferences = useTauriPreferences()
const { settings, update, ready: settingsReady } = useDictationSettings()
const player = createWordPlayer(() => settings.value)

const round = shallowRef(null)
const books = ref([])
const favorites = ref([])
const knownIds = ref(new Set())
const mistakeCount = ref(0)
const loading = ref(true)
const ready = ref(false)
const busy = ref(false)
const flushing = ref(false)
const persisting = ref(false)
const error = ref('')
const setupOpen = ref(true)
const wordListOpen = ref(false)
const settingsOpen = ref(false)
const tip = ref(false)
const tipSeen = ref(true)
const knownConfirmed = ref(false)
const focusedItems = shallowRef(new Map())
let alive = true
let writeChain = Promise.resolve()
let writeQueued = false
let snapshotFailed = false
let retryTimer = null
let queuedRequest = null
const rejections = new Map()

const byId = computed(() => new Map(props.items.map(item => [item.id, item])))
const itemOf = id => focusedItems.value.get(id) || byId.value.get(id)
const libraryItems = () => props.items.map(item => itemOf(item.id))
const resumable = computed(() => Boolean(round.value) && (!isFinished(round.value) || hasNextBatch(round.value)))
const currentId = computed(() => (round.value ? currentEntry(round.value)?.itemId || '' : ''))

// Settings may unmount this panel. Block the change only while a write is in flight.
defineExpose({
  hasPendingSaves: computed(() => busy.value || flushing.value || persisting.value),
  flushSnapshot
})

function snapshot() {
  const current = round.value
  if (!resumable.value && !current?.outbox.length) return null
  return serializeRound(current)
}

function schedulePersist() {
  if (writeQueued) return
  writeQueued = true
  persisting.value = true
  writeChain = writeChain.then(async () => {
    writeQueued = false
    try {
      await preferences.setDurable(DICTATION_SNAPSHOT_KEY, snapshot())
      snapshotFailed = false
    } catch (failure) {
      snapshotFailed = true
      if (alive) error.value = formatUiError(failure, 'vocabulary.could-not-save-dictation-progress')
    } finally {
      persisting.value = writeQueued
    }
  })
}

async function flushSnapshot() {
  if (snapshotFailed && !persisting.value) schedulePersist()
  let pending
  do {
    pending = writeChain
    await pending
  } while (pending !== writeChain)
  return !snapshotFailed
}

function commit(next) {
  round.value = next
  schedulePersist()
}

async function flush() {
  if (flushing.value || !round.value?.outbox.length) return
  flushing.value = true
  const { failure } = await flushOutbox({
    read: () => round.value?.outbox[0],
    ack: requestId => commit(ackAnswer(round.value, requestId)),
    send: recordVocabDictationAnswer,
    deadLetter: requestId => commit(failAnswer(round.value, requestId)),
    failures: rejections,
    alive: () => alive
  })
  flushing.value = false
  if (failure && alive) {
    error.value = formatUiError(failure, 'vocabulary.could-not-save-dictation-progress')
    retryTimer = setTimeout(flush, RETRY_SAVE_MS)
  } else if (alive) {
    error.value = ''
  }
}

async function readFlags() {
  const [seen, confirmed] = await Promise.all([
    readPreferenceStrict(TIP_SEEN_KEY, false), readPreferenceStrict(KNOWN_CONFIRMED_KEY, false)
  ])
  tipSeen.value = seen === true
  knownConfirmed.value = confirmed === true
}

async function refreshKnownIds() {
  knownIds.value = new Set(await listVocabDictationKnownIds())
}

async function refreshKnownAndMistakes() {
  const [, mistakes] = await Promise.all([refreshKnownIds(), listVocabDictationMistakes()])
  mistakeCount.value = (mistakes || []).length
}

async function initialize() {
  loading.value = true
  ready.value = false
  error.value = ''
  try {
    const [saved, lists, availableBooks] = await Promise.all([
      readPreferenceStrict(DICTATION_SNAPSHOT_KEY, null), loadCustomVocabLists(), listBooks().catch(() => []),
      readFlags(), refreshKnownAndMistakes(), settingsReady
    ])
    if (!alive) return
    favorites.value = lists.find(list => list.id === DICTATION_FAVORITES_ID)?.members || []
    books.value = availableBooks
    const poolItems = await restorePoolItems(saved?.pool, { items: props.items, favorites: favorites.value })
    if (!alive) return
    focusedItems.value = new Map(poolItems?.map(item => [item.id, item]))
    round.value = restoreRound(saved, poolItems ? focusedItems.value.keys() : byId.value.keys())
    setupOpen.value = true
    ready.value = true
  } catch (failure) {
    error.value = formatUiError(failure, 'vocabulary.could-not-load-dictation-progress')
  } finally {
    loading.value = false
  }
  void flush()
  if (ready.value && props.requestedRound) await startRequestedRound(props.requestedRound)
}

function launch({ itemIds, listId, label, pool, projection, restIds = [], modeOverride = null }) {
  if (!alive) return
  const next = createRound({
    sessionId: crypto.randomUUID(), listId, poolLabel: label, pool, itemIds, restIds, modeOverride, loop: settings.value.wrongWordLoop
  })
  if (!next) throw new Error(t('vocabulary.this-pool-has-no-words-available-for'))
  const carried = round.value
  if (projection) focusedItems.value = projection
  commit({ ...next, outbox: carried?.outbox || [], failed: carried?.failed || [] })
  setupOpen.value = false
}

async function guarded(action) {
  if (!alive || busy.value) return
  busy.value = true
  error.value = ''
  try {
    await action()
  } catch (failure) {
    error.value = formatUiError(failure, 'vocabulary.could-not-save-dictation-progress')
  } finally {
    busy.value = false
  }
  if (queuedRequest) {
    const request = queuedRequest
    queuedRequest = null
    void startRequestedRound(request)
  }
}

function guardedRound(action) {
  return guarded(async () => {
    await refreshKnownIds()
    if (alive) await action()
  })
}

function pickBatch(items) {
  return selectBatch(items, { knownIds: [...knownIds.value], batchSize: settings.value.batchSize, shuffle: settings.value.shuffle })
}

async function launchPool(spec) {
  if (spec.kind === 'favorites') {
    const lists = await loadCustomVocabLists()
    if (!alive) return
    favorites.value = lists.find(list => list.id === DICTATION_FAVORITES_ID)?.members || []
  }
  const pool = await loadPool(spec, { items: props.items, favorites: favorites.value })
  const picked = pickBatch(pool.items)
  launch({
    itemIds: picked.itemIds, restIds: picked.restIds, listId: pool.listId, label: pool.label, pool: spec,
    projection: new Map(pool.items.map(item => [item.id, item]))
  })
}

function startFromSetup({ spec, mode, batchSize }) {
  return guardedRound(async () => {
    await update({ mode, batchSize })
    await launchPool(spec)
  })
}

function nextBatch() {
  const { pool, restIds, listId, poolLabel, modeOverride } = round.value
  return guardedRound(() => {
    const picked = pickBatch(restIds.map(itemOf).filter(Boolean))
    launch({ itemIds: picked.itemIds, restIds: picked.restIds, listId, label: poolLabel, pool, modeOverride })
  })
}

function retryWrong() {
  const previous = round.value
  const wrong = summarize(previous).wrong.map(entry => entry.itemId)
  return guardedRound(() => launch({
    itemIds: wrong.filter(id => !knownIds.value.has(id)), listId: previous.listId, label: t('vocabulary.retry-missed-words'),
    pool: previous.pool, modeOverride: previous.modeOverride
  }))
}

function startRequestedRound(request) {
  if (busy.value) {
    queuedRequest = request
    return
  }
  return guardedRound(() => {
    const selection = new Map(request.items?.map(item => [item.id, item]))
    const itemIds = request.itemIds.filter(id => (selection.has(id) || byId.value.has(id))
      && (request.includeKnown || !knownIds.value.has(id)))
    emit('round-request-consumed', request)
    launch({
      itemIds, listId: request.listId ?? null, label: request.title,
      pool: request.items ? { kind: 'scoped', listIds: [request.listId || 'all'] } : { kind: 'retry', listIds: [] },
      modeOverride: request.mode || null, projection: selection
    })
  })
}

function discardRound() {
  commit(round.value ? { ...round.value, queue: [], restIds: [], index: 0 } : null)
}

function leaveStage() {
  setupOpen.value = true
  wordListOpen.value = false
}

function onLoopTip() {
  if (tipSeen.value) return
  tipSeen.value = true
  tip.value = true
  void preferences.setDurable(TIP_SEEN_KEY, true).catch(() => {})
}

function rememberKnownConfirmed() {
  knownConfirmed.value = true
  void preferences.setDurable(KNOWN_CONFIRMED_KEY, true).catch(() => {})
}

async function setKnown(itemId, known) {
  if (!itemId) return
  await guarded(async () => {
    await setVocabDictationKnown([itemId], known)
    const next = new Set(knownIds.value)
    if (known) next.add(itemId)
    else next.delete(itemId)
    knownIds.value = next
    if (known && round.value) commit(markKnown(round.value, itemId))
    await refreshKnownAndMistakes()
  })
}

function markCurrentKnown(itemId) {
  if (!itemId || knownIds.value.has(itemId)) return
  if (!knownConfirmed.value) {
    if (!window.confirm(t('dictation.known-confirm'))) return
    rememberKnownConfirmed()
  }
  return setKnown(itemId, true)
}

function toggleFavorite(itemId) {
  if (!itemId) return
  return guarded(async () => {
    const lists = await loadCustomVocabLists()
    if (!alive) return
    const members = lists.find(list => list.id === DICTATION_FAVORITES_ID)?.members || []
    const updated = changeDictationFavorite(lists, itemId, !members.includes(itemId))
    await preferences.setDurable(VOCAB_CUSTOM_LISTS_KEY, updated)
    favorites.value = updated.find(list => list.id === DICTATION_FAVORITES_ID).members
    emit('favorites-changed', updated)
  })
}

watch(() => props.requestedRound, (request) => {
  if (request && ready.value) void startRequestedRound(request)
})

onMounted(initialize)
onBeforeUnmount(() => {
  alive = false
  clearTimeout(retryTimer)
  player.stop()
})
</script>

<style scoped>
.dictation-panel { position: relative; display: grid; gap: var(--anth-space-4); width: min(100%, 52rem); margin-inline: auto; }
.dictation-panel :is(h2, h3, p) { margin: 0; }
.dictation-panel__header { display: flex; flex-wrap: wrap; align-items: center; gap: var(--anth-space-2); }
</style>
