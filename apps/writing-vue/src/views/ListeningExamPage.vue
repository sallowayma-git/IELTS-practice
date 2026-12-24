<template>
  <div
    class="runified listening-exam"
    :class="{ 'is-review': reviewMode, 'is-embedded': embedded, 'reading-pane-resizing': dragging }"
    :data-suite-mode="suiteNav ? 'true' : null"
    data-listening-practice
    :data-review-mode="reviewMode ? 'true' : null"
  >
    <UnifiedExamHeader :title="pageTitle" :subtitle="headerMeta" :show-timer="suiteTimed" :reading-controls="false"
      :timer-text="suite?.timer.formattedTimer" :timer-running="suite?.timer.timerRunning" @toggle-timer="toggleSuiteTimer"
      :part-index="suiteNav ? suite.index + 1 : activeSection" :instruction="headerMeta" :options-open="optionsOpen" @toggle-options="toggleOptions">
      <!-- The heading slot replaces the timer button, so a timed suite leaves it alone. -->
      <template v-if="!suiteTimed" #heading>
        <span v-if="embedded"></span>
        <h1 v-else class="listening-exam__title">{{ pageTitle }}</h1>
      </template>
      <template #extra-controls>
        <button v-if="payload && !loading && !error" type="button" :disabled="busy" class="header-btn reading-notes-btn"
          aria-controls="reading-note-editor" :aria-expanded="notesPanelOpen" @click="toggleNotesPanel">Notes</button>
      </template>
    </UnifiedExamHeader>
    <UnifiedOptionsPanel v-if="optionsOpen" :reading-controls="false" @close="toggleOptions">
      <template #actions>
        <HistoryExitLink v-if="!embedded" class="settings-option listening-exam__back" :fallback="exitRoute">{{ exitLabel }}</HistoryExitLink>
      </template>
    </UnifiedOptionsPanel>

    <div v-if="suitePaused" class="listening-suite-cover" role="status" data-listening-suite-paused>
      <strong>{{ suite.timer.timerExpired ? t('reading.time-is-up') : t('reading.practice-paused') }}</strong>
      <p>{{ suite.timer.timerExpired ? t('reading.your-answers-are-locked-submit-the') : t('reading.the-timer-is-paused-and-your') }}</p>
      <p v-if="submitError" role="alert">{{ submitError }}</p>
      <DraftSaveNotice v-if="draftError" :error="draftError" :saving="draftSaving" @retry="draftQueue.flush()" />
      <SuiteEndNotice v-if="suiteEndable" :can-retry="false" :submitting="submitting" :ending="endingSuite" @end="endListeningSuite" />
      <button class="btn btn-primary" type="button" :disabled="busy" @click="suite.timer.timerExpired ? submitSuite({ auto: true }) : toggleSuiteTimer()">{{ suite.timer.timerExpired ? t('reading.submit-full-test') : t('reading.resume-answering') }}</button>
    </div>
    <p v-if="suite?.outdated" class="listening-practice__notice" role="alert">{{ t('reading.suite-changed-reopen') }}</p>
    <SuiteEndNotice v-if="suiteEndable && !suitePaused" :locked="suite.sentLocked" :can-retry="suiteNav" :submitting="submitting" :ending="endingSuite"
      @retry="submitSuite()" @end="endListeningSuite" />
    <main class="listening-exam__workspace" :inert="suitePaused || busy || undefined">
      <LocalPracticeRecord v-if="localRecord && (loading || !payload)" :record="localRecord" />
      <p v-if="reviewVersionMismatch" class="listening-practice__notice" role="status" data-listening-version-mismatch>
        {{ t('listening.this-version-could-not-be-matched') }}
        <HistoryExitLink class="btn btn-secondary btn-sm" :fallback="exitRoute">{{ exitLabel }}</HistoryExitLink>
      </p>
      <p v-else-if="loading" class="listening-practice__status" role="status" aria-live="polite">{{ t('listening.loading-listening-material') }}</p>
      <section v-else-if="error" class="listening-state" role="alert">
        <h2 class="listening-state__title">{{ t('listening.could-not-open-this-listening-set') }}</h2>
        <p class="listening-state__desc">{{ error }}</p>
        <button class="btn btn-primary" type="button" @click="initialize">{{ t('history.retry') }}</button>
      </section>
      <template v-else-if="payload">
        <ListeningAudioBar
          ref="audioBar"
          :audio-url="activeAudioUrl"
          :source-playback="sourcePlayback"
          :loading="audioLoading || (isPreview && previewPlayback.busy.value)"
          :error="audioError || (isPreview ? previewAudioError : '')" :duration-seconds="durationSeconds"
          :resume-seconds="pendingAudioPosition"
          :blocked="busy || (!reviewMode && readOnlyAnswers)"
          :play-once="playOnce"
          :start-at-ms="audioStartMs"
          :track-key="suite?.attemptId || ''"
          @progress="handleAudioProgress"
          @retry="retryPracticeAudio"
          @timeupdate="handleAudioTime"
          @playing-change="handleAudioPlaying"
          @position-restored="completeAudioRestore"
          @user-seek="scheduleDraftSave"
        />
        <DraftSaveNotice v-if="!reviewMode && !submitted && !suite?.outdated" :error="draftError" :saving="draftSaving" @retry="draftQueue.flush()" />
        <p v-if="submitted && !reviewMode" class="listening-practice__notice" role="status" data-listening-submitted>
          {{ reviewNavigationFailed && !nextPartPending ? t('listening.your-answers-were-submitted-review-is') : t('listening.your-answers-were-submitted') }}
          <button type="button" class="btn btn-secondary btn-sm" :disabled="openingReview" @click="openCommittedReview">{{ t(nextPartPending ? 'listening.open-next-part' : 'listening.open-review') }}</button>
        </p>
        <p v-if="suiteNotice" class="listening-practice__notice" role="status">{{ suiteNotice }}</p>
        <p v-if="isPreview" class="listening-practice__notice">
          {{ previewPartTracks ? t('listening.audio-is-available-by-part-switch') : t('listening.the-full-recording-keeps-playing-when') }}
          {{ t('listening.preview-is-saved-locally-without-submission') }}
        </p>
        <div v-if="reviewMode && review && !blindReview" class="listening-score" data-listening-score :aria-label="t('listening.listening-score')">
          <p class="listening-score__value">{{ t('listening.correct') }} <strong>{{ review.correctCount }}</strong><span>/ {{ review.questionCount }}</span></p>
          <p class="listening-score__percent">{{ review.percentage }}%</p>
          <p v-if="review.durationMs" class="listening-score__time">{{ t('listening.time-spent') }} {{ formatDurationMs(review.durationMs) }}</p>
          <p v-if="replayNotice" class="listening-score__note">{{ replayNotice }}</p>
          <button v-if="nextQueuedPractice" class="btn btn-secondary btn-sm" type="button" :disabled="openingNext"
            data-listening-next-practice @click="openNextQueuedPractice">{{ t('listening.next-listening-set') }}</button>
          <p v-if="nextPracticeError" class="listening-score__note" role="alert">{{ nextPracticeError }}</p>
        </div>
        <ReviewRatingBar v-if="route.query.review === '1' && reviewMode && review && !blindReview" :asset-id="props.assetId" />
        <p v-if="reviewLoading" class="listening-practice__status" role="status">{{ t('listening.loading-review-material') }}</p>
        <p v-if="review && reviewError" class="listening-practice__error" role="alert">
          {{ reviewError }} <button type="button" :disabled="reviewLoading" @click="loadReview()">{{ t('listening.retry-loading-review-material') }}</button>
        </p>
        <section v-if="reviewMode && !review" class="listening-state" role="alert">
          <p>{{ reviewError || t('listening.this-listening-record-is-missing-or') }}</p>
          <button type="button" @click="loadReview()">{{ t('history.retry') }}</button>
        </section>
        <div v-else ref="shellRef" class="listening-exam__content" :class="{ shell: reviewMode }">
          <section v-if="reviewMode" id="left" class="listening-exam__pane listening-transcript" data-study-transcript aria-labelledby="listening-transcript-heading">
            <header class="listening-exam__pane-header">
              <h2 id="listening-transcript-heading">{{ t('listening.transcript') }}</h2>
              <button v-if="transcriptVisible" type="button" class="btn btn-secondary btn-sm" :disabled="!transcriptWord"
                :title="t('listening.select-an-english-word-in-the')" @mousedown.prevent @click="lookupTranscriptWord">{{ t('listening.look-up-words') }}</button>
              <button v-if="transcriptVisible && visibleParagraphs.length" class="btn btn-secondary btn-sm" type="button"
                aria-haspopup="dialog" @click="coreWordDialog?.showModal()">{{ t('vocabulary.transcript-vocabulary') }}</button>
              <label v-if="transcriptVisible && hasTranslation" class="listening-transcript__toggle"><input v-model="showTranslation" type="checkbox"> {{ t('listening.sentence-translations') }}</label>
            </header>
            <div ref="transcriptBodyRef" class="listening-exam__pane-body" tabindex="0" @click="clearTranscriptWordOnClick" :aria-label="blindReview ? t('listening.listening-evidence-and-incorrect-answers') : t('listening.transcript-and-sentence-translations')">
              <div v-if="blindReview" class="listening-blind" data-listening-blind-review>
                <p v-if="activeQuestionId">{{ t('listening.question') }} {{ displayMap[activeQuestionId] || activeQuestionId.replace(/^q/i, '') }} {{ t('listening.questions') }}</p>
                <div class="listening-blind__actions">
                  <button v-if="supportsClipReview" type="button" class="btn btn-secondary btn-sm" data-play-question-location
                    :disabled="!canPlayLocation" @click="playQuestionLocation">
                    {{ playedQuestionId === activeQuestionId ? t('listening.replay-the-evidence-clip') : t('listening.play-the-evidence-clip') }}
                  </button>
                  <button v-if="activeMaterial?.paragraphs?.length" type="button" class="btn btn-secondary btn-sm"
                    data-reveal-listening-transcript :aria-expanded="blindTranscriptOpen" @click="toggleBlindTranscript">
                    {{ blindTranscriptOpen ? t('listening.hide-transcript') : activeLocation ? t('listening.show-the-evidence-excerpt') : t('listening.show-this-part-s-transcript') }}
                  </button>
                </div>
                <p v-if="blindMaterialNotice" class="listening-practice__status" role="status">{{ blindMaterialNotice }}</p>
                <button v-if="materialError && !activeLocation" class="btn btn-secondary btn-sm" type="button" :disabled="materialLoading"
                  @click="loadStudyMaterial(true)">{{ t('listening.retry-loading-evidence') }}</button>
                <div v-if="wrongQuestionIds.length" class="listening-blind__wrong" role="group" :aria-label="t('listening.incorrect-answers-in-this-part')">
                  <span>{{ t('listening.incorrect-answers-in-this-part') }}</span>
                  <button v-for="id in wrongQuestionIds" :key="id" type="button" class="btn btn-secondary btn-sm" :data-blind-wrong-question="id"
                    :aria-pressed="id === activeQuestionId" @click="selectBlindWrongQuestion(id)">{{ displayMap[id] || id.replace(/^q/i, '') }}</button>
                </div>
              </div>
              <template v-if="transcriptVisible">
              <p v-if="materialError || (missingMaterial && !materialLoading)" class="listening-practice__error" role="status" data-listening-material-warning>
                {{ materialError || missingMaterial }}
                <button type="button" :disabled="materialLoading" @click="loadStudyMaterial(true)">{{ t('listening.retry-missing-material') }}</button>
              </p>
              <p v-if="materialLoading" class="listening-practice__status" role="status">{{ t('listening.loading-review-material') }}</p>
              <p v-if="!materialLoading && !visibleParagraphs.length" class="listening-practice__status">{{ t('listening.no-transcript-is-available-for-this') }}</p>
              <template v-else>
                <div v-for="(paragraph, index) in visibleParagraphs" :key="paragraph.id" class="listening-transcript__paragraph">
                  <p v-if="paragraph.speaker && paragraph.speaker !== visibleParagraphs[index - 1]?.speaker" class="listening-transcript__speaker">{{ paragraph.speaker }}</p>
                  <div v-for="sentence in paragraph.sentences" :key="sentence.id" :data-study-sentence="sentence.id"
                    class="listening-transcript__sentence" :class="{ 'is-located': visibleLocations.includes(sentence.id), 'is-playing': isPlaying(sentence) }">
                    <button v-if="sentence.startSeconds != null && sentence.endSeconds != null" type="button"
                      class="listening-transcript__play" :data-play-sentence="sentence.id"
                      :aria-label="t('listening.play-sentence', { p0: (formatAudioTime(sentence.startSeconds)) })" :title="t('listening.play-sentence', { p0: (formatAudioTime(sentence.startSeconds)) })"
                      @click="playSentence(sentence)">
                      <span aria-hidden="true">▶</span><time>{{ formatAudioTime(sentence.startSeconds) }}</time>
                    </button>
                    <div class="listening-transcript__text">
                      <span data-transcript-english>{{ sentence.text }}</span>
                      <p v-if="showTranslation && sentence.translation" class="listening-transcript__translation">{{ sentence.translation }}</p>
                    </div>
                  </div>
                </div>
              </template>
              </template>
            </div>
          </section>
          <div v-if="reviewMode" id="divider" ref="dividerRef" role="separator" tabindex="0"
            :aria-label="t('listening.adjust-the-transcript-and-question-pane')" aria-orientation="vertical" aria-controls="left right"
            :aria-valuenow="valueNow" aria-valuemin="0" aria-valuemax="100" :class="{ 'is-dragging': dragging }"
            @pointerdown="startDrag" @keydown="handleKeydown"></div>
          <section id="right" class="listening-exam__pane" :aria-label="t('listening.listening-questions-and-explanations')">
            <div v-if="reviewMode" data-tour="listening-review-switch" class="listening-exam__pane-header listening-exam__view-switch" role="group" :aria-label="t('listening.review-sections')">
              <button type="button" data-listening-review-view="questions" :aria-pressed="reviewView === 'questions'" :aria-controls="blindReview ? 'listening-question-content' : undefined"
                @click="setReviewView('questions')">{{ t('listening.questions-2') }}</button>
              <button type="button" data-listening-review-view="answers" :aria-pressed="reviewView === 'answers'" :aria-controls="!blindReview ? 'listening-answer-content' : undefined"
                @click="setReviewView('answers')">{{ t('listening.answers-and-explanations') }}</button>
            </div>
            <p v-if="reviewMode && !blindReview && markedSections.length" class="listening-practice__notice" data-listening-marks-hint>
              {{ t('listening.this-attempt-has-highlights-in-questions') }}
              <button type="button" class="btn btn-secondary btn-sm" @click="openMarkedQuestions">{{ t('listening.view-highlighted-questions') }}</button>
            </p>
            <div class="listening-exam__pane-body" tabindex="0" :aria-label="t('listening.listening-question-and-explanation-content')">
              <p v-if="draftRestored && !reviewMode" class="listening-practice__notice" role="status">{{ t('listening.unsubmitted-draft-restored') }}</p>
              <p v-if="submitError" class="listening-practice__error" role="alert">{{ submitError }}</p>
              <div v-if="!reviewMode || blindReview" id="listening-question-content">
                <ListeningQuestionPane v-if="activeGroups.length" :groups="paneGroups" :display-map="displayMap"
                  :question-only="blindReview" :locked="readOnlyAnswers" @question-input="handleQuestionInput" />
                <p v-else role="status">{{ t('listening.no-questions-are-available-for-this') }}</p>
              </div>
              <div v-else-if="reviewMode && review" id="listening-answer-content">
                <ListeningReviewPanel :groups="activeGroups" :rows="review.rows"
                  :answer-key="payload.answerKey || {}" :explanations="explanationMap" :display-map="displayMap"
                  :material="payload.studyMaterial" :active-question-id="activeQuestionId"
                  @locate-answer="locateAnswer" @show-question="showReviewQuestion" />
              </div>
            </div>
          </section>
        </div>
        <p v-if="!reviewMode" class="listening-practice__progress sr-only" role="status">{{ t('listening.answered') }} {{ answeredCount }} / {{ questionCount }} {{ t('listening.questions') }}</p>
      </template>
    </main>
    <div ref="notesPanel" :inert="busy || undefined" @keydown="handleNotesDialogKeydown">
      <UnifiedNotes v-model:text="notesText" :editor-open="notesPanelOpen" :error="notesError"
        :ready="notesReady" @retry-load="loadReadingNotes"
        @close-editor="closeFloatingPanels" />
    </div>
    <UnifiedSelectionBar v-if="!readOnlyAnswers"
      :visible="selectionToolbarVisible" :position="selectionToolbarStyle" :can-remove="selectionHasMark"
      @hold="keepSelectionToolbar = $event" @highlight="applySelectionHighlight('highlight')"
      @note="applySelectionNote" @remove="removeSelectionHighlight" />
    <ReadingDictionaryBubble v-if="transcriptVisible && dictionaryBubble.visible" :bubble="dictionaryBubble"
      @close="closeDictionaryBubble" @save="saveDictionaryBubbleWord" />
    <dialog v-if="transcriptVisible && visibleParagraphs.length" ref="coreWordDialog"
      class="atlas-paper listening-core-words" aria-labelledby="listening-core-words-title">
      <header>
        <h2 id="listening-core-words-title">{{ t('vocabulary.transcript-vocabulary') }}</h2>
        <button class="btn btn-secondary btn-sm" type="button" @click="coreWordDialog?.close()">{{ t('vocabulary.close') }}</button>
      </header>
      <PassageVocabularyPicker :key="transcriptWordScope" :get-texts="transcriptTexts"
        :excluded="savedTranscriptTerms" :save-words="saveTranscriptTerms" />
    </dialog>
    <ReadingCoachPanel
      v-if="reviewMode && !blindReview && review && !reviewVersionMismatch && isJiufenAsset(props.assetId)"
      :submission="coachSubmission"
      :reading-coach-open="readingCoachOpen"
      :coach-notice="coachNotice"
      :coach-history-failed="coachHistoryFailed"
      :coach-retry-kind="coachRetryKind"
      :coach-adjustments="coachAdjustments"
      :coach-memory-cards="coachMemoryCards"
      :coach-loading="coachLoading"
      :coach-status-text="coachStatusText"
      :selected-context="selectedContext"
      :coach-transcript="coachTranscript"
      :coach-response="coachResponse"
      :coach-remembered="coachRemembered"
      :coach-quick-actions="coachQuickActions"
      :coach-selection-actions="coachSelectionActions"
      :coach-follow-ups="coachFollowUps"
      :coach-feedback="coachFeedback"
      :coach-reaskable-id="coachReaskableId"
      :coach-query="coachQuery"
      :can-ask-coach="canAskCoach"
      @toggle-panel="toggleReadingCoachPanel"
      @update:reading-coach-open="setReadingCoachOpen"
      @clear-selected-context="clearSelectedContext"
      @quick-action="runCoachQuickAction"
      @selection-action="runCoachSelectionAction"
      @follow-up="askCoachFollowUp"
      @feedback="submitCoachFeedback($event.messageId, $event.kind)"
      @reask="reaskCoachMessage"
      @retry="retryCoachQuery"
      @reload-history="reloadCoachHistory"
      @memory-card-confirm="confirmCoachMemoryCard($event.messageId, $event.text)"
      @memory-card-dismiss="dismissCoachMemoryCard($event.messageId)"
      @forget-remembered="forgetRememberedPreference"
      @update:coach-query="coachQuery = $event"
      @refresh-selected-context="refreshSelectedContext"
      @ask="askCoach"
    />

    <SuitePassageNav v-if="suiteNav" :can-prev="!busy && suite.canOpen(suite.index - 1)" :can-next="!busy && suite.canOpen(suite.index + 1)"
      @navigate="direction => openSuitePart(suite.index + (direction === 'prev' ? -1 : 1))" />
    <UnifiedPracticeNav
      :sections="suiteNav ? suite.navSections(activeQuestionOrder) : navSections"
      :part-summaries="suiteNav ? suite.partSummaries : null" :show-exit="suiteNav" :question-order="activeQuestionOrder" :display-map="displayMap"
      :category="`P${suiteNav ? suite.index + 1 : activeSection}`" :has-answer="blindReview ? noAnswer : hasAnswer" :active-question-id="activeQuestionId"
      :review-mode="reviewMode" :answer-comparison="blindReview ? null : answerComparison"
      :is-marked="isMarkedQuestion" :flags-read-only="flagsReadOnly" @toggle-marked-question="toggleMarkedQuestion"
      :submit-disabled="readOnlyAnswers || isPreview"
      :submit-label="submitted ? t('listening.answers-submitted') : isPreview ? t('listening.submission-unavailable') : submitting ? t('listening.submitting') : suite?.simulation && !reviewMode ? t('reading.submit-full-set') : t('listening.submit-answers')"
      :show-reset="canRedo" :reset-label="t('reading.redo-this-passage')" @reset="redoPractice"
      @open-part="openPart" @scroll-to-question="focusQuestion" @submit="submitAnswers" @leave="leaveExam"
    />
  </div>
</template>

<script setup>
import { t } from '../i18n/index.js'
import '@/modules/reading-unified/styles/unified.css'
import '@/modules/practice-reading/styles/host-extras.css'
import ReadingCoachPanel from '@/modules/practice-reading/components/ReadingCoachPanel.vue'
import ReadingDictionaryBubble from '@/modules/practice-reading/components/ReadingDictionaryBubble.vue'
import PassageVocabularyPicker from '@/modules/vocabulary/components/PassageVocabularyPicker.vue'
import { mergeVocabularyWordList } from '@/api/vocabulary-books.js'
import { useReadingHighlights } from '@/modules/practice-reading/useReadingHighlights'
import { useReadingUiPreferences } from '@/modules/practice-reading/useReadingUiPreferences'
import UnifiedNotes from '@/modules/reading-unified/components/UnifiedNotes.vue'
import UnifiedSelectionBar from '@/modules/reading-unified/components/UnifiedSelectionBar.vue'
import { nextTranscriptWord } from '@/modules/practice-listening/transcriptWord.js'
import { vocabularyTerm } from '@/modules/vocabulary/vocabularyTerm.js'
import { useReadingCoach } from '@/modules/practice-reading/useReadingCoach'
import { jiufen, isJiufenAsset } from '@/api/jiufen.js'
import { openNativeUnit } from '../../../../plug/jiufen/library.js'
import { loadLocalCompletedDetail } from '@/api/local-practice-record.js'
import { listAnnotations } from '@/api/enrichment-repository.js'
import { isTauriRuntime } from '@/api/tauri-bridge.js'
import LocalPracticeRecord from '@/components/LocalPracticeRecord.vue'
import { isIdictationListeningPreview } from '@/api/idictation.js'
import { useArticlePlayback } from '../../../../plug/idictation/useArticlePlayback.js'
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref, watch } from 'vue'
import { isNavigationFailure, useRoute, useRouter } from 'vue-router'
import DraftSaveNotice from '@/components/DraftSaveNotice.vue'
import SuiteEndNotice from '@/components/SuiteEndNotice.vue'
import { useDraftSaveQueue } from '@/modules/reading-unified/composables/useDraftSaveQueue.js'
import { useDraftLeaveGuard } from '@/modules/reading-unified/composables/useDraftLeaveGuard.js'
import { createListeningDraftClock, readListeningDraftPosition } from '@/modules/practice-listening/listeningDraftState.js'
import ListeningAudioBar from '@/modules/practice-listening/components/ListeningAudioBar.vue'
import ListeningQuestionPane from '@/modules/practice-listening/components/ListeningQuestionPane.vue'
import ListeningReviewPanel from '@/modules/practice-listening/components/ListeningReviewPanel.vue'
import UnifiedExamHeader from '@/modules/reading-unified/components/UnifiedExamHeader.vue'
import UnifiedOptionsPanel from '@/modules/reading-unified/components/UnifiedOptionsPanel.vue'
import HistoryExitLink from '@/modules/history/components/HistoryExitLink.vue'
import { returnToHistory } from '@/modules/history/return.js'
import ReviewRatingBar from '@/modules/review-queue/ReviewRatingBar.vue'
import UnifiedPracticeNav from '@/modules/reading-unified/components/UnifiedPracticeNav.vue'
import SuitePassageNav from '@/modules/reading-unified/components/SuitePassageNav.vue'
import { projectSuiteHtml } from '@/modules/practice-reading/suiteNumbering.js'
import { suiteReviewLocation } from '@/modules/practice-library/usePracticeSuite.js'
import { useListeningSuite } from '@/modules/practice-listening/useListeningSuite.js'
import { getListeningAssetPayload } from '@/api/listening-repository.js'
import { useListeningAsset } from '@/modules/practice-listening/useListeningAsset.js'
import { useListeningAudio } from '@/modules/practice-listening/useListeningAudio.js'
import { mergeListeningStudyMaterial } from '@/modules/practice-listening/listeningStudyMaterial.js'
import { listeningQuestionLocation } from '@/modules/practice-listening/listeningBlindReview.js'
import {
  advancePracticeLibraryQueue,
  nextPracticeLibraryEntry,
  practiceLibraryQueueQuery
} from '@/modules/practice-library/practiceLibraryQueue.js'
import {
  buildListeningExplanationMap,
  isDraftForAsset,
  mapHistoryDetailToListeningReview,
  useListeningAttempt
} from '@/modules/practice-listening/useListeningAttempt.js'
import { sectionLabel } from '@/modules/practice-listening/listeningTags.js'
import { recordListeningSpelling } from '@/api/vocabulary-books.js'
import { listeningSpellingTerms, loadListeningSpellingLexicon, spellingPayloadFromReceipt } from '@/modules/vocabulary/listeningSpelling.js'
import { useReadingAnswers } from '@/modules/practice-reading/useReadingAnswers'
import { useQuestionTimeline } from '@/modules/practice-reading/useQuestionTimeline'
import { normalizeQuestionId } from '@/modules/practice-reading/readingQuestionIds'
import { useMarkedQuestions } from '@/modules/reading-unified/composables/useMarkedQuestions.js'
import { useNativeAnswerControls } from '@/modules/reading-unified/composables/useNativeAnswerControls.js'
import { useUnifiedDivider } from '@/modules/reading-unified/composables/useUnifiedDivider.js'

const props = defineProps({
  assetId: { type: String, required: true },
  attemptId: { type: String, default: '' },
  // Whole-suite question numbers, and whether the merged suite review hosts this view.
  displayMap: { type: Object, default: null },
  embedded: { type: Boolean, default: false }
})

const route = useRoute()
const router = useRouter()
const optionsOpen = ref(false)
function toggleOptions() {
  optionsOpen.value = !optionsOpen.value
  if (!optionsOpen.value) void nextTick(() => document.getElementById('settings-btn')?.focus())
}
const isPreview = computed(() => isIdictationListeningPreview(props.assetId))

const reviewMode = computed(() => Boolean(props.attemptId) || route.name === 'PracticeListeningReview')
const nextQueuedPractice = computed(() => reviewMode.value
  ? nextPracticeLibraryEntry('listening', route.query, props.assetId)
  : null)
const openingNext = ref(false)
const nextPracticeError = ref('')
const reviewReplay = computed(() => String(route.query?.replay || '') === '1')
const replayNotice = computed(() => route.query?.recovered === '1'
  ? t('listening.the-first-submission-was-recorded-edits')
  : reviewReplay.value ? t('listening.the-repeated-submission-returned-the-original') : '')

async function openNextQueuedPractice() {
  const entry = nextQueuedPractice.value
  if (!entry || openingNext.value) return
  openingNext.value = true
  nextPracticeError.value = ''
  const origin = route.fullPath
  try {
    const target = entry.provider === 'jiufen'
      ? await openNativeUnit(entry)
      : { name: 'PracticeListening', params: { assetId: entry.assetId || entry.id } }
    if (route.fullPath !== origin) return
    const query = advancePracticeLibraryQueue('listening', route.query, entry, target.params.assetId)
    if (isNavigationFailure(await router.push({ ...target, query: { ...target.query, ...query } }))) {
      nextPracticeError.value = t('listening.could-not-open-the-next-listening')
    }
  } catch (failure) {
    nextPracticeError.value = failure?.message || t('listening.could-not-open-the-next-listening')
  } finally {
    openingNext.value = false
  }
}

const loading = ref(true)
const error = ref('')
const submitting = ref(false)
const switching = ref(false)
const leaving = ref(false)
const endingSuite = ref(false)
const busy = computed(() => submitting.value || switching.value || leaving.value || endingSuite.value)
let savedDestination = null
let disposed = false
const suiteNotice = ref('')
const audioStartMs = ref(0)
const submitError = ref('')
const draftRestored = ref(false)
const activeSection = ref(1)
const transcriptWord = ref(null)
const transcriptBodyRef = ref(null)
const coreWordDialog = ref(null)
const savedTranscriptTerms = ref(new Set())
const transcriptWordScope = computed(() => JSON.stringify([props.assetId, props.attemptId, activeSection.value]))
const {
  notesPanel, notesText, notesReady, notesError, notesPanelOpen, toggleNotesPanel, closeFloatingPanels,
  appendReadingNoteQuote,
  handleNotesDialogKeydown, loadReadingNotes, flushReadingNotes
} = useReadingUiPreferences({ assetSource: () => asset.value })
const {
  dictionaryBubble, closeDictionaryBubble, lookupVocabularyAt, saveDictionaryBubbleWord,
  selectionToolbarVisible, selectionToolbarStyle, selectionHasMark, keepSelectionToolbar,
  applySelectionHighlight, applySelectionNote, removeSelectionHighlight, flushHighlightWrites,
  attachHighlightDocumentListeners, detachHighlightDocumentListeners, resetHighlightUiState,
  loadPersistedHighlights, restoreHighlightsFromRecords, highlightSnapshot
} = useReadingHighlights({
  assetIdSource: () => props.assetId,
  getAttemptId: () => attemptId.value,
  ensureAttemptId: () => (attemptId.value ||= listeningAttempt.newAttemptId()),
  onAttemptEnsured: () => draftRestored.value ? undefined : draftQueue.ensureStored(),
  reviewModeSource: () => reviewMode.value,
  dictionaryLookupEnabled: () => reviewMode.value,
  getHighlightScope: () => `listening-${activeSection.value}`,
  appendReadingNoteQuote,
  vocabularyActivity: 'listening',
  lookupRootSource: () => transcriptVisible.value ? transcriptBodyRef.value : null,
  onLookupSelection: range => { transcriptWord.value = transcriptCandidate(transcriptBodyRef.value, range) }
})

watch([activeSection, () => props.assetId, () => props.attemptId], () => {
  transcriptWord.value = null
  savedTranscriptTerms.value = new Set()
  coreWordDialog.value?.close()
  closeDictionaryBubble()
})

function transcriptTexts() {
  return visibleParagraphs.value.flatMap(paragraph => paragraph.sentences.map(sentence => sentence.text))
}

async function saveTranscriptTerms(entries) {
  const sourceScope = transcriptWordScope.value
  const sourceAssetId = props.assetId
  const sourceAttemptId = props.attemptId || attemptId.value || null
  await mergeVocabularyWordList('listening', entries.map(entry => ({ ...entry, sourceAssetId, sourceAttemptId })))
  if (sourceScope === transcriptWordScope.value) {
    savedTranscriptTerms.value = new Set([...savedTranscriptTerms.value, ...entries.map(entry => entry.term.toLowerCase())])
  }
}

// selectionchange covers mouse, keyboard and touch handles alike. Selections made
// elsewhere on the page are none of the transcript's business.
function captureTranscriptWord() {
  const pane = transcriptBodyRef.value
  const selection = window.getSelection()
  if (!pane || !transcriptVisible.value || !selection?.rangeCount) return
  if (!pane.contains(selection.anchorNode)) return
  const collapsed = selection.isCollapsed
  transcriptWord.value = nextTranscriptWord(transcriptWord.value, { type: 'selection', collapsed, candidate: collapsed ? null : transcriptCandidate(pane, selection.getRangeAt(0)) })
}

function transcriptCandidate(pane, range) {
  const ancestor = range.commonAncestorContainer
  const element = ancestor.nodeType === Node.ELEMENT_NODE ? ancestor : ancestor.parentElement
  const sentence = element?.closest('[data-transcript-english]')
  const term = vocabularyTerm(range.toString())
  if (!term || !sentence || !pane.contains(sentence)) return null
  return { term, rect: range.getBoundingClientRect() }
}

function clearTranscriptWordOnClick() {
  const collapsed = !window.getSelection()?.rangeCount || window.getSelection().isCollapsed
  transcriptWord.value = nextTranscriptWord(transcriptWord.value, { type: 'click', collapsed })
}

function lookupTranscriptWord() {
  const selected = transcriptWord.value
  if (transcriptVisible.value && selected) void lookupVocabularyAt(selected.term, selected.rect)
}
const activeQuestionId = ref('')
const onlineAudio = ref(null)
const audioBar = ref(null)
const audioTime = ref(0)
const pendingAudioPosition = ref(null)
const audioPlaying = ref(false)
const materialLoading = ref(false)
const materialError = ref('')
const reviewView = ref('answers')
const blindReview = computed(() => reviewMode.value && reviewView.value === 'questions')
const blindTranscriptOpen = ref(false)
const transcriptVisible = computed(() => reviewMode.value && (!blindReview.value || blindTranscriptOpen.value))
const playedQuestionId = ref('')
const showTranslation = ref(false)
const locatedSentences = ref([])
const review = ref(null)
const localRecord = ref(null)
const reviewVersionMismatch = ref(false)
const reviewLoading = ref(false)
const reviewError = ref('')
const coachSubmission = ref(null)
const coachQuickActions = []
const coachSelectionActions = []
const {
  coachQuery, coachLoading, coachError, coachResponse, coachRemembered, selectedContext,
  readingCoachOpen, canAskCoach, coachStatusText, coachTranscript, coachFollowUps,
  coachFeedback, coachReaskableId, toggleReadingCoachPanel, setReadingCoachOpen, refreshSelectedContext,
  clearSelectedContext, askCoach, askCoachFollowUp, reaskCoachMessage, submitCoachFeedback,
  runCoachQuickAction, runCoachSelectionAction, forgetRememberedPreference,
  hydrateReadingCoachFromSubmission, coachNotice, coachHistoryFailed, coachRetryKind,
  coachAdjustments, coachMemoryCards, retryCoachQuery, reloadCoachHistory,
  confirmCoachMemoryCard, dismissCoachMemoryCard
} = useReadingCoach({
  activity: 'listening',
  submissionSource: () => coachSubmission.value,
  assetIdSource: () => props.assetId,
  setSubmission: value => { coachSubmission.value = value },
  resolveCoachMode: () => 'review',
  readSelectedContext: () => activeQuestionId.value ? {
    scope: 'question', text: t('listening.question-2', { p0: (payload.value?.questionDisplayMap?.[activeQuestionId.value] || activeQuestionId.value) }),
    questionIds: [activeQuestionId.value],
    questionNumbers: [payload.value?.questionDisplayMap?.[activeQuestionId.value] || activeQuestionId.value.replace('q', '')]
  } : null,
  getDisplayLabel: id => payload.value?.questionDisplayMap?.[id] || id,
  formatReviewAnswer: value => Array.isArray(value) ? value.join(', ') : String(value ?? '')
})
// The merged review passes `embedded` and runs its own navigation, so it needs no suite.
const suiteId = String(route.query?.suiteSessionId || '').trim()
const suite = suiteId && !props.embedded ? reactive(useListeningSuite({
  suiteId,
  assetId: () => props.assetId,
  reviewMode: () => reviewMode.value,
  ready: () => !loading.value && !error.value && Boolean(payload.value),
  onExpired: () => submitSuite({ auto: true })
})) : null
// History wins, then the set being answered, then the library: the same order as reading.
const exitRoute = suiteId
  ? { name: 'PracticeReadingSuite', params: { sessionId: suiteId } }
  : { name: 'ListeningLibrary' }
const exitLabel = t(suiteId ? 'reading.back-to-the-set' : 'listening.back-to-the-listening-library')
const canRedo = computed(() => reviewMode.value && !props.embedded && !suiteId)
// The route carries nothing of the reviewed attempt, so this starts a fresh one.
function redoPractice() {
  return router.replace({ name: 'PracticeListening', params: { assetId: props.assetId }, query: practiceLibraryQueueQuery(route.query) })
}
const singleClock = createListeningDraftClock()
// A suite is timed by the suite clock, so pausing the draft pauses that too.
const draftClock = !suite || reviewMode.value ? singleClock : {
  ...singleClock,
  pause() {
    const wasRunning = suite.timer.timerRunning
    suite.timer.stopPracticeTimer()
    singleClock.pause()
    return wasRunning
  },
  start() {
    suite.timer.startPracticeTimer()
    singleClock.start()
  }
}
const committedReview = ref(null)
const submitted = computed(() => Boolean(committedReview.value))
const openingReview = ref(false)
const reviewNavigationFailed = ref(false)
// A classic suite goes on to its next part, not to a review.
const nextPartPending = computed(() => committedReview.value?.name === 'PracticeListening')
const playOnce = computed(() => Boolean(suite && !reviewMode.value && suite.simulation))
const submitFailed = ref(false)
const suiteEndable = computed(() => Boolean(suite && !suite.outdated && !reviewMode.value && suite.active
  && (suite.sentLocked || submitFailed.value)))
const suiteNav = computed(() => Boolean(!loading.value && !error.value && suite?.session && suite.index >= 0))
const suiteTimed = computed(() => Boolean(suite && !reviewMode.value && suite.timer.suiteTimerReady))
if (suite) watch(() => suite.outdated, changed => {
  if (changed) {
    draftClock.pause()
    pauseDraftPlayback()
  }
})
const suitePaused = computed(() => suiteTimed.value && !suite.outdated && !suite.timer.timerRunning && !suite.sentLocked && !loading.value
  && Boolean(payload.value) && !submitting.value && !switching.value && !submitted.value)
// The final explicit save must still run while input and background writes are frozen.
const readOnlyAnswers = computed(() => busy.value || !canWriteDraft()
  || Boolean(suite && (!suite.timer.timerRunning || suite.timer.timerExpired)))
const { shellRef, dividerRef, dragging, valueNow, startDrag, handleKeydown } = useUnifiedDivider()

const {
  asset,
  payload,
  error: assetError,
  loadListeningAsset,
  clearListeningAsset
} = useListeningAsset()
const {
  audioUrl,
  loading: audioLoading,
  error: audioError,
  loadAudio
} = useListeningAudio()
const activeAudioUrl = computed(() => isJiufenAsset(props.assetId)
  ? onlineAudio.value?.[activeSection.value] || ''
  : audioUrl.value)
const listeningAttempt = useListeningAttempt()
const previewPlayback = useArticlePlayback()
const previewSource = ref(null)
const previewPartTracks = computed(() => previewSource.value?.trackIds)
const previewTrack = computed(() => previewPartTracks.value?.[activeSection.value] || previewSource.value?.trackId || '')
const previewAudioError = computed(() => previewTrack.value
  ? previewPlayback.error.value || previewPlayback.state.value?.error || ''
  : t('listening.this-test-has-no-playable-recording'))
const sourcePlayback = computed(() => {
  if (!isPreview.value || !previewTrack.value) return null
  const state = previewPlayback.state.value?.mediaId === previewTrack.value ? previewPlayback.state.value : null
  return {
    state,
    toggle: () => state && state.currentTime < state.duration - 0.02
      ? previewPlayback.toggle() : previewPlayback.play(previewTrack.value),
    seek: previewPlayback.seek,
    volume: previewPlayback.changeVolume
  }
})

const attemptId = ref(String(props.attemptId || '').trim())
let draftKey = ''
let submitKey = ''
let hydrating = false
let audioCheckpoint = 0
const draftQueue = useDraftSaveQueue(saveDraftNow)
const { error: draftError, saving: draftSaving } = draftQueue

// The ledger stores changeCount / visitCount / elapsedMs / firstTryCorrect per
// question. A page that submits an empty timeline makes all four zero, so the
// same tracker the reading page uses owns this state here too.
const timeline = useQuestionTimeline({
  payloadSource: () => payload.value,
  readOnlySource: () => readOnlyAnswers.value,
  elapsedClock: draftClock.elapsed,
  onTextCommit: scheduleDraftSave,
  getRawAnswer: (questionId) => getRawAnswer(questionId),
  getDisplayLabel: (questionId) => String(
    payload.value?.questionDisplayMap?.[questionId] || String(questionId || '').replace(/^q/i, '')
  )
})

const flagsReadOnly = readOnlyAnswers
const { isMarkedQuestion, toggleMarkedQuestion, restoreMarkedQuestions } = useMarkedQuestions({
  normalizeId: normalizeQuestionId,
  markedQuestions: timeline.markedQuestions,
  isReadOnly: () => flagsReadOnly.value,
  onUserChange: scheduleDraftSave
})

const {
  questionOrder,
  answeredCount,
  hasAnswer,
  initializeAnswers,
  assignAnswer,
  setAnswer,
  getRawAnswer,
  getAnswerEntries,
  snapshotAnswers
} = useReadingAnswers({
  payloadSource: () => payload.value,
  readOnlySource: () => readOnlyAnswers.value,
  onTrack: timeline.recordAnswerTimeline,
  onMutate: (_questionId, _value, metadata) => {
    if (!hydrating && metadata?.changed) {
      scheduleDraftSave()
    }
  }
})

const nativeControls = useNativeAnswerControls({
  payloadSource: () => payload.value,
  readOnlySource: () => readOnlyAnswers.value,
  getInteraction: (questionId) => payload.value?.interactionModel?.[questionId] || null,
  getRawAnswer,
  getAnswerEntries,
  setAnswer,
  isDragDropControl: () => false,
  syncDropzoneControl: () => {},
  onAnswerInput: (questionIds) => {
    questionIds.forEach((questionId) => timeline.recordQuestionVisit(questionId))
    if (!hydrating) scheduleDraftSave()
  }
})

const pageTitle = computed(() => review.value?.title || asset.value?.title || t('listening.listening-practice'))
const questionCount = computed(() => Number(payload.value?.questionCount) || questionOrder.value.length || 0)
const suiteDisplayMap = computed(() => props.displayMap || suite?.passage?.displayMap || null)
const displayMap = computed(() => suiteDisplayMap.value || payload.value?.questionDisplayMap || {})
const durationSeconds = computed(() => Number(asset.value?.durationSeconds) || 0)
const explanationMap = computed(() => buildListeningExplanationMap(payload.value?.reviewExplanations))
const activeMaterial = computed(() => payload.value?.studyMaterial?.parts?.find(part => Number(part.section) === activeSection.value))
const activeLocation = computed(() => listeningQuestionLocation(payload.value?.studyMaterial, activeQuestionId.value, activeSection.value))
const visibleParagraphs = computed(() => (blindReview.value ? activeLocation.value?.paragraphs : null) || activeMaterial.value?.paragraphs || [])
const visibleLocations = computed(() => blindReview.value ? activeLocation.value?.sentenceIds || [] : locatedSentences.value)
const hasTranslation = computed(() => visibleParagraphs.value.some(paragraph => paragraph.sentences.some(sentence => sentence.translation)))
const supportsClipReview = computed(() => isJiufenAsset(props.assetId)
  || Object.values(payload.value?.studyMaterial?.questions || {}).some(location => location?.sentenceIds?.length))
const canPlayLocation = computed(() => Boolean(activeLocation.value?.range && activeAudioUrl.value && !audioLoading.value && !audioError.value))
const blindMaterialNotice = computed(() => {
  if (materialLoading.value || reviewLoading.value) return t('listening.loading-evidence')
  if (materialError.value && !activeLocation.value) return t('listening.could-not-load-the-evidence')
  if (!supportsClipReview.value) return t('listening.no-transcript-evidence-is-available-for')
  if (!activeLocation.value) return activeAudioUrl.value ? t('listening.no-evidence-location-is-available-you') : t('listening.no-evidence-location-is-available-for')
  if (!activeLocation.value.range) return t('listening.an-excerpt-is-available-without-clip')
  if (audioLoading.value) return t('listening.loading-this-part-s-recording')
  if (!activeAudioUrl.value || audioError.value) return t('listening.this-part-s-recording-is-temporarily')
  return ''
})
const missingMaterial = computed(() => {
  const missing = payload.value?.studyMaterial?.missing
  const labels = []
  if (missing?.translationParts?.length) labels.push(t('listening.translations-for-parts', { p0: (missing.translationParts.length) }))
  if (missing?.analysisQuestions?.length) labels.push(t('listening.explanations-for-questions', { p0: (missing.analysisQuestions.length) }))
  return labels.length ? t('listening.still-missing', { p0: (labels.join(t('listening.material-separator'))) }) : ''
})

async function loadStudyMaterial(retryMissing = false) {
  if (!isJiufenAsset(props.assetId) || !reviewMode.value || materialLoading.value || !payload.value) return
  const id = props.assetId
  const attempt = props.attemptId
  const currentPayload = payload.value
  const active = () => props.assetId === id && props.attemptId === attempt && payload.value === currentPayload
  materialError.value = ''
  materialLoading.value = true
  try {
    const material = await jiufen.studyMaterial(id, 'listening', attempt, retryMissing)
    if (active()) currentPayload.studyMaterial = mergeListeningStudyMaterial(currentPayload.studyMaterial, material)
  } catch (failure) {
    if (active()) materialError.value = failure?.message || String(failure)
  } finally {
    if (active()) materialLoading.value = false
  }
}

function isPlaying(sentence) {
  return audioPlaying.value && sentence.startSeconds != null && sentence.endSeconds != null
    && audioTime.value >= sentence.startSeconds && audioTime.value < sentence.endSeconds
}

function formatAudioTime(value) {
  const seconds = Math.max(0, Math.floor(Number(value) || 0))
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`
}

function playSentence(sentence) {
  return audioBar.value?.playSegment(sentence.startSeconds, sentence.endSeconds, activeAudioUrl.value)
}

function hideBlindTranscript() {
  blindTranscriptOpen.value = false
  showTranslation.value = false
  transcriptWord.value = null
  closeDictionaryBubble()
}

function setReviewView(view) {
  if (reviewView.value === view) return
  audioBar.value?.stopSegment()
  playedQuestionId.value = ''
  hideBlindTranscript()
  if (view === 'questions') setReadingCoachOpen(false)
  reviewView.value = view
}

function toggleBlindTranscript() {
  if (blindTranscriptOpen.value) hideBlindTranscript()
  else blindTranscriptOpen.value = true
}

async function playQuestionLocation() {
  if (!blindReview.value || !canPlayLocation.value) return
  const questionId = activeQuestionId.value
  const section = activeSection.value
  const url = activeAudioUrl.value
  const { start, end } = activeLocation.value.range
  const played = await audioBar.value?.playSegment(start, end, url)
  if (played && blindReview.value && activeQuestionId.value === questionId && activeSection.value === section
    && activeAudioUrl.value === url) playedQuestionId.value = questionId
}

async function locateAnswer(questionId) {
  const location = payload.value?.studyMaterial?.questions?.[questionId]
  const part = payload.value?.studyMaterial?.parts?.find(part => part.id === location?.partId)
  if (!part) return
  await selectSection(Number(part.section))
  activeQuestionId.value = questionId
  locatedSentences.value = location.sentenceIds || []
  await nextTick()
  const target = [...document.querySelectorAll('[data-study-sentence]')]
    .find(node => locatedSentences.value.includes(node.dataset.studySentence))
  target?.scrollIntoView({ behavior: 'smooth', block: 'center' })
}
const headerMeta = computed(() => {
  const labels = activeQuestionOrder.value.map(id => displayMap.value[id] || id.replace(/^q/i, ''))
  if (!labels.length) return ''
  const range = labels.length > 1 ? `${labels[0]}–${labels.at(-1)}` : labels[0]
  return reviewMode.value ? t('listening.questions-listening-review', { p0: (range) }) : `Listen and answer questions ${range}.`
})

const sectionCounts = computed(() => {
  const counts = new Map()
  for (const group of payload.value?.questionGroups || []) {
    const section = Number(group?.section)
    if (!section) continue
    const count = Array.isArray(group?.questionIds) ? group.questionIds.length : 0
    counts.set(section, (counts.get(section) || 0) + count)
  }
  return counts
})
const sectionNav = computed(() => [1, 2, 3, 4].map((section) => ({
  section,
  label: sectionLabel(section),
  count: sectionCounts.value.get(section) || 0,
  disabled: !(sectionCounts.value.get(section) > 0)
})).filter(entry => sectionCounts.value.size !== 1 || !entry.disabled))
const activeGroups = computed(() => (payload.value?.questionGroups || [])
  .filter((group) => Number(group?.section) === activeSection.value))
const activeQuestionOrder = computed(() => activeGroups.value.flatMap(group => group.questionIds || []))
// Display only: ids and input names keep the paper's own numbering.
const paneGroups = computed(() => {
  if (!suiteDisplayMap.value) return activeGroups.value
  const project = (html, body) => projectSuiteHtml(html, payload.value.questionDisplayMap, suiteDisplayMap.value, body)
  return activeGroups.value.map(group => ({ ...group, leadHtml: project(group.leadHtml), bodyHtml: project(group.bodyHtml, true) }))
})
const navSections = computed(() => sectionNav.value.map(item => ({
  section: item.section,
  questionIds: (payload.value?.questionGroups || [])
    .filter(group => Number(group.section) === item.section)
    .flatMap(group => group.questionIds || [])
})))
const answerComparison = computed(() => Object.fromEntries(
  (review.value?.rows || []).map(row => [row.questionId, { ...row, correctAnswer: payload.value?.answerKey?.[row.questionId] }])
))
const wrongQuestionIds = computed(() => activeQuestionOrder.value.filter(id => answerComparison.value[id]?.isCorrect === false))
const noAnswer = () => false

watch([activeQuestionId, activeSection], () => {
  if (!blindReview.value) return
  audioBar.value?.stopSegment()
  playedQuestionId.value = ''
  hideBlindTranscript()
}, { flush: 'sync' })

async function focusQuestion(questionId) {
  activeQuestionId.value = questionId
  if (!readOnlyAnswers.value) {
    timeline.recordQuestionVisit(questionId)
    scheduleDraftSave()
  }
  await nextTick()
  if (reviewMode.value && reviewView.value === 'answers') {
    document.querySelector(`[data-review-question-id="${questionId}"]`)?.scrollIntoView({ block: 'start', behavior: 'smooth' })
    return
  }
  scrollToPracticeQuestion(questionId, !reviewMode.value)
}

function scrollToPracticeQuestion(questionId, focus = false) {
  const control = Array.from(document.querySelectorAll('#question-groups [name]'))
    .find(node => nativeControls.resolveNativeQuestionIds(node).includes(questionId))
  control?.scrollIntoView({ block: 'center', behavior: focus ? 'smooth' : 'instant' })
  if (focus) control?.focus({ preventScroll: true })
}

async function showReviewQuestion(questionId) {
  setReviewView('questions')
  await focusQuestion(questionId)
}

function selectBlindWrongQuestion(questionId) {
  if (!blindReview.value || !wrongQuestionIds.value.includes(questionId)) return
  void focusQuestion(questionId)
  void playQuestionLocation()
}

async function focusReviewRouteQuestion() {
  if (loading.value || error.value || !reviewMode.value || typeof route.query.question !== 'string') return
  const id = route.query.question
  const section = navSections.value.find(item => item.questionIds.includes(id))
  if (!section) return
  await selectSection(section.section)
  await focusQuestion(id)
}

watch(() => route.query.question, focusReviewRouteQuestion)

function firstPresentSection() {
  const count = sectionCounts.value.get(1) || 0
  if (count > 0) return 1
  const present = [...sectionCounts.value.keys()].sort((left, right) => left - right)[0]
  return present || 1
}

function sectionFirstQuestion(section) {
  for (const group of payload.value?.questionGroups || []) {
    if (Number(group?.section) !== section) continue
    const first = Array.isArray(group?.questionIds) ? String(group.questionIds[0] || '') : ''
    if (first) return first
  }
  return ''
}

function syncDomAnswers() {
  if (!reviewMode.value) nativeControls.syncDomAnswers()
}

// Initial hydration may take place behind a pause cover. Native controls
// remember their individual disabled state even after the fieldset is unlocked.
watch(readOnlyAnswers, locked => { if (!locked) syncDomAnswers() }, { flush: 'post' })

async function selectSection(section) {
  const target = sectionNav.value.find((entry) => entry.section === section)
  if (!target || target.disabled) return
  if (section !== activeSection.value && !await flushHighlightWrites()) {
    submitError.value = t('reading.highlights-and-selection-notes-haven-t')
    return
  }
  // Opening a section is navigation: it ends the previous question's elapsed
  // clock and starts the section's first question, exactly like scrolling to a
  // question on the reading page.
  const firstQuestion = sectionFirstQuestion(section)
  activeQuestionId.value = firstQuestion
  if (firstQuestion && !readOnlyAnswers.value) timeline.recordQuestionVisit(firstQuestion)
  if (section === activeSection.value) {
    scheduleDraftSave()
    return
  }
  if (previewPartTracks.value && (previewPartTracks.value[section] || previewSource.value?.trackId || '') !== previewTrack.value) {
    previewPlayback.suspend()
  }
  if (isJiufenAsset(props.assetId) && (onlineAudio.value?.[section] || '') !== activeAudioUrl.value) {
    audioBar.value?.pauseAtCurrentPosition()
    pendingAudioPosition.value = null
    audioTime.value = 0
    audioCheckpoint = 0
  } else audioBar.value?.stopSegment()
  activeSection.value = section
  scheduleDraftSave()
  locatedSentences.value = []
  void nextTick(() => {
    syncDomAnswers()
    document.querySelectorAll('.listening-exam__pane-body').forEach(pane => { pane.scrollTop = 0 })
  })
}

function handleQuestionInput(event) {
  if (readOnlyAnswers.value) return
  if (event.type !== 'focusout' && event.type !== 'keydown') {
    activeQuestionId.value = nativeControls.resolveNativeQuestionIds(event.target)[0] || activeQuestionId.value
  }
  nativeControls.handleQuestionInput(event)
}

function scheduleDraftSave() {
  if (!busy.value && !hydrating && canWriteDraft()) draftQueue.schedule()
}

function canWriteDraft() {
  if (disposed || loading.value || error.value || reviewMode.value || submitted.value) return false
  if (suite && (suite.outdated || !suite.timer.suiteTimerReady || suite.partSubmitted || suite.sentLocked || !suite.active)) return false
  return Boolean(payload.value && asset.value?.id)
}

function handleAudioTime(seconds) {
  // A play-once recording reports through `progress` instead.
  if (playOnce.value || pendingAudioPosition.value != null) return
  audioTime.value = seconds
  if (Math.abs(seconds - audioCheckpoint) >= 5) scheduleDraftSave()
}

function handleAudioPlaying(playing) {
  const wasPlaying = audioPlaying.value
  audioPlaying.value = playing
  if (wasPlaying && !playing) scheduleDraftSave()
}

function completeAudioRestore(seconds) {
  pendingAudioPosition.value = null
  audioTime.value = seconds
  audioCheckpoint = seconds
}

function pauseDraftPlayback() {
  const position = audioBar.value?.pauseAtCurrentPosition()
  if (Number.isFinite(position) && pendingAudioPosition.value == null) audioTime.value = position
}

function draftPosition() {
  const seconds = pendingAudioPosition.value ?? audioTime.value
  return {
    part: activeSection.value,
    questionId: activeQuestionOrder.value.includes(activeQuestionId.value) ? activeQuestionId.value : null,
    audioPositionMs: Math.min(86_400_000, Math.max(0, Math.round(seconds * 1000) || 0))
  }
}

async function saveDraftNow() {
  if (!canWriteDraft()) return
  if (!attemptId.value) attemptId.value = listeningAttempt.newAttemptId()
  if (!draftKey) draftKey = listeningAttempt.newIdempotencyKey('draft')
  // Flush first: the open question's elapsed time belongs to this save.
  timeline.flushActiveQuestionVisit()
  const draft = { ...submitDraft(), attemptId: attemptId.value }
  const position = draftPosition()
  audioCheckpoint = position.audioPositionMs / 1000
  if (suite) return suite.save({ ...draft, position, idempotencyKey: draftKey })
  await listeningAttempt.persistDraft({
    ...draft, timerSnapshot: draftClock.snapshot(), resumePosition: position, idempotencyKey: draftKey
  })
}

async function restoreDraft(savedDraft = null, suiteSessionId = '') {
  const draft = savedDraft || await listeningAttempt.fetchOpenDraft(props.assetId, suiteSessionId || undefined)
  if (!draft && !(suiteSessionId && suite.entry?.attemptId)) return
  if (!isDraftForAsset(draft, props.assetId) || (suiteSessionId && draft.id !== suite.attemptId)) {
    throw new Error(t('listening.this-draft-no-longer-exists-return'))
  }
  attemptId.value = String(draft.id || '').trim()
  draftClock.restore(Number(draft.durationMs))
  const position = readListeningDraftPosition(draft.resumePosition, payload.value?.questionGroups)
  if (position) {
    activeSection.value = position.section
    activeQuestionId.value = position.questionId
    pendingAudioPosition.value = position.audioSeconds > 0 ? position.audioSeconds : null
    audioCheckpoint = position.audioSeconds
  }
  draftRestored.value = true
  hydrating = true
  try {
    // Restore the timeline before answers: assigning a hydrated answer must
    // never look like a learner edit, and the saved change/visit counts own
    // that question from here on.
    const answers = draft.answers || []
    timeline.hydrateFromDraftAnswers(answers, draft.timelineState)
    for (const entry of answers) {
      const questionId = String(entry?.questionId ?? entry?.question_id ?? '').trim()
      if (!questionId) continue
      const answer = entry.answer
      if (answer == null || answer === '') continue
      assignAnswer(questionId, answer)
    }
  } finally {
    hydrating = false
  }
}

async function loadReview(savedDetail = null) {
  if (!reviewMode.value || reviewLoading.value) return
  reviewLoading.value = true
  reviewError.value = ''
  try {
    const detail = savedDetail || await listeningAttempt.fetchReviewDetail(props.attemptId)
    const mapped = mapHistoryDetailToListeningReview(detail)
    if (mapped.assetId && mapped.assetId !== props.assetId) {
      throw new Error(t('listening.the-review-does-not-match-this'))
    }
    review.value = mapped
    restoreMarkedQuestions(mapped.rows.filter(row => row.marked).map(row => row.questionId))
    Object.entries(mapped.answers).forEach(([id, answer]) => assignAnswer(id, answer))
    await nextTick()
    syncDomAnswers()
    if (isJiufenAsset(props.assetId)) {
      const currentPayload = payload.value
      const { studyMaterial, ...official } = await jiufen.review(props.assetId, props.attemptId)
      if (payload.value !== currentPayload) return
      Object.assign(currentPayload, official)
      if (studyMaterial) {
        currentPayload.studyMaterial = mergeListeningStudyMaterial(currentPayload.studyMaterial, studyMaterial)
      }
      coachSubmission.value = { ...mapped, sessionId: props.attemptId, examId: props.assetId,
        answerComparison: Object.fromEntries(mapped.rows.map(row => [row.questionId, row])) }
      hydrateReadingCoachFromSubmission(coachSubmission.value)
    }
    await collectSpellingWords(mapped).catch(error => console.warn('收集听力错词失败:', error))
  } catch (loadError) {
    console.warn('加载听力复盘记录失败:', loadError)
    const message = loadError?.message || String(loadError)
    reviewError.value = review.value
      ? t('listening.official-review-material-is-unavailable-local', { p0: (message) })
      : t('listening.could-not-load-the-review', { p0: (message) })
  } finally {
    reviewLoading.value = false
  }
}

async function collectSpellingWords(submission, gradedPayload = payload.value) {
  if (!submission.rows.some(row => row.isCorrect === false && row.userAnswer)) return
  const entries = listeningSpellingTerms(submission.rows, gradedPayload, await loadListeningSpellingLexicon())
  if (entries.length) await recordListeningSpelling(submission.attemptId, entries)
}

async function submitAnswers() {
  if (route.query.suiteSessionId) return submitSuite()
  if (isPreview.value || readOnlyAnswers.value) return
  timeline.commitPendingText()
  submitting.value = true
  submitError.value = ''
  const wasRunning = draftClock.pause()
  try {
    pauseDraftPlayback()
    if (!await draftQueue.save()) return
    if (!await flushListeningEdits()) return
    if (!attemptId.value) attemptId.value = listeningAttempt.newAttemptId()
    if (!submitKey) submitKey = listeningAttempt.newIdempotencyKey('submit')
    // Flush first: the open question's elapsed time belongs to this submit.
    timeline.flushActiveQuestionVisit()
    const { submission, raw } = await listeningAttempt.submit({
      ...submitDraft(),
      attemptId: attemptId.value,
      durationMs: draftClock.elapsed(),
      idempotencyKey: submitKey
    })
    if (!submission.attemptId) {
      throw new Error(t('listening.no-attempt-id-was-returned-with'))
    }
    committedReview.value = {
      name: 'PracticeListeningReview',
      params: { assetId: asset.value.id, attemptId: submission.attemptId },
      query: { ...practiceLibraryQueueQuery(route.query), ...(submission.idempotentReplay ? { replay: '1' } : {}), ...(submission.recoveredDraftId ? { recovered: '1' } : {}) }
    }
    void Promise.resolve().then(() => {
      const gradedPayload = spellingPayloadFromReceipt(payload.value, raw)
      if (gradedPayload) return collectSpellingWords(submission, gradedPayload)
    })
      .catch(error => console.warn('收集听力错词失败:', error))
  } catch (submitFailure) {
    console.warn('提交听力作答失败:', submitFailure)
    submitError.value = submitFailure?.message
      ? t('listening.submission-failed', { p0: (submitFailure.message) })
      : t('listening.submission-failed-try-again-later')
  } finally {
    submitting.value = false
    if (!submitted.value && wasRunning) draftClock.start()
  }
  if (committedReview.value) await openCommittedReview()
}

async function openCommittedReview() {
  if (!committedReview.value || openingReview.value) return
  openingReview.value = true
  reviewNavigationFailed.value = false
  try {
    reviewNavigationFailed.value = isNavigationFailure(await router.replace(committedReview.value))
  } catch (navigationError) {
    console.warn('打开已交卷的听力复盘失败:', navigationError)
    reviewNavigationFailed.value = true
  } finally {
    openingReview.value = false
  }
}

function submitDraft() {
  return {
    assetId: asset.value.id,
    assetRevision: asset.value.schemaVersion,
    assetFingerprint: asset.value.fingerprint,
    answers: snapshotAnswers(),
    markedQuestions: timeline.markedQuestions.value.slice(),
    questionTimeline: timeline.buildPersistedQuestionTimeline(),
    titleSnapshot: pageTitle.value
  }
}

async function submitSuite({ auto = false } = {}) {
  if (!suite?.active || suite.outdated || !suiteNav.value || reviewMode.value || busy.value || submitted.value) return
  timeline.commitPendingText()
  submitting.value = true
  submitError.value = ''
  submitFailed.value = false
  const wasRunning = draftClock.pause()
  let sent = false
  try {
    pauseDraftPlayback()
    // The host grades what is saved, so nothing is sent before the draft is written.
    if (canWriteDraft() && !await draftQueue.save()) return
    if (!await flushListeningEdits()) return
    const open = suite.unanswered()
    if (!auto && !suite.sentLocked && open && !window.confirm(t('listening.suite-unanswered', { p0: open }))) return
    timeline.flushActiveQuestionVisit()
    sent = true
    const failed = await suite.grade()
    if (failed) {
      submitFailed.value = true
      submitError.value = t('reading.suite-part-submit-failed', { p0: failed.category, p1: failed.message })
      return
    }
    committedReview.value = suite.afterSubmit()
    // A simulation reveals nothing until every part is graded.
    const graded = suite.simulation ? suite.session.sequence : [suite.entry]
    void collectSuiteSpelling(graded)
  } catch (failure) {
    console.warn('提交听力套题失败:', failure)
    submitFailed.value = true
    submitError.value = t('listening.submission-failed', { p0: failure?.message || String(failure) })
  } finally {
    submitting.value = false
    // As in reading, a suite that was sent and failed stays stopped until resumed.
    if (!sent && !suite.outdated && !suite.sentLocked && !suite.timer.timerExpired && wasRunning) draftClock.start()
  }
  if (committedReview.value) await openCommittedReview()
}

async function endListeningSuite() {
  if (busy.value || !suiteEndable.value) return
  endingSuite.value = true
  submitError.value = ''
  try {
    if (!await flushListeningEdits()) return
    if (canWriteDraft() && !await draftQueue.save()) return
    if (!await suite.end(message => window.confirm(message))) return
  } catch (failure) {
    submitError.value = t('reading.could-not-end-the-set', { p0: failure?.message || String(failure) })
  } finally {
    endingSuite.value = false
  }
  if (!suite.active) await router.replace({ name: 'PracticeReadingSuite', params: { sessionId: suiteId } })
}

async function collectSuiteSpelling(entries) {
  for (const entry of entries) {
    try {
      const graded = mapHistoryDetailToListeningReview(await listeningAttempt.fetchReviewDetail(entry.attemptId))
      const paper = await getListeningAssetPayload(entry.assetId)
      const official = isJiufenAsset(entry.assetId) ? await jiufen.review(entry.assetId, entry.attemptId) : {}
      await collectSpellingWords(graded, { ...paper, ...official })
    } catch (failure) {
      console.warn('收集听力错词失败:', failure)
    }
  }
}

function openPart(part) {
  if (busy.value || loading.value || error.value || submitted.value) return
  if (!suiteNav.value) return selectSection(part)
  // The part header sends its number, a question of another part sends its link.
  return typeof part === 'number' ? openSuitePart(part - 1) : openSuitePart(part.index, part.questionId)
}

// Same order as reading: save, record the position, then leave. A failed save stays.
async function openSuitePart(target, questionId) {
  if (!suiteNav.value || busy.value || submitted.value || target === suite.index || !suite.canOpen(target)) return
  if (!reviewMode.value) timeline.commitPendingText()
  switching.value = true
  submitError.value = ''
  const toReview = suite.sequence[target].status === 'submitted'
  const wasRunning = suite.timer.timerRunning
  let left = false
  try {
    if (!await flushListeningEdits()) return
    pauseDraftPlayback()
    // As in reading: time spent looking at a sent part is not suite time.
    if (toReview) suite.timer.stopPracticeTimer()
    if (canWriteDraft() && !await draftQueue.save()) return
    const location = await suite.switchPart(target, questionId, reviewMode.value ? null : draftPosition(), wasRunning || reviewMode.value)
    if (!location) return
    savedDestination = location
    const navigation = reviewMode.value ? router.push(location) : router.replace(location)
    left = !isNavigationFailure(await navigation)
  } catch (failure) {
    submitError.value = failure?.message || String(failure)
  } finally {
    savedDestination = null
    if (toReview && wasRunning && !left && !suite.outdated) suite.timer.startPracticeTimer()
    switching.value = false
  }
}

function leaveExam() {
  if (!returnToHistory(router, route)) return router.push(exitRoute)
}

function toggleSuiteTimer() {
  if (!suiteTimed.value || suite.timer.timerExpired || busy.value || !canWriteDraft()) return
  suite.timer.toggleTimer()
  void draftQueue.save()
}

function handleAudioProgress({ audioPositionMs, immediate, trackKey }) {
  if (!suite || trackKey !== suite.attemptId) return
  audioTime.value = audioPositionMs / 1000
  // Submitting and switching save the draft themselves.
  if (!immediate) scheduleDraftSave()
  else if (!busy.value && canWriteDraft()) void draftQueue.save()
}

// Resolves to where this part has to go instead, or null to stay.
async function enterSuite() {
  if (!suite) return null
  if (reviewMode.value) {
    await suite.load().catch(failure => console.warn('加载听力套题失败:', failure))
    return null
  }
  await suite.load()
  return suite.redirect()
}

// The suite keeps the audio position, the draft keeps the open question.
function restoreSuitePosition() {
  const position = readListeningDraftPosition(suite.passage?.position, payload.value?.questionGroups)
  if (position) {
    activeSection.value = position.section
    activeQuestionId.value = position.questionId
    audioTime.value = audioCheckpoint = position.audioSeconds
    pendingAudioPosition.value = position.audioSeconds || null
  }
  audioStartMs.value = Math.round((position?.audioSeconds ?? pendingAudioPosition.value ?? 0) * 1000)
  // The play-once bar restores from `start-at-ms` and never reports `position-restored`.
  if (playOnce.value) {
    audioTime.value = audioStartMs.value / 1000
    pendingAudioPosition.value = null
  }
}

function beginSuiteClock() {
  const { suiteStart, suiteContinue, suiteRepeated, question } = route.query
  // A clock saved as running keeps running; a paused one reopens paused.
  suite.timer.applySuiteTimerState(suite.session.workflow?.elapsedMs,
    !suite.sentLocked && (suiteStart === '1' || suiteContinue === '1' || suite.session.timer.running))
  // The saved clock may still say running; on a sent part it stands still.
  if (suite.sentLocked) suite.timer.stopPracticeTimer()
  if (suite.timer.timerRunning) singleClock.start()
  else singleClock.pause()
  const repeated = String(suiteRepeated || '').split(',').filter(part => /^P[1-4]$/.test(part))
  if (suiteStart === '1' && repeated.length) suiteNotice.value = t('listening.suite-repeated', { p0: repeated.join(' / ') })
  if (typeof question === 'string') void focusQuestion(question)
  if (suiteStart || suiteContinue) {
    void router.replace({ query: { ...route.query, suiteStart: undefined, suiteContinue: undefined, suiteRepeated: undefined } })
  }
}

function formatDurationMs(value) {
  const totalSeconds = Math.max(0, Math.round((Number(value) || 0) / 1000))
  const minutes = Math.floor(totalSeconds / 60)
  const rest = totalSeconds % 60
  return minutes > 0 ? t('listening.m-s', { p0: (minutes), p1: (rest) }) : t('listening.s', { p0: (rest) })
}

function retryPracticeAudio(seconds) {
  // A preview plays through its source: nothing would ever report the position restored.
  if (!isPreview.value && !playOnce.value && canWriteDraft() && Number.isFinite(seconds) && seconds > 0) pendingAudioPosition.value = seconds
  return loadPracticeAudio()
}

async function loadPracticeAudio() {
  if (isPreview.value) {
    if (previewTrack.value) await previewPlayback.play(previewTrack.value)
    return
  }
  if (!isJiufenAsset(props.assetId)) return loadAudio(props.assetId)
  audioLoading.value = true
  audioError.value = ''
  try {
    onlineAudio.value = await jiufen.listeningAudio(props.assetId)
    if (!Object.keys(onlineAudio.value).length) audioError.value = t('listening.this-test-has-no-playable-recording')
  } catch (failure) {
    audioError.value = failure?.message || String(failure)
  } finally {
    audioLoading.value = false
  }
}

async function initialize() {
  loading.value = true
  error.value = ''
  submitError.value = ''
  review.value = null
  reviewView.value = 'answers'
  blindTranscriptOpen.value = false
  playedQuestionId.value = ''
  reviewError.value = ''
  reviewVersionMismatch.value = false
  materialError.value = ''
  materialLoading.value = false
  draftRestored.value = false
  committedReview.value = null
  reviewNavigationFailed.value = false
  draftQueue.reset()
  draftClock.restore(0)
  pendingAudioPosition.value = null
  audioTime.value = 0
  audioCheckpoint = 0
  timeline.reset()
  try {
    if (route.query.suiteSessionId && !props.embedded) {
      const redirect = await enterSuite()
      if (redirect) {
        await router.replace(redirect)
        return
      }
    }
    if (isPreview.value && reviewMode.value) throw new Error(t('listening.this-test-has-no-submitted-attempt'))
    let savedDraft = null
    let savedDetail = null
    if (reviewMode.value) {
      savedDetail = await loadLocalCompletedDetail('listening', props.assetId, props.attemptId).catch(failure => {
        localRecord.value = null
        throw failure
      })
      localRecord.value = savedDetail.attempt
      if (!props.embedded && savedDetail.attempt.suiteId && !suiteId) {
        const target = await suiteReviewLocation(props.attemptId, savedDetail.attempt.suiteId, route.query.question)
        if (disposed) return
        if (target) {
          await router.replace(target)
          return
        }
      }
    } else if (!route.query.suiteSessionId && isJiufenAsset(props.assetId) && route.query.resume === '1') {
      savedDraft = await listeningAttempt.fetchOpenDraft(props.assetId)
      localRecord.value = savedDraft
      if (!savedDraft) throw new Error(t('listening.this-draft-no-longer-exists-return'))
    }
    const fingerprint = savedDetail?.submittedAssetFingerprint
    const loaded = await loadListeningAsset(props.assetId, { includeIndex: Boolean(fingerprint) })
    if (fingerprint && loaded?.fingerprint !== fingerprint) {
      clearListeningAsset()
      reviewVersionMismatch.value = true
      return
    }
    initializeAnswers(payload.value)
    activeSection.value = firstPresentSection()
    activeQuestionId.value = sectionFirstQuestion(activeSection.value)
    if (isPreview.value) {
      const source = payload.value?.idictationPlayback
      previewSource.value = source || null
      if (source?.sessionId) await previewPlayback.attach(source.sessionId)
    }
    if (reviewMode.value) {
      if (savedDetail) loading.value = false
      void loadPracticeAudio()
      await loadReview(savedDetail)
      if (savedDetail) void loadStudyMaterial()
    } else {
      if (route.query.suiteSessionId) {
        attemptId.value = suite.attemptId
        await restoreDraft(savedDraft, route.query.suiteSessionId)
        restoreSuitePosition()
      } else {
        await restoreDraft(savedDraft)
        draftClock.start()
      }
      // Preview audio is started by the learner and does not restore a position.
      if (isPreview.value) pendingAudioPosition.value = null
      else void loadPracticeAudio()
    }
  } catch (loadError) {
    console.error('加载听力练习失败:', loadError)
    const message = assetError.value || loadError?.message || String(loadError)
    error.value = localRecord.value ? t('listening.the-listening-questions-are-unavailable-your', { p0: (message) }) : message
  } finally {
    loading.value = false
    await nextTick()
    syncDomAnswers()
    await focusReviewRouteQuestion()
    if (!error.value && draftRestored.value && activeQuestionId.value) {
      scrollToPracticeQuestion(activeQuestionId.value)
    }
    if (route.query.suiteSessionId && !error.value && !reviewMode.value && payload.value && !disposed) beginSuiteClock()
  }
}

// Review opens on the answers tab, where highlights made on the question pane are out of sight.
const markedSections = ref([])
watch([reviewMode, attemptId, () => props.assetId], async ([reviewing, id, assetId], _, onCleanup) => {
  markedSections.value = []
  if (!reviewing || !id || !isTauriRuntime()) return
  let active = true
  onCleanup(() => { active = false })
  const { items } = await listAnnotations(assetId, id).catch(() => ({ items: [] }))
  if (!active) return
  markedSections.value = [...new Set((items || [])
    .filter(item => item.attemptId === id && ['highlight', 'note'].includes(item.kind))
    .map(item => Number(/^listening-(\d)$/.exec(item.scope)?.[1]))
    .filter(Boolean))].sort()
}, { immediate: true })

async function openMarkedQuestions() {
  setReviewView('questions')
  if (!markedSections.value.includes(activeSection.value)) await selectSection(markedSections.value[0])
}

// Each part replaces the question DOM. Only restore marks belonging to the
// current attempt and part, after Vue has mounted the new question pane.
watch([loading, activeSection, blindReview, submitted, error], async (_, __, onCleanup) => {
  resetHighlightUiState()
  if (loading.value || error.value || !payload.value || submitted.value) return
  loadReadingNotes()
  if (reviewMode.value && !blindReview.value) return
  let active = true
  onCleanup(() => {
    active = false
    detachHighlightDocumentListeners()
  })
  const records = await loadPersistedHighlights(props.assetId, attemptId.value, null, ['highlight', 'note'])
  if (!active) return
  highlightSnapshot.value = records
  restoreHighlightsFromRecords(records)
  if (!reviewMode.value) attachHighlightDocumentListeners()
}, { flush: 'post' })

onMounted(initialize)
onMounted(() => document.addEventListener('selectionchange', captureTranscriptWord))
onBeforeUnmount(() => document.removeEventListener('selectionchange', captureTranscriptWord))

function flushListeningDraft() {
  return attemptId.value ? draftQueue.save() : draftQueue.flush()
}

// Unsaved marks keep the learner where they are, and always say why.
async function flushListeningEdits() {
  if (!await flushReadingNotes()) submitError.value = notesError.value
  else if (!await flushHighlightWrites()) submitError.value = t('reading.highlights-and-selection-notes-haven-t')
  else return true
  return false
}

async function handleTabVisibility(hidden) {
  draftClock.setHidden(hidden)
  if (!hidden || loading.value || busy.value || suite?.outdated) return
  if (suite && canWriteDraft()) draftClock.pause()
  const pending = [flushReadingNotes(), flushHighlightWrites()]
  if (canWriteDraft()) {
    pauseDraftPlayback()
    pending.push(flushListeningDraft())
  }
  await Promise.all(pending)
}

function changesListeningDraft(to, from) {
  return to.path !== from.path || to.query.suiteSessionId !== from.query.suiteSessionId
    || (props.embedded && to.query.part !== from.query.part)
}

useDraftLeaveGuard(async to => {
  if (savedDestination && to?.name === savedDestination.name && to.params.assetId === savedDestination.params.assetId
    && to.query.suiteSessionId === suiteId) return true
  if (busy.value) return false
  if (suite?.outdated) return window.confirm(t('reading.suite-changed-leave'))
  if (canWriteDraft()) timeline.commitPendingText()
  leaving.value = true
  let wasRunning = false
  let saved = false
  try {
    if (!await flushListeningEdits()) return false
    if (!canWriteDraft()) return true
    wasRunning = draftClock.pause()
    pauseDraftPlayback()
    saved = await flushListeningDraft()
    return saved
  } finally {
    leaving.value = false
    if (!saved && wasRunning && !suite?.outdated) draftClock.start()
  }
}, changesListeningDraft, handleTabVisibility)
onBeforeUnmount(() => {
  disposed = true
  draftQueue.reset()
})

if (suite) watch(() => suite.timer.timerRunning, running => running ? singleClock.start() : singleClock.pause())
let suiteCheckpoint
onMounted(() => {
  suiteCheckpoint = suite && window.setInterval(() => {
    if (suite.timer.timerRunning && canWriteDraft() && !busy.value) void draftQueue.save()
  }, 10000)
})
onBeforeUnmount(() => {
  window.clearInterval(suiteCheckpoint)
  suite?.timer.stopPracticeTimer()
})
</script>

<style src="../modules/practice-listening/styles/listening.css"></style>

<style scoped>
.listening-core-words { width: min(38rem, calc(100% - 2rem)); max-height: min(42rem, 85dvh); overflow: auto; padding: var(--anth-space-4); }
.listening-core-words header { display: flex; align-items: center; justify-content: space-between; gap: var(--anth-space-2); }
.listening-core-words h2 { margin: 0; }
.listening-suite-cover { position: fixed; inset: 135px 0 78px; z-index: 70; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 16px; background: var(--bg, #f5f3ed); }
.listening-exam.is-embedded :deep(.practice-review-exit) { display: none; }
</style>
