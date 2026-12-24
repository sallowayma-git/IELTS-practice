<template>
  <section class="notebook-page" data-notebook>
    <header class="page-header notebook-header">
      <div class="page-header-top">
        <div class="notebook-header__copy">
          <p class="page-header-kicker">{{ t('notebook.notebook') }}</p>
          <h1 class="heading-serif">{{ t('notebook.notebook-2') }}</h1>
        </div>
        <div class="page-header-actions">
          <button class="btn notebook-btn-tidy" type="button" :disabled="tidying || loading" data-notebook-tidy data-tour="notebook-tidy"@click="tidyToday">
            {{ tidying ? t('notebook.preparing') : t('notebook.generate-today-s-entry') }}
          </button>
        </div>
      </div>
      <p class="page-header-desc">{{ t('notebook.after-practice-each-daily-entry-summarises-what') }}</p>
    </header>

    <p v-if="notice" class="inline-message inline-message-success" role="status">{{ notice }}</p>
    <p v-if="actionError" class="inline-message inline-message-error" role="alert">{{ actionError }}</p>
    <p v-if="loading" class="section-meta" role="status" aria-live="polite">{{ t('notebook.opening-notebook') }}</p>

    <template v-else>
      <div v-if="loadError" class="inline-message inline-message-error" role="alert">
        <p>{{ loadError }}</p>
        <button class="btn btn-text btn-sm" type="button" @click="load">{{ t('notebook.try-again') }}</button>
      </div>

      <MascotState
        v-else-if="!entries.length && !weeks.length"
        kind="empty"
        class="notebook-empty"
        :title="t('notebook.no-notebook-entries-yet')"
        :desc="t('notebook.practice-entry-empty-help')"
      >
        <router-link class="btn btn-secondary btn-sm empty-state-action" to="/">{{ t('notebook.start-a-reading-practice') }}</router-link>
      </MascotState>

      <template v-else>
        <section v-if="weeks.length" class="notebook-section-block" data-tour="notebook-weekly">
          <div class="notebook-month-nav">
            <h2 class="notebook-block-title heading-serif">{{ t('notebook.weekly-review') }}</h2>
            <nav :aria-label="t('notebook.week-month')">
              <button type="button" :aria-label="t('notebook.previous-month')" @click="changeMonth(-1)"><DoodleIcon name="left" tone="sky" /></button>
              <span data-notebook-month>{{ monthLabel }}</span>
              <button type="button" :aria-label="t('notebook.next-month')" @click="changeMonth(1)"><DoodleIcon name="right" /></button>
            </nav>
          </div>
          <div class="notebook-shelf">
            <template v-for="(slot, index) in monthlySlots" :key="slot.day">
              <button
                v-if="slot.week"
                type="button"
                class="notebook-week-card"
                :class="[`notebook-fill--${weekFill(index)}`, 'notebook-week-card--dense']"
                :style="weekCardStyle(index)"
                :data-notebook-week="slot.week.window"
                :data-week-state="slot.week.state"
                @click="openWeek(weeks.indexOf(slot.week))"
              >
                <Doodle class="notebook-week-card__doodle" :name="weekDoodle(slot.week)" :size="40" />
                <div class="notebook-week-card__numeral">
                  <span class="notebook-week-card__num">{{ weekNumeral(slot.week) }}</span>
                  <span class="notebook-kicker">{{ weekRange(slot.week) }}</span>
                </div>
                <p v-if="slot.week.title" class="notebook-week-card__title">{{ slot.week.title }}</p>
                <p v-if="slot.week.firstSentence" class="notebook-week-card__excerpt">{{ slot.week.firstSentence }}</p>
                <ul v-if="slot.week.points.length" class="notebook-week-card__points">
                  <li v-for="(point, pointIndex) in slot.week.points" :key="pointIndex">{{ point }}</li>
                </ul>
                <p v-if="weekFooter(slot.week)" class="notebook-kicker notebook-week-card__footer">{{ weekFooter(slot.week) }}</p>
              </button>
              <div v-else class="notebook-week-card notebook-week-card--placeholder" :style="weekCardStyle(index)" data-weekly-slot>{{ t('notebook.this-week-s-review-is-still-being') }}</div>
            </template>
            <div class="notebook-week-card notebook-week-card--monthly" :style="weekCardStyle(monthlySlots.length)" data-monthly-placeholder>{{ t('notebook.monthly-review-coming-soon') }}</div>
          </div>
        </section>

        <section v-if="entries.length" class="notebook-section-block" data-tour="notebook-daily">
          <h2 class="notebook-block-title heading-serif">{{ t('notebook.daily-notebook') }}</h2>
          <div class="notebook-board-scroll">
            <div class="notebook-board">
              <article
                v-for="(entry, index) in entries"
                :key="entry.day"
                class="notebook-day-card"
                :class="`notebook-fill--${dayFill(index)}`"
                :data-notebook-day="entry.day"
                :data-notebook-entry="entry.day"
                tabindex="0"
                role="button"
                @click="openDay(index)"
                @keydown.enter="openDay(index)"
              >
                <Doodle v-if="!entry.dailyReview" class="notebook-day-card__doodle" :name="dayDoodle(entry)" :size="32" />
                <div class="notebook-day-card__numeral">
                  <span class="notebook-day-card__num">{{ dayNumeral(entry) }}</span>
                  <span class="notebook-kicker">{{ dayKicker(entry) }}</span>
                </div>
                <p class="notebook-day-card__title">{{ entry.title }}</p>
                <ul v-if="entry.summaryLines.length" class="notebook-day-card__obs">
                  <li v-for="line in entry.summaryLines" :key="line">{{ line }}</li>
                </ul>
                <div v-if="entry.changes.improved.length || entry.changes.recurring.length" class="notebook-day-card__tags">
                  <span v-for="item in entry.changes.improved" :key="item" class="notebook-pill notebook-pill--mint">{{ item }}</span>
                  <span v-for="item in entry.changes.recurring" :key="item" class="notebook-pill notebook-pill--mustard">{{ item }}</span>
                </div>
                <div class="notebook-day-card__foot">
                  <p v-if="entry.notes.length" class="notebook-kicker notebook-day-card__footer">{{ entry.notes.length }} {{ t('notebook.evidence-items') }}</p>
                  <DayMood class="notebook-day-card__mood" :day="entry.day" :size="36" />
                </div>
              </article>
            </div>
          </div>
        </section>
      </template>

      <section class="section has-rule notebook-memory" aria-labelledby="notebook-memory-title" data-notebook-memory data-tour="notebook-memory">
        <header class="section-head">
          <h2 id="notebook-memory-title" class="heading-serif">{{ t('notebook.what-we-remember') }}</h2>
        </header>
        <LearnerPreferences ref="learnerPreferences" />
        <h3 class="notebook-memory__subtitle">{{ t('notebook.coach-s-memory') }}</h3>
        <p class="page-header-desc">{{ t('notebook.coach-refers-to-these-memories-in-explanations') }}</p>
        <p v-if="memoryNotice" class="inline-message inline-message-success" role="status">{{ memoryNotice }}</p>
        <p v-if="memoryError" class="inline-message inline-message-error" role="alert">{{ memoryError }}</p>
        <p v-else-if="!memories.length" class="section-meta">{{ t('notebook.coach-has-no-memories-yet-they-ll') }}</p>
        <div v-if="memories.length" class="notebook-memory__grid">
          <div v-for="memory in memories" :key="memory.id" class="notebook-memory__card" :data-memory-id="memory.id">
            <p class="notebook-memory__text">{{ memory.statement }}</p>
            <div class="notebook-memory__actions">
              <button class="btn btn-text btn-sm" type="button" :disabled="busy.has(memory.id)" @click="openCorrection(memory)">{{ t('notebook.correct-2') }}</button>
              <button class="btn btn-text btn-sm" type="button" :disabled="busy.has(memory.id)" @click="forget(memory)">{{ t('notebook.forget') }}</button>
            </div>
          </div>
        </div>
        <button v-if="memoriesHaveMore && !memoryError" class="btn btn-text btn-sm notebook-memory__more" type="button"
          :disabled="loadingMoreMemories || reloadingMemories" @click="loadMoreMemories">{{ t('notebook.show-more-memories') }}</button>
        <p v-if="moreError" class="inline-message inline-message-error" role="alert">{{ moreError }}</p>
        <dialog ref="correctionDialog" class="card notebook-memory-correction"
          aria-labelledby="memory-correction-title" @cancel.prevent="closeCorrection">
          <form v-if="correctionTarget" @submit.prevent="saveCorrection">
            <h3 id="memory-correction-title">{{ t('notebook.correct-a-coach-memory') }}</h3>
            <blockquote>{{ correctionTarget.statement }}</blockquote>
            <label for="memory-correction-text">{{ t('notebook.what-should-coach-remember') }}</label>
            <textarea id="memory-correction-text" v-model="correctionText" class="textarea" rows="3"
              autofocus :maxlength="MAX_PREFERENCE_CHARS" :placeholder="t('notebook.example-show-an-example-before-explaining-the')"></textarea>
            <p v-if="correctionError" class="field-help" role="alert">{{ correctionError }}</p>
            <div class="notebook-memory-correction__actions">
              <button type="button" class="btn btn-secondary" :disabled="correcting" @click="closeCorrection">{{ t('notebook.cancel') }}</button>
              <button type="submit" class="btn btn-primary" :disabled="correcting || !correctionText.trim()">
                {{ correcting ? t('notebook.saving') : t('notebook.save-correction') }}
              </button>
            </div>
          </form>
        </dialog>
      </section>
    </template>

    <NotebookSheet
      :open="sheetOpen"
      :doodle-name="sheet.doodleName"
      :day="sheet.entry?.day"
      :numeral="sheet.numeral"
      :kicker="sheet.kicker"
      :title="sheet.title"
      :fill="sheet.fill"
      :change-lead="sheet.changeLead"
      :changes="sheet.changes"
      :next-practice="sheet.nextPractice"
      :practice-line="sheet.practiceLine"
      :practice-items="sheet.practiceItems"
      @close="closeSheet"
    >
      <template v-if="sheet.week" #weekly>
        <WeeklyDetail :key="sheet.week.window" :entry="sheet.week" @navigate="closeSheet" />
      </template>
      <template v-if="sheet.entry?.dailyReview" #daily>
        <div :key="sheet.entry.day" class="notebook-daily" data-notebook-daily>
          <p v-if="sheet.entry.reflection" class="notebook-prose">
            <strong>{{ t('notebook.daily-reflection') }}</strong> {{ sheet.entry.reflection }}
          </p>
          <DailyFinding
            v-if="sheet.entry.dailyReview.findings.length"
            :finding="sheet.entry.dailyReview.findings[0]"
            :show-subject="sheet.entry.dailyReview.findings.length > 1"
            @navigate="closeSheet"
          />
          <p v-else class="notebook-prose">{{ t('notebook.complete-your-first-practice-to-start-your') }}</p>
          <details v-for="finding in sheet.entry.dailyReview.findings.slice(1)" :key="finding.activity">
            <summary><strong>{{ dailySubject(finding) }}</strong><span>{{ t('notebook.completed') }} {{ dailyCount(finding) }}</span></summary>
            <DailyFinding :finding="finding" @navigate="closeSheet" />
          </details>
        </div>
      </template>
      <template v-if="sheet.entry?.writing?.lines.length" #writing>
        <ul class="notebook-notes">
          <li v-for="line in sheet.entry.writing.lines" :key="line"><span>{{ line }}</span></li>
        </ul>
      </template>
      <template v-if="sheet.entry?.tomorrow?.line" #tomorrow>
        <p class="notebook-prose notebook-lead">{{ sheet.entry.tomorrow.line }}</p>
        <p v-if="sheet.entry.tomorrow.link" class="notebook-prose">{{ sheet.entry.tomorrow.link }}</p>
      </template>
      <template v-if="sheetKind === 'day' && !sheet.entry?.dailyReview" #observations>
        <p v-if="sheet.observations.length" class="notebook-prose">{{ sheet.observations.join('') }}</p>
        <ul v-if="sheet.notes.length" class="notebook-notes">
          <li v-for="(note, noteIndex) in sheet.notes" :key="note.id">
            <span>{{ note.statement }}。{{ phraseHead(note.phrase) }}<span class="notebook-tail">{{ phraseLast(note.phrase) }}<button
              v-if="note.evidenceIds.length"
              class="notebook-ref"
              type="button"
              :aria-expanded="openNote === noteKey(sheet.entry, note)"
              :aria-controls="`note-${noteKey(sheet.entry, note)}`"
              :aria-label="t('notebook.view-evidence-item', { p0: (noteIndex + 1) })"
              @click="toggleNote(sheet.entry, note)"
            >{{ noteIndex + 1 }}</button></span></span>
            <span
              v-if="openNote === noteKey(sheet.entry, note)"
              :id="`note-${noteKey(sheet.entry, note)}`"
              class="notebook-footnote"
              role="note"
            >
              <template v-if="noteState.status === 'loading'">{{ t('notebook.finding-evidence') }}</template>
              <template v-else-if="noteState.status === 'error'">{{ noteState.error }}</template>
              <template v-else-if="!noteState.items.length">{{ t('notebook.no-practice-evidence-is-available-for-this') }}</template>
              <template v-else>
                <span v-for="item in noteState.items" :key="item.id" class="notebook-footnote__item">
                  {{ item.text }}
                  <router-link v-if="item.route" :to="item.route" class="text-link">{{ t('notebook.review-the-practice') }}</router-link>
                </span>
              </template>
            </span>
          </li>
        </ul>
      </template>
    </NotebookSheet>
  </section>
</template>

<script setup>
import { t, formatUiDate, formatUiError } from '../i18n/index.js'
import DoodleIcon from '@/components/DoodleIcon.vue'
import MascotState from '@/components/mascot/MascotState.vue'
import DayMood from '@/modules/day-mood/DayMood.vue'
import { useDayMoods } from '@/modules/day-mood/useDayMoods.js'
import { computed, nextTick, onMounted, onUnmounted, ref, watch, watchEffect } from 'vue'
import { listen } from '@tauri-apps/api/event'
import { isTauriRuntime } from '@/api/tauri-bridge.js'
import { MAX_PREFERENCE_CHARS, preferenceDraftProblem } from '@/modules/notebook/preferences.js'
import { checklistAction } from '@/api/checklist-repository.js'
import { getMemoryEvidence } from '@/api/learning-repository.js'
import {
  forgetMemory,
  getBackgroundJobStatus,
  getCurrentWeeklyReport,
  getDailyJournal,
  getMemoryCatalog,
  getAllWeeklyReports,
  recordMemoryFeedback,
  triggerDailyDream
} from '@/api/memory-repository.js'
import {
  buildNotebookEntry,
  ENTRY_LIMIT,
  isPracticed,
  journalWindow,
  nextPractice,
  practiceLead,
  previousPracticedDay,
  rememberedSentences
} from '@/modules/notebook/compose.js'
import { localDay } from '@/utils/format.js'
import LearnerPreferences from '@/modules/notebook/LearnerPreferences.vue'
import { weeklyEntries, weeklyMonth, weeklyMonthSlots, weeklySequence } from '@/modules/notebook/weekly.js'
import { pickIcon, pickObject } from '@/modules/notebook/doodles.js'
import Doodle from '@/modules/notebook/components/Doodle.vue'
import NotebookSheet from '@/modules/notebook/components/NotebookSheet.vue'
import WeeklyDetail from '@/modules/notebook/components/WeeklyDetail.vue'
import DailyFinding from '@/modules/notebook/components/DailyFinding.vue'
import { dailyCount, dailySubject } from '@/modules/notebook/daily.js'

const PALETTE = ['tomato', 'mustard', 'mint', 'pink', 'sky', 'cream']
const ROTATIONS = [-9, -5, -1, 3, 7, 11]
const WEEK_CARD_WIDTH = 220
const WEEK_CARD_OVERLAP = 0.06

const loading = ref(true)
const loadError = ref('')
const entrySources = ref([])
const memories = ref([])
const memoriesById = computed(() => new Map(memories.value.map(memory => [memory.id, memory])))
const entries = computed(() => entrySources.value.map(({ journal, context }) =>
  buildNotebookEntry(journal, memoriesById.value, context)).filter(Boolean))
// The host decides each day's monster; ask for the days on the page.
const dayMoods = useDayMoods()
watch([() => entries.value.at(-1)?.day, () => entries.value[0]?.day], ([start, end]) => {
  if (start && end) void dayMoods.load(start, end)
})
const weekReports = ref([null, []])
const weeks = computed(() => weeklySequence(weeklyEntries(...weekReports.value)))
const selectedMonth = ref(localDay(new Date()).slice(0, 7))
const monthLabel = computed(() => formatUiDate(`${selectedMonth.value}-01T00:00:00Z`, { year: 'numeric', month: 'long', timeZone: 'UTC' }))
const monthlySlots = computed(() => weeklyMonthSlots(weeks.value, selectedMonth.value))
const memoryError = ref('')
// The catalog pages by backend rows, not by the sentences kept from them.
const MEMORY_PAGE = 100
const memoryOffset = ref(0)
const memoriesHaveMore = ref(false)
const loadingMoreMemories = ref(false)
const reloadingMemories = ref(false)
const moreError = ref('')
// Bumped by every reload; a load-more that started before it must not land.
let memoryGeneration = 0
const practice = ref([])
// Worded for the newest entry's day, where the plan is shown.
const practiceLine = computed(() => practiceLead(practice.value, entries.value[0]?.day))
const notice = ref('')
const actionError = ref('')
const busy = ref(new Set())
const learnerPreferences = ref(null)
const correctionDialog = ref(null)
const correctionTarget = ref(null)
const correctionText = ref('')
const correctionError = ref('')
const correcting = ref(false)
const memoryNotice = ref('')
const tidying = ref(false)
const openNote = ref('')
const noteState = ref({ status: 'idle', items: [], error: '' })
let noteRequest = 0

function changeMonth(delta) {
  closeSheet()
  const date = new Date(`${selectedMonth.value}-01T00:00:00Z`)
  date.setUTCMonth(date.getUTCMonth() + delta)
  selectedMonth.value = date.toISOString().slice(0, 7)
}

function settledValue(result) {
  return result.status === 'fulfilled' ? result.value : null
}

// Re-reads every page the learner had already opened (at least the first), so a
// correct/forget does not collapse the list back to page one.
async function readMemories() {
  const keep = memoryOffset.value
  const generation = ++memoryGeneration
  reloadingMemories.value = true
  moreError.value = ''
  try {
    let catalog = await getMemoryCatalog({ includeArchived: false, limit: MEMORY_PAGE })
    if (generation !== memoryGeneration) return
    const loaded = [...(catalog?.entries ?? [])]
    const sentences = rememberedSentences(catalog)
    while (catalog?.truncated && loaded.length < keep) {
      catalog = await getMemoryCatalog({ includeArchived: false, limit: MEMORY_PAGE, offset: loaded.length })
      if (generation !== memoryGeneration) return
      loaded.push(...(catalog?.entries ?? []))
      sentences.push(...rememberedSentences(catalog))
    }
    // Offsets can shift between page reads; keep the first occurrence of each id.
    const seen = new Set()
    memories.value = sentences.filter(memory => !seen.has(memory.id) && seen.add(memory.id))
    memoryOffset.value = loaded.length
    memoriesHaveMore.value = Boolean(catalog?.truncated)
    memoryError.value = ''
  } catch {
    if (generation !== memoryGeneration) return
    // Nothing was swapped in: the list the learner is looking at stays, with the error beside it.
    memoryError.value = t('notebook.this-section-couldn-t-load-please-try')
  } finally {
    if (generation === memoryGeneration) reloadingMemories.value = false
  }
}

// What the learner just did to one memory, shown at once. A later successful
// re-read replaces it with the stored rows; a failed one leaves it standing.
// It also retires any re-read already in flight, which read the rows before the change.
function dropMemoryLocally(id) {
  memoryGeneration++
  reloadingMemories.value = false
  memories.value = memories.value.filter(memory => memory.id !== id)
  memoryOffset.value = Math.max(0, memoryOffset.value - 1)
}

async function loadMoreMemories() {
  if (loadingMoreMemories.value || reloadingMemories.value) return
  const generation = memoryGeneration
  loadingMoreMemories.value = true
  moreError.value = ''
  try {
    const catalog = await getMemoryCatalog({ includeArchived: false, limit: MEMORY_PAGE, offset: memoryOffset.value })
    if (generation !== memoryGeneration) return
    const known = new Set(memories.value.map(memory => memory.id))
    memories.value = [...memories.value, ...rememberedSentences(catalog).filter(memory => !known.has(memory.id))]
    memoryOffset.value += catalog?.entries?.length || 0
    memoriesHaveMore.value = Boolean(catalog?.truncated)
  } catch {
    if (generation === memoryGeneration) moreError.value = t('notebook.this-section-couldn-t-load-please-try')
  } finally {
    loadingMoreMemories.value = false
  }
}

// Only days the host has already finished are read; see journalWindow.
// An entry's gap runs back to the previous day with practice. The first
// ENTRY_LIMIT days are shown. Read enough older days to complete their gaps.
async function readEntries(plan) {
  const { days, cutOff } = journalWindow(await getBackgroundJobStatus())
  const shown = days.slice(0, ENTRY_LIMIT)
  const journals = new Map()
  const practiced = new Map()
  const readBatch = async (batch) => {
    const reads = await Promise.allSettled(
      batch.map((day) => getDailyJournal({ userId: 'local', journalDate: day }))
    )
    batch.forEach((day, index) => {
      const journal = settledValue(reads[index])
      const matches = Boolean(journal) && (journal.journalDate || journal.journal_date) === day
      journals.set(day, matches ? journal : null)
      practiced.set(day, matches ? isPracticed(journal) : undefined)
    })
  }
  const unanswered = () => shown.some((_, index) => previousPracticedDay(days, index, practiced, cutOff) === undefined)
  for (let next = 0; next < days.length; next += ENTRY_LIMIT) {
    await readBatch(days.slice(next, next + ENTRY_LIMIT))
    if (!unanswered()) break
  }
  return shown
    .map((day, index) => journals.get(day)
      ? {
        journal: journals.get(day),
        context: {
          previousDay: previousPracticedDay(days, index, practiced, cutOff),
          plan
        }
      }
      : null)
    .filter(Boolean)
}

// Weekly reports are an addition: a host without them (or a failed read)
// simply shows the daily pages. The live week and the finished weeks are read
// apart, so one failing does not hide the other.
// Finish every archive page before numbering: the month shelf and its global
// sequence both need the oldest generated week, not a recent-page cutoff.
async function readWeeks() {
  const [current, persisted] = await Promise.allSettled([
    getCurrentWeeklyReport(),
    getAllWeeklyReports()
  ])
  return [settledValue(current), settledValue(persisted)]
}

async function load() {
  loading.value = true
  loadError.value = ''
  try {
    const [, checklist] = await Promise.all([
      readMemories(),
      checklistAction({ kind: 'read' }).catch(() => null)
    ])
    practice.value = nextPractice(checklist)
    entrySources.value = await readEntries(practice.value)
    weekReports.value = await readWeeks()
    if (weeks.value.length) selectedMonth.value = weeklyMonth(weeks.value[0])
  } catch {
    entrySources.value = []
    weekReports.value = [null, []]
    loadError.value = t('notebook.couldn-t-open-your-notebook-please-try')
  } finally {
    loading.value = false
  }
}

async function tidyToday() {
  tidying.value = true
  notice.value = ''
  actionError.value = ''
  try {
    const day = localDay(new Date())
    const journal = await triggerDailyDream({ userId: 'local', day })
    await load()
    let index = entries.value.findIndex(entry => entry.day === day)
    if (index < 0 && buildNotebookEntry(journal)) {
      entrySources.value = [{ journal }, ...entrySources.value].slice(0, ENTRY_LIMIT)
      index = 0
    }
    if (index >= 0) openDay(index)
    notice.value = t('notebook.today-s-notebook-entry-is-ready')
  } catch {
    actionError.value = t('notebook.today-s-entry-couldn-t-be-prepared')
  } finally {
    tidying.value = false
  }
}

function setBusy(id, value) {
  const next = new Set(busy.value)
  if (value) next.add(id); else next.delete(id)
  busy.value = next
}

async function openCorrection(memory) {
  correctionTarget.value = memory
  correctionText.value = ''
  correctionError.value = ''
  await nextTick()
  correctionDialog.value?.showModal()
}

function closeCorrection() {
  if (correcting.value) return
  correctionDialog.value?.close()
  correctionTarget.value = null
}

async function saveCorrection() {
  const memory = correctionTarget.value
  if (!memory || correcting.value) return
  correctionError.value = preferenceDraftProblem(correctionText.value)
  if (correctionError.value) return
  correcting.value = true
  memoryNotice.value = ''
  try {
    await recordMemoryFeedback(memory.id, 'inaccurate', {
      expectedVersion: memory.version,
      text: correctionText.value.trim()
    })
    memoryNotice.value = t('notebook.correction-saved-coach-will-use-your-wording')
    // The original is archived now (its id/version are stale); the corrected wording lives in the preferences list.
    dropMemoryLocally(memory.id)
    await Promise.all([readMemories(), learnerPreferences.value?.refresh()])
  } catch (failure) {
    correctionError.value = formatUiError(failure, 'notebook.couldn-t-save-the-correction-please-try')
  } finally {
    correcting.value = false
    if (!correctionError.value) closeCorrection()
  }
}

async function forget(memory) {
  if (!window.confirm(t('notebook.forget-this-memory-its-supporting-evidence-will'))) return
  setBusy(memory.id, true)
  notice.value = ''
  actionError.value = ''
  try {
    await forgetMemory({ memoryId: memory.id, expectedVersion: memory.version, reason: 'user_notebook_forget' })
    notice.value = t('notebook.memory-forgotten')
    dropMemoryLocally(memory.id)
    await readMemories()
  } catch {
    actionError.value = t('notebook.couldn-t-forget-this-memory-refresh-and')
  } finally {
    setBusy(memory.id, false)
  }
}

// The marker must not wrap alone: it stays in one unbreakable run with the last glyph.
function phraseHead(text) {
  return [...String(text || '')].slice(0, -1).join('')
}

function phraseLast(text) {
  return [...String(text || '')].at(-1) || ''
}

function noteKey(entry, note) {
  return `${entry.day}-${note.id}`
}

function evidenceItems(result) {
  return (result?.items || []).map((observation) => ({
    id: observation.id,
    text: observation.original,
    route: observation.events.find((event) => event.route)?.route || null
  }))
}

async function toggleNote(entry, note) {
  const key = noteKey(entry, note)
  const request = ++noteRequest
  if (openNote.value === key) {
    openNote.value = ''
    return
  }
  openNote.value = key
  noteState.value = { status: 'loading', items: [], error: '' }
  try {
    const result = await getMemoryEvidence(note.evidenceIds)
    if (request !== noteRequest) return
    noteState.value = { status: 'ready', items: evidenceItems(result), error: '' }
  } catch {
    if (request !== noteRequest) return
    noteState.value = { status: 'error', items: [], error: t('notebook.couldn-t-load-the-evidence') }
  }
}

// ---------------------------------------------------------------- display ---
// Pure presentation helpers: palette/doodle/numeral picks for the shelf and
// board, and the shared sheet's view-model. No data loading happens here.

function weekDoodle(week) {
  return pickObject(week.window)
}

function dayDoodle(entry) {
  return pickIcon(entry.day)
}

function weekFill(index) {
  return PALETTE[index % PALETTE.length]
}

function dayFill(index) {
  return index % 4 === 3 ? PALETTE[Math.floor(index / 4) % PALETTE.length] : 'cream'
}

function weekNumeral(week) {
  return String(week.sequence || '')
}

function weekRange(week) {
  const start = new Date(`${week.startDay}T00:00:00Z`)
  if (Number.isNaN(start.getTime())) return week.dateLabel
  const end = new Date(`${week.endDay}T00:00:00Z`)
  const fmt = (date) => `${date.getUTCMonth() + 1}.${date.getUTCDate()}`
  if (Number.isNaN(end.getTime())) return `${fmt(start)}–${fmt(new Date(start.getTime() + 6 * 86400000))}`
  return start.getTime() === end.getTime() ? fmt(start) : `${fmt(start)}–${fmt(end)}`
}

// The footer is data, not prose: the state's own word, plus the host's count.
function weekFooter(week) {
  const count = week.practiceCount === null || week.practiceCount === undefined ? '' : t('notebook.based-on-practice-sessions', { p0: (week.practiceCount) })
  if (week.state === 'live') return count ? t('notebook.this-week-so-far', { p0: (count) }) : t('notebook.this-week-so-far-2')
  return count
}

function dayNumeral(entry) {
  return String(Number(entry.day.slice(8, 10)))
}

function dayKicker(entry) {
  return t('notebook.month', { p0: (Number(entry.day.slice(5, 7))), p1: (entry.weekday) })
}

function weekCardStyle(index) {
  return {
    marginLeft: index === 0 ? '0' : `${-(WEEK_CARD_WIDTH * WEEK_CARD_OVERLAP)}px`,
    '--nb-rotate': `${ROTATIONS[index % ROTATIONS.length]}deg`,
    // Later cards sit on top: each card covers the previous card's right edge, so
    // every card keeps its own left-aligned numeral and title readable.
    zIndex: index + 1
  }
}

// ----------------------------------------------------------------- sheet ---

const sheetOpen = ref(false)
const sheetKind = ref('week')
const sheetIndex = ref(null)

function openWeek(index) {
  if (index < 0) return
  sheetKind.value = 'week'
  sheetIndex.value = index
  sheetOpen.value = true
}

function openDay(index) {
  sheetKind.value = 'day'
  sheetIndex.value = index
  sheetOpen.value = true
}

function closeSheet() {
  sheetOpen.value = false
}

const sheet = computed(() => {
  if (sheetKind.value === 'week') {
    const week = weeks.value[sheetIndex.value] || null
    if (!week) return emptySheet()
    return {
      doodleName: weekDoodle(week),
      numeral: weekNumeral(week),
      kicker: weekRange(week),
      title: week.title,
      week,
      fill: weekFill(sheetIndex.value),
      observations: [],
      notes: [],
      entry: null,
      changeLead: '',
      changes: null,
      nextPractice: [],
      practiceLine: '',
      practiceItems: []
    }
  }
  const entry = entries.value[sheetIndex.value] || null
  if (!entry) return emptySheet()
  const isNewest = sheetIndex.value === 0 && !entry.dailyReview
  return {
    doodleName: pickObject(entry.day),
    numeral: dayNumeral(entry),
    kicker: dayKicker(entry),
    title: entry.title,
    fill: dayFill(sheetIndex.value),
    observations: entry.observations,
    notes: entry.notes,
    entry,
    changeLead: entry.changeLead,
    changes: entry.dailyReview ? null : entry.changes,
    nextPractice: [],
    practiceLine: isNewest ? practiceLine.value : '',
    practiceItems: isNewest ? practice.value : []
  }
})

function emptySheet() {
  return {
    doodleName: 'open-book', numeral: '', kicker: '', title: '', fill: 'cream',
    observations: [], notes: [], entry: null, changeLead: '', changes: null,
    nextPractice: [], practiceLine: '', practiceItems: []
  }
}

// Subscribe before the first read so a job finishing during startup is visible.
// Coalesce bursts of catch-up jobs and never replace a sheet under the reader.
const pendingUpdates = ref(0)
let weeklyPending = false
let listeners = []
let disposed = false
function stopListening() {
  listeners.forEach(stop => stop?.())
  listeners = []
}
onMounted(async () => {
  if (isTauriRuntime()) {
    listeners = await Promise.all(['daily-journal-updated', 'weekly-journal-updated'].map(name =>
      listen(name, () => {
        if (name === 'weekly-journal-updated') weeklyPending = true
        pendingUpdates.value++
      }).catch(() => null)
    ))
  }
  if (disposed) return stopListening()
  await load()
})
onUnmounted(() => {
  disposed = true
  stopListening()
})

watchEffect((onCleanup) => {
  if (loading.value || tidying.value || sheetOpen.value || !pendingUpdates.value) return
  let cancelled = false
  const timer = setTimeout(async () => {
    try {
      if (weeklyPending) await readMemories()
      const sources = await readEntries(practice.value)
      const refreshed = weeklyPending ? await readWeeks() : null
      if (cancelled) return
      if (refreshed) {
        weekReports.value = refreshed
        weeklyPending = false
      }
      entrySources.value = sources
    } catch {
      // Keep the last successful view if a background read fails.
    } finally {
      if (!cancelled) pendingUpdates.value = 0
    }
  }, 250)
  onCleanup(() => {
    cancelled = true
    clearTimeout(timer)
  })
})
</script>

<style scoped>
.notebook-daily { display: grid; gap: 16px; }
.notebook-daily details { padding-top: 12px; border-top: 1px solid rgba(92, 63, 43, .25); }
.notebook-daily summary { cursor: pointer; }
.notebook-daily summary span { margin-inline-start: 10px; font-size: var(--anth-text-sm); color: var(--anth-ink-soft); }
.notebook-daily details[open] summary { margin-bottom: 12px; }
/* 1940s rubber-hose print flavour, scoped to the notebook page only. */
.notebook-page {
  /* Full-bleed paper: editorial serif for all journal titles, excerpts & observations. */
  --anth-font-serif: var(--anth-font-editorial);
  flex: 1;
  position: relative;
  box-sizing: border-box;
  min-width: 0;
  padding: 24px max(clamp(16px, 3vw, 48px), calc((100% - var(--anth-shell-max-width)) / 2)) 32px;
  background: var(--nb-cream);
  color: var(--nb-ink);
  overflow-x: hidden;
}

.notebook-btn-tidy {
  border: var(--border-width-thick) solid var(--nb-border, var(--nb-ink));
  border-radius: var(--radius-pill);
  background: var(--ink-primary);
  box-shadow: var(--shadow-sm);
  color: var(--bg-surface);
  font-weight: 700;
  transition: transform 120ms ease, box-shadow 120ms ease;
}

.notebook-btn-tidy:not(:disabled):hover {
  background: var(--accent-mustard);
  color: var(--ink-primary);
}

.notebook-btn-tidy:not(:disabled):active {
  transform: translate(2px, 2px);
  box-shadow: var(--shadow-active);
}

.notebook-block-title {
  margin: 28px 0 14px;
  font-weight: 700;
  letter-spacing: -0.01em;
}

.notebook-empty {
  display: grid;
  justify-items: center;
  gap: 10px;
  text-align: center;
}

.notebook-empty h3 {
  font-family: var(--anth-font-serif);
  font-size: var(--anth-text-lg);
  font-weight: 700;
}

/* ---------------------------------------------------------------- shelf --- */
.notebook-month-nav { display: flex; flex-wrap: wrap; align-items: baseline; justify-content: space-between; gap: 16px; }
.notebook-month-nav nav { display: flex; align-items: center; gap: 18px; }
.notebook-month-nav nav button { border: 0; background: transparent; color: inherit; font: inherit; font-size: 28px; cursor: pointer; padding: 4px 12px; }
.notebook-shelf {
  display: flex;
  padding: 44px 60px 56px 28px;
  overflow-x: auto;
  overflow-y: visible;
  scroll-snap-type: x proximate;
}

.notebook-week-card {
  flex: none;
  position: relative;
  width: 220px;
  height: 300px;
  scroll-snap-align: start;
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 14px;
  border: 2.5px solid var(--nb-border, var(--nb-ink));
  border-radius: 14px;
  box-shadow: 4px 4px 0 var(--atlas-shadow-color, var(--nb-ink));
  background: var(--nb-fill);
  color: var(--nb-ink);
  text-align: left;
  cursor: pointer;
  transform: rotate(var(--nb-rotate, 0deg));
  transition: transform 160ms ease, box-shadow 160ms ease;
}

button.notebook-week-card:hover,
button.notebook-week-card:focus-visible {
  transform: translate(-6px, -6px) rotate(0deg);
  box-shadow: 6px 6px 0 var(--atlas-shadow-color, var(--nb-ink));
  z-index: 50 !important;
}

button.notebook-week-card:active {
  box-shadow: 2px 2px 0 var(--atlas-shadow-color, var(--nb-ink));
}

/* Keep the label inside the visible part of each slot in the fan. */
:is(.notebook-week-card--placeholder, .notebook-week-card--monthly) {
  align-items: center;
  justify-content: center;
  padding: 14px 24px 14px 48px;
  border: var(--border-width-thin) dashed var(--anth-field-border);
  background: #EEEAE2;
  box-shadow: none;
  color: var(--ink-secondary);
  text-align: center;
  cursor: default;
}

.notebook-week-card__numeral {
  display: flex;
  flex-direction: column;
  align-items: flex-end;
  align-self: flex-end;
}

.notebook-week-card__footer { margin-top: auto; }
.notebook-week-card__doodle { position: absolute; top: 14px; left: 14px; }

.notebook-week-card__num {
  font-family: var(--anth-font-serif);
  font-size: 40px;
  font-weight: 700;
  line-height: 1;
}

.notebook-week-card__title {
  margin: 0;
  display: -webkit-box;
  -webkit-line-clamp: 3;
  -webkit-box-orient: vertical;
  overflow: hidden;
  font-family: var(--anth-font-serif);
  font-size: var(--anth-text-md);
  font-weight: 700;
}

.notebook-week-card--dense .notebook-week-card__num { font-size: 28px; }
.notebook-week-card--dense .notebook-week-card__title { font-size: 15px; line-height: 1.4; -webkit-line-clamp: 2; }
.notebook-week-card__excerpt {
  margin: 0;
  font-family: var(--anth-font-editorial);
  font-size: 13px;
  line-height: 1.6;
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
  overflow: hidden;
}
.notebook-week-card__points {
  margin: 0;
  padding-left: 14px;
  font-family: var(--anth-font-editorial);
  font-size: 12px;
  line-height: 1.55;
}
.notebook-week-card__points li { display: -webkit-box; -webkit-line-clamp: 1; -webkit-box-orient: vertical; overflow: hidden; }

/* --------------------------------------------------------------- board --- */
/* The scroll wrapper is the only element with a bounded height: a multicol
   element whose own height is constrained spills extra columns sideways
   instead of scrolling, so the columns live on an unconstrained inner div. */
.notebook-board-scroll {
  height: clamp(420px, calc(100vh - 360px), 760px);
  overflow-y: auto;
  overflow-x: hidden;
  padding: 4px 4px 4px 0;
}

.notebook-board {
  column-count: 1;
  column-gap: 16px;
}

@media (min-width: 760px) {
  .notebook-board { column-count: 2; }
}

@media (min-width: 1200px) {
  .notebook-board { column-count: 3; }
}

.notebook-day-card {
  break-inside: avoid;
  margin: 0 0 16px;
  display: grid;
  gap: 8px;
  padding: 14px;
  border: 2.5px solid var(--nb-border, var(--nb-ink));
  border-radius: 14px;
  box-shadow: 4px 4px 0 var(--atlas-shadow-color, var(--nb-ink));
  background: var(--nb-fill);
  color: var(--nb-ink);
  cursor: pointer;
  transition: transform 120ms ease, box-shadow 120ms ease;
}

.notebook-day-card:hover,
.notebook-day-card:focus-visible {
  transform: translate(-2px, -2px);
  box-shadow: 6px 6px 0 var(--atlas-shadow-color, var(--nb-ink));
}

.notebook-day-card:active {
  transform: translate(0, 0);
  box-shadow: 2px 2px 0 var(--atlas-shadow-color, var(--nb-ink));
}

.notebook-day-card__numeral {
  display: flex;
  justify-content: flex-end;
  align-items: baseline;
  gap: 6px;
}

.notebook-day-card__num {
  font-family: var(--anth-font-serif);
  font-size: 28px;
  font-weight: 700;
  line-height: 1;
}

.notebook-day-card__title {
  margin: 0;
  font-family: var(--anth-font-serif);
  font-size: var(--anth-text-md);
  font-weight: 700;
}

.notebook-day-card__obs {
  margin: 0;
  padding-left: 1.1em;
  display: -webkit-box;
  -webkit-line-clamp: 4;
  -webkit-box-orient: vertical;
  overflow: hidden;
  font-family: var(--anth-font-editorial);
  font-size: var(--anth-text-sm);
  line-height: 1.65;
}

.notebook-day-card__tags {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}

.notebook-day-card__foot {
  display: flex;
  align-items: flex-end;
  justify-content: space-between;
  gap: 8px;
}

.notebook-day-card__mood {
  margin-left: auto;
}

/* ----------------------------------------------------------- fill cycle --- */
.notebook-fill--tomato { --nb-fill: var(--nb-tomato); }
.notebook-fill--mustard { --nb-fill: var(--nb-mustard); }
.notebook-fill--mint { --nb-fill: var(--nb-mint); }
.notebook-fill--pink { --nb-fill: var(--nb-pink); }
.notebook-fill--sky { --nb-fill: var(--nb-sky); }
.notebook-fill--cream { --nb-fill: var(--nb-cream); }

.notebook-pill {
  display: inline-block;
  padding: 2px 10px;
  border: 1.5px solid var(--nb-border, var(--nb-ink));
  border-radius: 999px;
  font-family: var(--anth-font-sans);
  font-size: var(--anth-text-xs);
}

.notebook-pill--mint { background: var(--nb-mint); }
.notebook-pill--mustard { background: var(--nb-mustard); }

/* -------------------------------------------------------------- memory --- */
.notebook-memory__subtitle {
  margin: 24px 0 0;
  color: var(--nb-ink);
  font-family: var(--anth-font-serif);
  font-size: var(--anth-text-md);
}

.notebook-memory__grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(min(240px,100%),1fr));
  gap: 12px;
  margin-top: 10px;
}

.notebook-memory__card {
  display: grid;
  gap: 8px;
  padding: 12px 14px;
  border: 2px solid var(--nb-border, var(--nb-ink));
  border-radius: 12px;
  background: var(--nb-cream);
}

.notebook-memory__text {
  margin: 0;
  font-family: var(--anth-font-serif);
}

.notebook-memory__more { margin-top: var(--anth-space-3); }

.notebook-memory__actions {
  display: flex;
  gap: var(--anth-space-3);
}

.notebook-memory-correction {
  width: min(440px, calc(100% - 32px));
  max-height: calc(100dvh - 40px);
  margin: auto;
  color: var(--anth-ink);
  background: var(--anth-surface-raised);
}

.notebook-memory-correction::backdrop { background: rgb(30 24 17 / 36%); }
.notebook-memory-correction form { display: grid; gap: var(--anth-space-3); }
.notebook-memory-correction :is(h3, p, blockquote) { margin: 0; }
.notebook-memory-correction blockquote {
  padding: var(--anth-space-3);
  border-radius: var(--anth-radius-md);
  background: var(--anth-surface);
}
.notebook-memory-correction__actions { display: flex; justify-content: flex-end; gap: var(--anth-space-2); }

@media (max-width: 1100px), (max-height: 800px) {
  .notebook-page { padding-top: 12px; }
  .notebook-block-title { margin: var(--anth-space-3) 0 var(--anth-space-2); }
  .notebook-shelf { padding: var(--anth-space-5) var(--anth-space-6); }
  .notebook-week-card { width: 180px; height: 260px; }
  .notebook-board-scroll { height: clamp(320px, calc(100dvh - 200px), 760px); }
}

@media (prefers-reduced-motion: reduce) {
  .notebook-week-card,
  .notebook-day-card,
  .notebook-btn-tidy {
    transition: none;
  }
}
</style>
