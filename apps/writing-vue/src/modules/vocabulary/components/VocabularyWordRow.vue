<template>
  <article class="vrow" data-vocab-row>
    <div class="vrow__main">
      <label v-if="lib.picking" class="vrow__pick">
        <input type="checkbox" :checked="lib.picked.has(item.id)" :aria-label="t('vocabulary.pick-term', { term: item.term })"
          @change="lib.togglePicked(item.id, $event.target.checked)">
      </label>
      <button class="vrow__toggle" type="button" :aria-expanded="open" :aria-controls="detailsId" @click="toggle">
        <span class="vrow__term" data-vocab-term>{{ item.term }}</span>
        <span v-if="item.phonetic" class="vrow__phonetic">{{ item.phonetic }}</span>
        <span v-if="item.definition && !open" class="vrow__summary">{{ item.definition }}</span>
        <span class="sr-only">{{ open ? t('vocabulary.hide-details') : t('vocabulary.show-details') }}</span>
      </button>
      <WordPronunciation :term="item.term" />
      <MemoryBin class="vrow__bin" :review="item.review" />
      <span class="vrow__curve"><MemoryCurve v-if="item.review" :review="item.review" compact :now="lib.now" /></span>
      <dl class="vrow__facts">
        <div><dt>{{ t('vocabulary.next-review') }}</dt><dd>{{ item.review ? dueText(item.review, lib.now) : '—' }}</dd></div>
        <div><dt>{{ t('vocabulary.forgotten') }}</dt><dd>{{ item.review?.lapses ?? 0 }}</dd></div>
        <div><dt>{{ t('vocabulary.misspellings') }}</dt><dd>{{ lib.misspellings(item) }}</dd></div>
      </dl>
    </div>

    <div v-if="open" :id="detailsId" class="vrow__more">
      <ExpressionLookup :term="item.term" />
      <p v-if="item.definition" class="vrow__definition">{{ item.definition }}</p>
      <p v-if="item.example" class="section-meta" lang="en">{{ item.example }}</p>
      <p v-if="note" class="section-meta">{{ note }}</p>
      <p v-else-if="source" class="section-meta">{{ t('vocabulary.source') }} {{ source }}</p>
      <div class="vrow__memory">
        <MemoryCurve v-if="item.review" :review="item.review" :now="lib.now" />
        <section class="vrow__history" :aria-label="t('vocabulary.review-history')">
          <h4>{{ t('vocabulary.review-history') }}</h4>
          <p v-if="historyFailed" class="section-meta">{{ t('vocabulary.could-not-load-answer-history') }}</p>
          <p v-else-if="!history.length" class="section-meta">{{ t('vocabulary.no-answers-recorded-yet') }}</p>
          <ol v-else>
            <li v-for="record in history" :key="record.id">
              <span class="vrow__when">{{ relativeTime(record.answeredAt) }}</span>
              {{ gradeLabel(record.recognition) }} → {{ gradeLabel(record.grade) }}
              <template v-if="spellingDetail(record)"> · {{ spellingDetail(record) }}</template>
            </li>
          </ol>
        </section>
      </div>
      <div class="vrow__actions">
        <label class="vrow__importance">{{ t('vocabulary.importance') }}
          <select class="input vrow__level" :value="lib.bookImportance(item)" :disabled="Boolean(lib.mutating)"
            :aria-label="t('vocabulary.term-importance', { term: item.term })"
            @change="lib.saveLearningValue(item, 'importance', Number($event.target.value), $event.target)">
            <option v-for="level in [0, 1, 2, 3]" :key="level" :value="level">{{ level }}</option>
          </select>
        </label>
        <button v-for="flag in ['pronunciationRisk', 'spellingRisk']" :key="flag" class="btn btn-ghost btn-sm" type="button"
          :disabled="Boolean(lib.mutating)" :aria-pressed="Boolean(item[flag])"
          @click="lib.saveLearningValue(item, flag, !item[flag])">{{ t(flag === 'pronunciationRisk' ? 'vocabulary.pronunciation-risk' : 'vocabulary.spelling-risk') }}</button>
        <button class="btn btn-ghost btn-sm" type="button" :disabled="Boolean(lib.mutating)"
          :aria-pressed="lib.dictationFavorites.has(item.id)" :aria-label="t('vocabulary.save-for-dictation') + item.term"
          @click="lib.toggleDictationFavorite(item)">{{ lib.dictationFavorites.has(item.id) ? t('vocabulary.saved-for-dictation') : t('vocabulary.save-for-dictation-2') }}</button>
        <button v-if="lib.canEditWordDetails" class="btn btn-ghost btn-sm" type="button" :disabled="Boolean(lib.mutating)"
          :aria-label="t('vocabulary.edit') + item.term" @click="lib.openWordEditor(item)">{{ t('vocabulary.edit-2') }}</button>
        <select v-if="addable.length" class="input vrow__assign" :aria-label="t('vocabulary.add-2') + item.term + t('vocabulary.to-word-list')"
          :disabled="Boolean(lib.mutating)" @change="assign">
          <option value="">{{ t('vocabulary.add-to-list') }}</option>
          <option v-for="list in addable" :key="list.id" :value="list.id">{{ dictationListTitle(list) }}</option>
        </select>
        <button v-if="lib.canDelete" class="btn btn-ghost btn-sm" type="button" :disabled="Boolean(lib.mutating)"
          :aria-label="t('vocabulary.remove') + item.term" @click="lib.askRemove(item)">{{ t('vocabulary.remove-2') }}</button>
      </div>
    </div>
  </article>
</template>

<script setup>
import { computed, ref } from 'vue'
import { t } from '../../../i18n/index.js'
import { listVocabAnswers } from '@/api/enrichment-repository.js'
import MemoryCurve from '../../memory/MemoryCurve.vue'
import MemoryBin from '../../memory/MemoryBin.vue'
import { dueText } from '../../memory/memoryBins.js'
import WordPronunciation from './WordPronunciation.vue'
import ExpressionLookup from './ExpressionLookup.vue'
import { gradeLabel, relativeTime, spellingDetail } from '../vocabAnswerHistory.js'
import { dictationListTitle } from '../vocabDictationCore.js'
import { vocabNoteFor } from '../vocabNotes.js'

const props = defineProps({
  item: { type: Object, required: true },
  lib: { type: Object, required: true }
})
const open = ref(false)
const history = ref([])
const historyFailed = ref(false)
const detailsId = computed(() => `vrow-${props.item.id}`)
const note = computed(() => vocabNoteFor(props.lib.notes, props.lib.dataId, props.item.id))
const source = computed(() => props.lib.wordSource(props.item))
const addable = computed(() => props.lib.namedLists.filter(list => !list.members.includes(props.item.id)))

async function toggle() {
  open.value = !open.value
  if (!open.value) return
  try {
    history.value = await listVocabAnswers(props.item.id, 10)
    historyFailed.value = false
  } catch {
    historyFailed.value = true
  }
}

function assign(event) {
  const listId = event.target.value
  event.target.value = ''
  void props.lib.assignWord(props.item, listId)
}
</script>

<style scoped>
/* Positioned, so the screen-reader text of a row stays inside the scrolling list. */
.vrow { position: relative; display: grid; gap: var(--anth-space-3); padding: var(--anth-space-3) var(--anth-space-4); border: 1px solid var(--anth-rule); border-radius: var(--anth-radius-card); background: var(--anth-surface-raised); }
.vrow__main { display: grid; grid-template-columns: auto minmax(0, 1fr) auto 4.5rem 5rem auto; align-items: center; gap: var(--anth-space-3); }
.vrow__main:not(:has(.vrow__pick)) { grid-template-columns: minmax(0, 1fr) auto 4.5rem 5rem auto; }
.vrow__bin { justify-self: center; }
.vrow__toggle { display: grid; gap: 2px; min-width: 0; padding: 0; border: 0; background: none; color: inherit; font: inherit; text-align: start; cursor: pointer; }
.vrow__toggle:focus-visible { outline: 2px solid var(--anth-accent); outline-offset: 2px; border-radius: 4px; }
.vrow__term { font-family: var(--anth-font-serif); font-size: var(--anth-text-body-lg-size); font-weight: var(--anth-weight-semibold); overflow-wrap: anywhere; }
.vrow__phonetic, .vrow__summary { color: var(--anth-ink-muted); font-size: var(--anth-text-small-size); }
.vrow__summary { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.vrow__facts { display: flex; gap: var(--anth-space-4); margin: 0; }
.vrow__facts div { display: grid; justify-items: center; min-width: 3.2rem; }
.vrow__facts div:first-child { min-width: 5.5rem; }
.vrow__facts dt { color: var(--anth-ink-muted); font-size: var(--anth-text-small-size); }
.vrow__facts dd { margin: 0; font-variant-numeric: tabular-nums; }
.vrow__more { display: grid; gap: var(--anth-space-3); padding-top: var(--anth-space-3); border-top: 1px solid var(--anth-rule); }
.vrow__more p, .vrow__history h4 { margin: 0; }
.vrow__definition { overflow-wrap: anywhere; }
.vrow__memory { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 18rem), 1fr)); gap: var(--anth-space-4); align-items: start; }
.vrow__history ol { display: grid; gap: var(--anth-space-1); margin: 0; padding: 0; list-style: none; }
.vrow__when { color: var(--anth-ink-muted); margin-inline-end: .25rem; }
.vrow__actions { display: flex; flex-wrap: wrap; align-items: center; gap: var(--anth-space-2); }
.vrow__importance { display: inline-flex; align-items: center; gap: var(--anth-space-2); font-size: var(--anth-text-small-size); }
.vrow__level { width: 4rem; }
.vrow__assign { width: auto; max-width: 12rem; min-height: 2rem; font-size: var(--anth-text-small-size); }
@media (max-width: 640px) {
  .vrow__main, .vrow__main:not(:has(.vrow__pick)) { grid-template-columns: minmax(0, 1fr) auto; }
  .vrow__toggle { grid-column: 1 / -1; }
  .vrow__facts { grid-column: 1 / -1; justify-content: space-between; }
}
</style>
