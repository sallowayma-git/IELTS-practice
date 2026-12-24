<template>
  <!-- Exam chrome mirrors assets/generated/reading-exams/reading-practice-unified.html
       (skin: modules/reading-unified/styles/unified.css, generated). Host-only
       surfaces — coach, dictionary bubble, analysis — ride on top of it. -->
  <div
    id="runified-root"
    class="runified"
    :class="readingPageClassList"
    :data-suite-mode="activeSuiteSessionId ? 'true' : null"
  >
    <UnifiedExamHeader
      :title="pageTitle"
      :subtitle="headerSummary"
      :show-timer="embeddedSuiteReview ? suiteReviewDuration !== null : Boolean(payload) && (!activeSuiteSessionId || examReady && (!suiteSession?.workflow || suiteTimerReady)) && !unavailableVersion && !materialMode && !vocabularySourceMode"
      :timer-text="embeddedSuiteReview ? formatDuration(suiteReviewDuration) : formattedTimer"
      :timer-label="embeddedSuiteReview ? t('reading.total-set-time') : ''"
      :timer-running="timerRunning"
      :review-mode="reviewMode"
      :reading-controls="canAnnotate"
      :note-count="noteEntries.length"
      :notes-open="noteDrawerOpen"
      :options-open="settingsPanelOpen"
      :part-index="partIndex"
      :instruction="subHeaderInstruction"
      @toggle-timer="toggleTimer"
      @toggle-notes="noteDrawerOpen = !noteDrawerOpen"
      @toggle-options="toggleSettingsPanel"
    >
      <template #before-timer><slot name="review-title" /></template>
      <template v-if="materialMode || vocabularySourceMode" #heading><strong>{{ pageTitle }}</strong></template>
      <template #extra-controls>
        <slot name="review-controls" />
        <button v-if="suiteSession?.allowSubmitAll && !reviewMode" class="btn-text" type="button"
          :disabled="primaryButtonDisabled" @click="submitAnswers(true)">{{ t('reading.submit-full-set-2') }}</button>
        <button v-if="nextLibraryReading" type="button" class="btn-text" data-next-reading-library
          :disabled="leaving" @click="openNextLibraryReading">{{ t('reading.next-passage') }}</button>
        <button v-if="reviewMode && readingVocabAsset" class="btn-text" type="button" aria-haspopup="dialog"
          @click="openReadingVocabulary">{{ t('reading.reading-vocabulary') }}</button>
      </template>
      <template v-if="materialMode" #controls>
        <button v-if="readerState" class="btn-text" type="button" :disabled="Boolean(readerProgressBusy)" @click="saveReaderPosition">
          {{ readerProgressBusy === 'save' ? t('reading.saving') : t('reading.save-position') }}
        </button>
        <button v-if="readerState" class="btn-text" type="button" :disabled="Boolean(readerProgressBusy || readerState.completedAt)" @click="updateReaderProgress({ kind: 'complete' })">
          {{ readerState.completedAt ? t('reading.finished-reading') : readerProgressBusy === 'complete' ? t('reading.marking') : t('reading.mark-as-read') }}
        </button>
        <span v-if="readerProgressError" role="alert">{{ readerProgressError }}</span>
        <span v-else-if="readerState" role="status">{{ readerProgressMessage }}</span>
        <label>{{ t('reading.text-size') }} <select :value="fontSize" @change="selectFontSize($event.target.value)"><option value="small">{{ t('reading.small') }}</option><option value="normal">{{ t('reading.medium') }}</option><option value="large">{{ t('reading.large') }}</option></select></label>
        <button class="btn-text" type="button" @click="setDarkMode(!darkMode)">{{ darkMode ? t('reading.light') : t('reading.dark') }}</button>
        <button v-if="vocabularySourceMode" class="btn-text" type="button" :disabled="readingVocabExporting"
          @click="exportReadingSourceVocabulary">{{ t('reading.export-this-passage-s-words-to') }}</button>
        <button class="btn-text" type="button" @click="handleLeave">{{ vocabularySourceMode ? t('reading.back-to-reading-vocabulary') : historyBack ? t('reading.back-to-history') : t('reading.back-to-the-reading-library') }}</button>
      </template>
    </UnifiedExamHeader>
    <slot v-if="embeddedSuiteReview" />

    <div v-if="vocabularySourceMode && !materialMode" class="reading-vocab-source-back">
      <button type="button" class="btn-text" @click="handleLeave">{{ t('reading.back-to-reading-vocabulary') }}</button>
      <button type="button" class="btn-text" :disabled="readingVocabExporting"
        @click="exportReadingSourceVocabulary">{{ t('reading.export-this-passage-s-words-to') }}</button>
    </div>
    <p v-if="vocabularySourceMode && readingVocabExportStatus" class="reading-vocab-source-back" role="status">{{ readingVocabExportStatus }}</p>
    <p v-if="readingVocabLocateStatus" class="reading-vocab-source-back" role="status">{{ readingVocabLocateStatus }}</p>
    <dialog ref="readingVocabDialog" class="atlas-paper reading-vocabulary-dialog" aria-labelledby="reading-sources-title" @close="readingVocabOpen = false">
      <ReadingVocabularySources v-if="readingVocabOpen && readingVocabAsset" :key="readingVocabAsset.id" :embedded-asset="readingVocabAsset"
        :passage-blocks="visiblePassageBlocks"
        @close="readingVocabDialog?.close()" @changed="hydrateVocabularyOccurrences" @locate="locateInCurrentArticle" />
    </dialog>

    <div ref="settingsPanel" @keydown="handleSettingsDialogKeydown">
      <UnifiedOptionsPanel
        v-if="settingsPanelOpen && !materialMode"
        :font-size="fontSize"
        :dark-mode="darkMode"
        :annotations="annotations"
        :question-nav-collapsed="questionNavCollapsed"
        :clear-disabled="unavailableVersion || reviewMode || isMemorizeMode || resetButtonDisabled"
        @close="closeFloatingPanels"
        @select-font="selectFontSize"
        @set-dark="setDarkMode"
        @toggle-annotation="toggleAnnotation"
        @toggle-question-nav="setQuestionNavCollapsed(!questionNavCollapsed)"
        @clear-answers="handleResetButton"
      >
        <div class="settings-section" id="reading-coach-setting-section">
          <h3 class="settings-title">AI 教练</h3>
          <div class="settings-options">
            <button
              class="settings-option"
              type="button"
              data-reading-coach-enabled="true"
              :class="{ active: readingCoachEnabled === true }"
              :disabled="readingCoachSettingSaving"
              @click="updateReadingCoachEnabled(true)"
            >开启</button>
            <button
              class="settings-option"
              type="button"
              data-reading-coach-enabled="false"
              :class="{ active: readingCoachEnabled === false }"
              :disabled="readingCoachSettingSaving"
              @click="updateReadingCoachEnabled(false)"
            >{{ t('history.close') }}</button>
          </div>
          <p v-if="readingCoachSettingError" class="settings-hint" role="alert">{{ readingCoachSettingError }}</p>
        </div>
        <div v-if="activeSuiteSessionId" class="settings-section" id="suite-flow-mode-section">
          <h3 class="settings-title">{{ suiteModeLabel }}</h3><p>{{ t('reading.this-attempt-s-mode-is-fixed') }}</p>
        </div>
        <template #actions>
          <button
            id="options-leave"
            class="settings-option"
            type="button"
            :disabled="leaving"
            @click="handleLeave"
          >{{ returnLabel }}</button>
        </template>
      </UnifiedOptionsPanel>
    </div>

    <div ref="notesPanel" :inert="practiceBusy || undefined" @keydown="handleNotesDialogKeydown">
      <UnifiedNotes
        v-if="!materialMode && canAnnotate"
        v-model:text="notesText"
        :drawer-open="noteDrawerOpen"
        :editor-open="notesPanelOpen"
        :entries="noteEntries"
        :error="notesError"
        :ready="notesReady"
        @retry-load="loadReadingNotes"
        @open-editor="openNoteEditor"
        @close-editor="closeFloatingPanels"
        @close-drawer="noteDrawerOpen = false"
        @locate="locateNote"
      />
    </div>

    <UnifiedSelectionBar
      v-if="canAnnotate && !materialMode && !suiteFrozen && !practiceBusy"
      :visible="selectionToolbarVisible"
      :position="selectionToolbarStyle"
      :can-remove="selectionHasMark"
      :can-lookup="canLookupDictionary && Boolean(selectionVocabTerm)"
      @hold="keepSelectionToolbar = $event"
      @note="applySelectionNote"
      @remove="removeSelectionHighlight"
      :can-ask-coach="canAskCoachFromSelection"
      :can-analyze-sentence="sentenceAnalysisEnabled && canAnalyzeSelection"
      @highlight="applySelectionHighlight('highlight')"
      @lookup="lookupSelectionWord"
      @ask-coach="askCoachFromSelection"
      @sentence-analysis="openSentenceAnalysis()"
    />

    <SentenceAnalysisDrawer
      v-if="sentenceSelection && sentenceAnalysisEnabled"
      :exam-id="payload?.examId || asset?.id || props.assetId"
      :selection="sentenceSelection"
      :lookup-word="lookupTermInDictionary"
      :save-word="saveSentenceWord"
      :can-ask-coach="canAskCoachFromSelection"
      @close="sentenceSelection = null"
      @ask-coach="askCoachAboutSentence"
    />

    <ReadingDictionaryBubble
      v-if="canLookupDictionary && dictionaryBubble.visible"
      :bubble="dictionaryBubble"
      @close="closeDictionaryBubble"
      @save="saveDictionaryBubbleWord"
    />

    <div v-if="isEndlessMode" class="endless-message" data-reading-endless-mode role="status" aria-live="polite">
      <span>{{ endlessStatusText }}</span>
      <div class="endless-actions">
        <button v-if="endlessNextAssetId" class="btn-text" type="button" :disabled="leaving" @click="goToNextEndlessAsset">{{ t('reading.next-passage') }}</button>
        <button class="btn-text" type="button" :disabled="leaving" @click="stopEndlessMode">{{ t('reading.exit-endless-mode') }}</button>
      </div>
    </div>

    <div v-if="unavailableVersion" class="runified-status is-error" role="alert" data-reading-version-unavailable>
      <span>{{ activeSuiteSessionId ? t('reading.the-older-version-of-this-set') : t('reading.the-older-version-of-this-draft') }}</span>
      <button v-if="activeSuiteSessionId" class="btn-text" type="button" @click="handleLeave">{{ returnLabel }}</button>
      <button v-else-if="!isEndlessMode && !idictationPending && asset && !error" class="btn-text" type="button" @click="startCurrentRevision">{{ t('reading.start-the-new-version') }}</button>
      <router-link v-if="!activeSuiteSessionId && !isEndlessMode" class="btn-text" :to="{ name: 'PracticeLibrary' }">{{ t('reading.back-to-the-reading-library') }}</router-link>
      <button class="btn-text" type="button" :disabled="loading" @click="loadAsset">{{ t('reading.recheck-the-older-version') }}</button>
    </div>
    <p v-else-if="error" class="runified-status is-error" role="alert">
      <span>{{ error }}</span>
      <button class="btn-text" type="button" :disabled="loading || localRecordLoading" @click="loadAsset">{{ t('history.retry') }}</button>
      <template v-if="idictationExam && !reviewMode && !replaySessionId">
        <router-link class="btn-text" :to="{ name: 'PracticeReading', params: { assetId: props.assetId }, query: { readingVocabulary: '1' } }">{{ t('vocabulary.open-the-passage') }}</router-link>
        <router-link class="btn-text" :to="readingBank">{{ t('providers.idictation.back-to-reading-bank') }}</router-link>
      </template>
      <button v-if="localRecord || reviewMode || historyBack" class="btn-text" type="button" @click="handleLeave">{{ returnLabel }}</button>
    </p>
    <p v-if="idictationPreview && examReady" class="runified-status" role="status">
      {{ t('providers.idictation.reading-preview') }}
    </p>
    <p v-if="idictationPending && examReady && !submission" class="runified-status" role="status">
      {{ idictationState.phase === 'prepared' ? t('providers.idictation.reading-prepared') : t('providers.idictation.reading-unknown') }}
      <button class="btn-text" type="button" :disabled="submitting || leaving" @click="handleLeave">{{ t('providers.idictation.leave-with-draft') }}</button>
    </p>
    <p v-if="requestedDraftAttemptId && examReady && !readOnlyMode" class="runified-status">
      {{ t('reading.finish-this-attempt-before-retrying-the') }}
      <button class="btn-text" type="button" :disabled="draftSaving || submitting" @click="handleResetButton">{{ t('reading.clear-answers') }}</button>
    </p>
    <p v-if="submitError" class="runified-status is-error" role="alert">
      {{ submitError }}
      <button v-if="pendingSingleReview" class="btn-text" type="button" :disabled="submitting || leaving" @click="modeFlow.openSubmittedReview()">{{ t('listening.open-review') }}</button>
      <button v-else-if="pendingCompletedSuiteReview" class="btn-text" type="button" :disabled="submitting || leaving" @click="modeFlow.openCompletedSuiteReview()">{{ t('reading.open-full-set-review') }}</button>
    </p>
    <p v-else-if="highlightRestoreWarning" class="runified-status is-error" role="status">{{ highlightRestoreWarning }}</p>
    <p v-else-if="snapshotMessage" class="runified-status snapshot-message" role="status" aria-live="polite">{{ snapshotMessage }}</p>
    <p v-if="suiteOutdated" class="runified-status is-error" role="alert">{{ t('reading.suite-changed-reopen') }}</p>
    <SuiteEndNotice v-if="suiteEndable" :locked="suiteSent" :can-end="suiteSession.canCancel !== false" :submitting="submitting" :ending="endingSuite"
      @retry="submitAnswers(suiteSubmitFailed === 'whole')" @end="endReadingSuite" />
    <p v-if="reviewLoadError" class="runified-status is-error" role="alert" data-reading-review-error>
      <span>{{ reviewLoadError }}</span>
      <button class="btn-text" type="button" :disabled="reviewLoading" @click="retryProviderReview">{{ reviewLoading ? t('reading.retrying') : t('listening.retry-loading-review-material') }}</button>
    </p>
    <p v-if="reviewSubmission?.recoveredDraftId || (reviewSubmission && route.query.recovered === '1')" class="runified-status" role="status">{{ t('listening.the-first-submission-was-recorded-edits') }}</p>
    <p v-if="isZyzImportedReview" class="runified-status" role="status" data-zyz-version-notice>{{ t('reading.the-original-zyz-test-version-could') }}</p>
    <DraftSaveNotice v-if="!readOnlyMode" :error="draftError" :saving="draftSaving" @retry="draftQueue.flush()" />
    <LocalPracticeRecord v-if="localRecord && (!examReady || (reviewMode && !submission))" :record="localRecord" />
    <details v-if="previousVersionRecord && examReady" class="runified-status">
      <summary>{{ t('reading.view-answers-saved-for-the-older') }}</summary>
      <LocalPracticeRecord :record="previousVersionRecord" />
    </details>
    <p v-if="loading || localRecordLoading" class="runified-status" role="status" aria-live="polite" aria-busy="true">{{ t('reading.loading-reading-material') }}</p>
    <p v-else-if="!asset && !error" class="runified-status" role="status">{{ t('reading.could-not-find-the-reading-passage') }}</p>

    <div v-if="suiteSession?.workflow && suiteTimerReady && !timerRunning && !reviewMode && !suiteFrozen && examReady && !loading" class="suite-pause-cover" role="status">
      <strong>{{ timerExpired ? t('reading.time-is-up') : t('reading.practice-paused') }}</strong>
      <p>{{ timerExpired ? t('reading.your-answers-are-locked-submit-the') : t('reading.the-timer-is-paused-and-your') }}</p>
      <p v-if="submitError" role="alert">{{ submitError }}</p>
      <DraftSaveNotice v-if="draftError" :error="draftError" :saving="draftSaving" @retry="draftQueue.flush()" />
      <SuiteEndNotice v-if="suiteEndable && suiteSession.canCancel !== false" :can-retry="false" :submitting="submitting" :ending="endingSuite" @end="endReadingSuite" />
      <button class="btn btn-primary" :disabled="submitting" @click="timerExpired ? submitAnswers() : toggleTimer()">{{ timerExpired ? t('reading.submit-full-test') : t('reading.resume-answering') }}</button>
    </div>
    <p class="sr-only" aria-live="polite">{{ dragInteractionStatus }}</p>

    <div
      v-if="!loading && !localRecordLoading && asset && payload && !unavailableVersion && (!localRecord || examReady)"
      ref="shellRef"
      class="shell"
      :class="{ 'review-mode': reviewMode, 'memorize-mode': isMemorizeMode, 'touch-drag': touchDrag.enabled }"
      :inert="(!materialMode && !examReady) || pendingSingleReview || practiceBusy || (suiteSession?.workflow && !timerRunning && !reviewMode && !suiteFrozen) ? true : undefined"
      data-practice-reading-page
      @click="handleWorkspaceClick"
      @keydown="handleWorkspaceKeydown"
      @dragstart="handleDragStart"
      @dragend="handleDragEnd"
      @dragover="handleDragOver"
      @dragleave="handleDragLeave"
      @drop="handleDrop"
      v-on="touchDrag.listeners"
    >
      <ReadingPassagePane
        ref="readingPassagePane"
        :passage-blocks="visiblePassageBlocks"
        :official-passage-notes="officialPassageNotes"
        :material="reviewMode || materialMode ? payload.studyMaterial : null"
        :material-error="materialError"
        :located-sentences="locatedSentences"
        :highlighted-sentences="readerHighlights"
        @retry-material="loadStudyMaterial"
      >
        <template v-if="readerBookmarks" #sentence-actions="{ sentence }">
          <button class="btn-text" type="button" :disabled="Boolean(readerBookmarkBusy)"
            :aria-pressed="readerBookmarks.includes(sentence.id)" @click.stop="toggleReaderBookmark(sentence.id)">
            {{ readerBookmarkBusy === sentence.id ? t('reading.saving') : readerBookmarks.includes(sentence.id) ? t('reading.remove-from-favourites') : t('reading.favourite-this-sentence') }}
          </button>
          <span v-if="readerBookmarkError?.id === sentence.id" role="alert">{{ readerBookmarkError.message }}</span>
          <ReaderSentenceAnnotations v-if="readerAnnotations" :key="asset.id + ':' + sentence.id"
            :asset-id="asset.id" :sentence-id="sentence.id" :annotations="readerAnnotations[sentence.id]"
            @update="rows => readerAnnotations[sentence.id] = rows" />
        </template>
      </ReadingPassagePane>

      <div
        v-if="!materialMode"
        id="divider"
        data-tour="reading-divider"
        ref="dividerRef"
        :class="{ 'is-dragging': dividerDragging }"
        role="separator"
        aria-orientation="vertical"
        :aria-label="t('listening.adjust-the-transcript-and-question-pane')"
        aria-valuemin="0"
        aria-valuemax="100"
        :aria-valuenow="dividerValue"
        tabindex="0"
        @pointerdown="startDividerDrag"
        @keydown="handleDividerKeydown"
      ></div>

      <ReadingQuestionPane
        v-if="!materialMode"
        :payload="visibleQuestionPayload"
        :is-memorize-mode="isMemorizeMode"
        :get-group-official-explanations="getGroupOfficialExplanations"
        :get-group-range="getGroupRange"
        :normalize-question-id="normalizeQuestionId"
        :get-display-label="getDisplayLabel"
        :format-review-answer="formatReviewAnswer"
        @question-input="handleQuestionInput"
        @locate-answer="locateAnswer"
      >
        <template v-if="reviewSubmission?.attemptId" #review-tools>
          <ReviewRatingBar v-if="route.query.review === '1' && !embeddedSuiteReview" :asset-id="asset?.id || props.assetId" />
          <ReadingSimilarPractice v-if="asset?.sourceKind === 'builtin'" :key="reviewSubmission.attemptId" :attempt-id="reviewSubmission.attemptId" />
        </template>
        <ReadingReviewPanel
          :submission="reviewSubmission"
          :payload="payload"
          :analysis-signals="analysisSignals"
          :single-attempt-analysis="singleAttemptAnalysis"
          :single-attempt-analysis-llm="singleAttemptAnalysisLlm"
          :llm-review-status="llmReviewStatus"
          :llm-review-message="llmReviewMessage"
          :single-attempt-llm-diagnosis="singleAttemptLlmDiagnosis"
          :single-attempt-llm-actions="singleAttemptLlmActions"
          :single-attempt-llm-question-analyses="singleAttemptLlmQuestionAnalyses"
          :analysis-kind-rows="analysisKindRows"
          :format-duration="formatDuration"
          :format-density="formatDensity"
          :get-severity-label="getSeverityLabel"
          :get-question-kind-label="getQuestionKindLabel"
          :get-review-class="getReviewClass"
          :get-display-label="getDisplayLabel"
          :format-review-answer="formatReviewAnswer"
          :get-legacy-result-class="getLegacyResultClass"
          :get-review-label="getReviewLabel"
          :attempt-review-enabled="featureFlags.readingAttemptReviewV1 && !embeddedSuiteReview && !lanHides('agent-review')"
          :attempt-review-loading="attemptReviewLoading"
          :attempt-review-available="Boolean(attemptReviewComparison)"
          :attempt-review-comparison="attemptReviewComparison"
          :attempt-review-status="attemptReviewStatus"
          :attempt-review-error="attemptReviewError"
          :attempt-review-content="attemptReviewContent"
          :attempt-review-tool-calls="attemptReviewToolCalls"
          @retry-review="runAutomaticReviewCoach"
          @run-attempt-review="runAttemptReview"
          @jump="scrollToQuestion"
        />
      </ReadingQuestionPane>

      <SuitePassageNav
        v-if="activeSuiteSessionId"
        :can-prev="canNavigateSuitePassagePrev"
        :can-next="canNavigateSuitePassageNext"
        @navigate="navigateSuitePassage"
      />
    </div>

    <ReadingCoachPanel
      v-if="canAnnotate && readingCoachEnabled && !materialMode && !vocabularySourceMode"
      :submission="reviewSubmission"
      :reading-coach-open="readingCoachOpen"
      :coach-loading="coachLoading"
      :coach-status-text="coachStatusText"
      :coach-notice="coachNotice"
      :coach-history-failed="coachHistoryFailed"
      :coach-retry-kind="coachRetryKind"
      :selected-context="selectedContext"
      :coach-transcript="coachTranscript"
      :coach-response="coachResponse"
      :coach-remembered="coachRemembered"
      :coach-quick-actions="coachQuickActions"
      :coach-selection-actions="coachSelectionActions"
      :coach-follow-ups="coachFollowUps"
      :coach-feedback="coachFeedback"
      :coach-adjustments="coachAdjustments"
      :coach-memory-cards="coachMemoryCards"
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
      @memory-card-confirm="confirmCoachMemoryCard($event.messageId, $event.text)"
      @memory-card-dismiss="dismissCoachMemoryCard($event.messageId)"
      @reask="reaskCoachMessage"
      @retry="retryCoachQuery"
      @reload-history="reloadCoachHistory"
      @forget-remembered="forgetRememberedPreference"
      @update:coach-query="coachQuery = $event"
      @refresh-selected-context="refreshSelectedContext"
      @ask="askCoach"
    />

    <UnifiedPracticeNav
      v-if="!loading && !localRecordLoading && asset && payload && !materialMode && !unavailableVersion && (!localRecord || examReady)"
      :question-order="idictationSections?.[idictationPart - 1]?.questionIds || payload.questionOrder || []"
      :display-map="suiteDisplayMap || payload.questionDisplayMap || {}"
      :category="idictationExam ? `P${idictationPart}` : navCategory"
      :sections="idictationSections"
      :has-answer="hasAnswer"
      :answer-comparison="reviewSubmission?.answerComparison || null"
      :active-question-id="activeQuestionId"
      :review-mode="reviewMode"
      :submit-disabled="primaryButtonDisabled"
      :submit-label="primaryButtonLabel"
      :show-exit="Boolean(activeSuiteSessionId) || isMemorizeMode"
      :show-reset="reviewMode || isMemorizeMode"
      :reset-disabled="embeddedSuiteReview ? suiteResetDisabled : resetButtonDisabled"
      :reset-label="embeddedSuiteReview ? t('reading.redo-this-set') : canRecycleSubmittedAttempt ? t('reading.redo-this-passage') : ''"
      :part-summaries="suitePartSummaries"
      :is-marked="isMarkedQuestion"
      :flags-read-only="answersLocked || !canAnnotate"
      @scroll-to-question="scrollToQuestion"
      @submit="handlePrimaryButton"
      @reset="embeddedSuiteReview ? $emit('suite-reset') : handleResetButton()"
      @leave="handleLeave"
      @open-part="openReadingPart"
      @toggle-marked-question="toggleMarkedQuestion"
    />
  </div>
</template>

<script setup>
import { t } from '../i18n/index.js'
import { lanHides } from '@/utils/lan-mode.js'
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import DraftSaveNotice from '@/components/DraftSaveNotice.vue'
import { useDraftSaveQueue } from '@/modules/reading-unified/composables/useDraftSaveQueue.js'
import { useDraftLeaveGuard } from '@/modules/reading-unified/composables/useDraftLeaveGuard.js'
import SuiteEndNotice from '@/components/SuiteEndNotice.vue'
import { usePracticeSuite, suiteReviewLocation } from '@/modules/practice-library/usePracticeSuite.js'
import { loadLocalCompletedDetail } from '@/api/local-practice-record.js'
import { mapHistoryDetailToSubmission } from '@/api/history-repository.js'
import LocalPracticeRecord from '@/components/LocalPracticeRecord.vue'
import { learningRepository } from '@/api/learning-repository.js'
import { readingCoachSettingsApi } from '@/modules/practice-reading/api'
import { featureFlags } from '@/config/feature-flags.js'
import ReadingCoachPanel from '@/modules/practice-reading/components/ReadingCoachPanel.vue'
import ReadingPassagePane from '@/modules/practice-reading/components/ReadingPassagePane.vue'
import ReadingQuestionPane from '@/modules/practice-reading/components/ReadingQuestionPane.vue'
import ReadingReviewPanel from '@/modules/practice-reading/components/ReadingReviewPanel.vue'
import ReviewRatingBar from '@/modules/review-queue/ReviewRatingBar.vue'
import ReadingSimilarPractice from '@/modules/practice-reading/components/ReadingSimilarPractice.vue'
import ReadingDictionaryBubble from '@/modules/practice-reading/components/ReadingDictionaryBubble.vue'
import SuitePassageNav from '@/modules/reading-unified/components/SuitePassageNav.vue'
import UnifiedExamHeader from '@/modules/reading-unified/components/UnifiedExamHeader.vue'
import UnifiedNotes from '@/modules/reading-unified/components/UnifiedNotes.vue'
import UnifiedOptionsPanel from '@/modules/reading-unified/components/UnifiedOptionsPanel.vue'
import UnifiedSelectionBar from '@/modules/reading-unified/components/UnifiedSelectionBar.vue'
import SentenceAnalysisDrawer from '@/modules/practice-reading/components/SentenceAnalysisDrawer.vue'
import { historyReturnPath, returnToHistory } from '@/modules/history/return.js'
import { downloadTextFile } from '@/modules/history/export.js'
import { listVocab } from '@/api/enrichment-repository.js'
import { loadVocabulary } from '@/modules/vocabulary/loadVocabulary.js'
import ReadingVocabularySources from '@/modules/vocabulary/components/ReadingVocabularySources.vue'
import { hasLegacyReadingSource, readingVocabularyTxtFilename } from '@/modules/vocabulary/readingVocabShelf.js'
import {
  formatReadingVocabTxt, readReadingVocabSources, readingVocabSourceItemIds, readingVocabSourceKey, rememberReadingVocabSource
} from '@/modules/vocabulary/readingVocabOccurrences.js'
import UnifiedPracticeNav from '@/modules/reading-unified/components/UnifiedPracticeNav.vue'
import { useMarkedQuestions } from '@/modules/reading-unified/composables/useMarkedQuestions.js'
import { useUnifiedDisplay } from '@/modules/reading-unified/composables/useUnifiedDisplay.js'
import { useUnifiedDivider } from '@/modules/reading-unified/composables/useUnifiedDivider.js'
import { useNativeAnswerControls } from '@/modules/reading-unified/composables/useNativeAnswerControls.js'
import { applyResultsToQuestionArea } from '@/modules/reading-unified/reviewMarks.js'
import { advancePracticeLibraryQueue, nextPracticeLibraryEntry, practiceLibraryQueueQuery } from '@/modules/practice-library/practiceLibraryQueue.js'
import { openNativeUnit } from '../../../../plug/jiufen/library.js'
import { jiufen, isJiufenAsset } from '@/api/jiufen.js'
import { idictation, isIdictationMaterial, isIdictationReading } from '@/api/idictation.js'
import { openReading, prepareReadingPractice, readingBank, readingFrozen, submitReadingPractice } from '../../../../plug/idictation/readingLibrary.js'
import ReaderSentenceAnnotations from '../../../../plug/idictation/ReaderSentenceAnnotations.vue'
import { useReadingAsset } from '@/modules/practice-reading/useReadingAsset'
import { useReadingAnswers } from '@/modules/practice-reading/useReadingAnswers'
import { useReadingCoach } from '@/modules/practice-reading/useReadingCoach'
import { useReadingHighlights } from '@/modules/practice-reading/useReadingHighlights'
import { normalizeComparableText } from '@/modules/practice-reading/readingHighlightCore.js'
import { focusReadingSearchMatch } from '@/modules/practice-reading/readingSearchFocus.js'
import { useReadingModeFlow } from '@/modules/practice-reading/useReadingModeFlow'
import { applyMemorizeLocatorHighlights, clearMemorizeLocatorHighlights } from '@/modules/practice-reading/memorizeLocators.js'
import { readSelectedContext, watchSelectionContext } from '@/modules/practice-reading/selectionContext.js'
import { readingDraftOwnerMatches } from '@/modules/practice-reading/readingModeFlowCore.js'
import { useReadingTimer } from '@/modules/practice-reading/useReadingTimer'
import { useQuestionTimeline } from '@/modules/practice-reading/useQuestionTimeline'
import { useReadingAttempt } from '@/modules/practice-reading/useReadingAttempt'
import { useReadingUiPreferences } from '@/modules/practice-reading/useReadingUiPreferences'
import { projectSuiteHtml } from '@/modules/practice-reading/suiteNumbering.js'
import { useReadingInteractions } from '@/modules/practice-reading/useReadingInteractions'
import { useTouchDrag } from '@/modules/practice-reading/useTouchDrag.js'
import {
  escapeCss,
  normalizeQuestionId,
  resolveAnswerAliases as resolveAnswerAliasesFromIds
} from '@/modules/practice-reading/readingQuestionIds'
import { isTauriRuntime } from '@/api/tauri-bridge.js'
import { getOpenReadingDraft, listReadingAssets } from '@/api/reading-repository.js'
import { hasReadingPracticePayload } from '@/modules/practice-reading/readingAssetCore.js'
import { saveEndlessPassageDraft } from '@/api/modes-repository.js'

const EXPLANATION_SPLIT_KINDS = new Set([
  'single_choice',
  'multi_choice',
  'true_false_not_given',
  'yes_no_not_given'
])
// Note highlights feed the Notes drawer, so they restore with plain highlights.
const RESTORED_ANNOTATION_KINDS = ['highlight', 'note']
const coachQuickActions = [
  { id: 'hint', label: '给我提示' },
  { id: 'review', label: '复盘错题' },
  { id: 'similar', label: '推荐同类题' }
]
const coachSelectionActions = [
  { id: 'explain_selection', label: '解释选中' },
  { id: 'locate_evidence', label: '定位证据' },
  { id: 'find_paraphrases', label: '同义替换' }
]

const emit = defineEmits(['suite-review-part', 'suite-review-ready', 'suite-reset'])
const props = defineProps({
  embeddedSuiteReview: {type: Boolean, default: false},
  reviewSession: { type: Object, default: null },
  reviewDetail: { type: Object, default: null },
  reviewDisplayMaps: {type: Array, default: null},
  reviewAnswerComparisons: {type: Array, default: null},
  suiteReviewDuration: {type: Number, default: null},
  suiteResetDisabled: {type: Boolean, default: true},
  assetId: {
    type: String,
    required: true
  },
  sessionId: {
    type: String,
    default: ''
  },
  suiteSessionId: {
    type: String,
    default: ''
  }
})

const route = useRoute()
const router = useRouter()
const {
  asset,
  payload,
  loading,
  error,
  loadReadingAsset,
  clearReadingAssetError,
  clearReadingAsset
} = useReadingAsset()
const vocabularySourceMode = computed(() => route.query.readingVocabulary === '1' && !props.embeddedSuiteReview)
const readingVocabExporting = ref(false)
const readingVocabExportStatus = ref('')
const readingVocabDialog = ref(null)
const readingVocabOpen = ref(false)
const readingVocabLocateStatus = ref('')
const readingVocabAsset = computed(() => !props.embeddedSuiteReview && !loading.value && asset.value && payload.value
  ? { id: asset.value.id, title: pageTitle.value } : null)

async function openReadingVocabulary() {
  readingVocabLocateStatus.value = ''
  readingVocabOpen.value = true
  await nextTick()
  readingVocabDialog.value?.showModal()
}

async function locateInCurrentArticle(id) {
  readingVocabDialog.value?.close()
  await hydrateVocabularyOccurrences()
  readingVocabLocateStatus.value = locateVocabularyOccurrence(id) ? '' : t('reading.this-highlight-could-not-be-located')
}

async function exportReadingSourceVocabulary() {
  if (readingVocabExporting.value) return
  readingVocabExporting.value = true
  readingVocabExportStatus.value = ''
  try {
    const assetId = asset.value?.id || props.assetId
    const [items, sources] = await Promise.all([
      loadVocabulary(async (limit, offset) => (await listVocab(limit, offset)).items, 500),
      readReadingVocabSources()
    ])
    const source = sources[readingVocabSourceKey('reading', assetId)]
    const ids = readingVocabSourceItemIds(source)
    const selected = items.filter(item => ids.has(item.id) || hasLegacyReadingSource(item, assetId, source))
    const content = formatReadingVocabTxt(selected)
    if (content) downloadTextFile(readingVocabularyTxtFilename(asset.value?.title || source?.sourceTitle || assetId), content, 'text/plain;charset=utf-8')
    else readingVocabExportStatus.value = t('reading.no-vocabulary-has-been-saved-from')
  } catch {
    readingVocabExportStatus.value = t('reading.could-not-export-words-from-this')
  } finally {
    readingVocabExporting.value = false
  }
}
const materialMode = computed(() => {
  const current = String(props.assetId || route.params.assetId || '').trim()
  return isIdictationMaterial(current) || (asset.value?.id === current && payload.value?.practiceKind === 'material')
})
const idictationExam = computed(() => isIdictationReading(props.assetId || route.params.assetId))
const idictationState = ref(null)
const idictationSending = ref(false)
const idictationPending = computed(() => idictationExam.value && readingFrozen(idictationState.value))
const idictationPreview = computed(() => idictationExam.value && idictationState.value?.previewOnly === true)
const idictationPart = ref(1)
watch(() => props.assetId, () => { idictationPart.value = 1 })
const idictationSections = computed(() => idictationExam.value && payload.value
  ? [1, 2, 3].map(section => ({ section, questionIds: payload.value.questionGroups
    .filter(group => group.section === section).flatMap(group => group.questionIds) }))
  : null)
const visiblePassageBlocks = computed(() => {
  const blocks = payload.value?.passage?.blocks || []
  return idictationExam.value ? blocks.filter(block => block.blockId === `part-${idictationPart.value}`) : blocks.map(block => ({ ...block, html: suiteHtml(block.html || block.bodyHtml) }))
})
const visibleQuestionPayload = computed(() => idictationExam.value && payload.value
  ? { ...payload.value,
    questionOrder: idictationSections.value[idictationPart.value - 1].questionIds,
    questionGroups: payload.value.questionGroups.filter(group => group.section === idictationPart.value) }
  : payload.value && { ...payload.value, questionGroups: payload.value.questionGroups.map(group => ({ ...group, leadHtml: suiteHtml(group.leadHtml), bodyHtml: suiteHtml(group.bodyHtml, true) })) })

// The store owns the whole paper. Dropzone detection and native controls
// operate on the mounted Part, including its own DOM lookup cache.
function controlPayload() {
  return idictationExam.value ? visibleQuestionPayload.value : payload.value
}

async function openReadingPart(part) {
  if (!idictationExam.value) return openSuitePart(part)
  if (![1, 2, 3].includes(part) || !examReady.value || submitting.value || leaving.value) return false
  if (part === idictationPart.value) return true
  const generation = assetLoadGeneration
  if (!await flushReadingEdits() || !pageAlive.value || generation !== assetLoadGeneration
    || submitting.value || leaving.value) return false
  commitPendingText()
  closeSelectionToolbar()
  closeDictionaryBubble()
  idictationPart.value = part
  await nextTick()
  if (!pageAlive.value || generation !== assetLoadGeneration || idictationPart.value !== part) return false
  syncDomAnswers()
  setReadOnlyDomControls(readOnlyMode.value)
  restoreHighlightsFromRecords(highlightSnapshot.value)
  return true
}
const pageAlive = ref(true)
const examReady = ref(false)
const timerEnabled = computed(() => pageAlive.value && examReady.value && !materialMode.value && !idictationPending.value)
let assetLoadGeneration = 0
const submitting = ref(false)
const leaving = ref(false)
const submitError = ref('')
const snapshotMessage = ref('')
const submission = ref(null)
const attemptReviewComparison = ref(null)
const attemptReviewLoading = ref(false)
const attemptReviewStatus = ref('idle')
const attemptReviewError = ref('')
const attemptReviewContent = ref('')
const attemptReviewToolCalls = ref([])
const suiteSession = ref(null)
// Snapshot-only records have no attempts row for annotation foreign keys.
const canAnnotate = computed(() => suiteSession.value?.canAnnotate !== false)
const suiteSwitchAssetId = ref('')
const endingSuite = ref(false)
const practiceBusy = computed(() => submitting.value || leaving.value || endingSuite.value || Boolean(suiteSwitchAssetId.value))
const endlessCountdown = ref(0)
const endlessNextAssetId = ref('')
const readingCoachEnabled = ref(true)
const readingCoachSettingSaving = ref(false)
const readingCoachSettingError = ref('')
const noteDrawerOpen = ref(false)
const {
  shellRef,
  dividerRef,
  dragging: dividerDragging,
  valueNow: dividerValue,
  startDrag: startDividerDrag,
  handleKeydown: handleDividerKeydown
} = useUnifiedDivider()
const {
  rootClassList: displayClassList,
  fontSize,
  darkMode,
  annotations,
  questionNavCollapsed,
  initializeDisplayPreferences,
  selectFontSize,
  toggleAnnotation,
  setDarkMode,
  setQuestionNavCollapsed
} = useUnifiedDisplay()
// Answer timeline, visits and marks: one shared tracker for every practice
// surface, so a submitted ledger row always carries real change/visit/elapsed
// numbers instead of zeros.
const {
  answerTimeline,
  markedQuestions,
  activeQuestionId,
  flushActiveQuestionVisit,
  recordQuestionVisit,
  recordAnswerTimeline,
  commitPendingText,
  hydrateFromDraftAnswers,
  hydrateFromSubmission,
  reset: resetQuestionTimeline,
  buildPersistedQuestionTimeline,
  buildRevisions
} = useQuestionTimeline({
  trackRevisions: true,
  elapsedClock: () => activeElapsedMs(),
  payloadSource: () => payload.value,
  readOnlySource: () => readOnlyMode.value,
  getRawAnswer: (questionId) => getRawAnswer(questionId),
  getDisplayLabel: (questionId) => getDisplayLabel(questionId),
  onTextCommit: () => scheduleDraftAutosave()
})

const { isMarkedQuestion, toggleMarkedQuestion } = useMarkedQuestions({
  markedQuestions,
  normalizeId: normalizeQuestionId,
  isReadOnly: () => answersLocked.value || !canAnnotate.value,
  onUserChange: () => scheduleDraftAutosave()
})
const readingPassagePane = ref(null)
const readerState = computed(() => materialMode.value ? payload.value?.readerState : null)
const readerProgressBusy = ref('')
const readerProgressError = ref('')
const readerProgressMessage = ref('')
const readerBookmarks = computed(() => materialMode.value && Array.isArray(payload.value?.readerBookmarks)
  ? payload.value.readerBookmarks : null)
const readerAnnotations = computed(() => materialMode.value ? payload.value?.readerAnnotations : null)
const readerHighlights = computed(() => Object.entries(readerAnnotations.value || {})
  .filter(([, rows]) => rows.some(row => row.kind === 'highlight')).map(([id]) => id))
const readerBookmarkBusy = ref('')
const readerBookmarkError = ref(null)
const materialError = ref('')
const reviewLoadError = ref('')
const localRecord = ref(null)
const unavailableVersion = ref(false)
const requestedDraftAttemptId = computed(() => readRouteQueryValue('draftAttemptId'))
const previousVersionRecord = ref(null)
const localRecordLoading = ref(false)
const reviewLoading = ref(false)
const locatedSentences = ref([])

function saveReaderPosition() {
  const position = readingPassagePane.value?.readingPosition()
  if (position) void updateReaderProgress({ kind: 'save', ...position })
}

async function updateReaderProgress(action) {
  if (!readerState.value || readerProgressBusy.value || !asset.value?.id) return
  const current = payload.value
  readerProgressBusy.value = action.kind
  readerProgressError.value = ''
  readerProgressMessage.value = ''
  try {
    const state = await idictation.readerProgress(asset.value.id, action)
    if (payload.value === current) {
      current.readerState = state
      readerProgressMessage.value = action.kind === 'save' ? t('reading.reading-position-saved') : t('reading.marked-as-read')
    }
  } catch (error) {
    if (payload.value === current) readerProgressError.value = error?.message || String(error)
  } finally {
    readerProgressBusy.value = ''
  }
}

async function toggleReaderBookmark(id) {
  if (readerBookmarkBusy.value || !readerBookmarks.value || !asset.value?.id) return
  const current = payload.value
  const desired = !readerBookmarks.value.includes(id)
  readerBookmarkBusy.value = id
  readerBookmarkError.value = null
  try {
    const collected = await idictation.readerBookmark(asset.value.id, id, desired)
    if (payload.value === current) {
      current.readerBookmarks = current.readerBookmarks.filter(bookmark => bookmark !== id)
      if (collected) current.readerBookmarks.push(id)
    }
  } catch (error) {
    if (payload.value === current) readerBookmarkError.value = { id, message: error?.message || String(error) }
  } finally {
    readerBookmarkBusy.value = ''
  }
}

async function loadStudyMaterial() {
  const id = asset.value?.id
  if (!isJiufenAsset(id) || !reviewMode.value) return
  materialError.value = ''
  try {
    const attempt = submission.value?.attemptId || submission.value?.sessionId || props.sessionId || tauriAttemptId
    const material = await jiufen.studyMaterial(id, 'reading', attempt)
    if (asset.value?.id === id) payload.value.studyMaterial = material
  } catch (failure) {
    if (asset.value?.id === id) materialError.value = failure?.message || String(failure)
  }
}

async function locateAnswer(questionId) {
  locatedSentences.value = payload.value?.studyMaterial?.questions?.[questionId]?.sentenceIds || []
  await nextTick()
  const target = [...document.querySelectorAll('#left [data-study-sentence]')]
    .find(node => locatedSentences.value.includes(node.dataset.studySentence))
  if (target) {
    target.scrollIntoView({ behavior: 'smooth', block: 'center' })
  } else {
    const translated = [...document.querySelectorAll('#left [data-translated-sentence]')]
      .find(node => locatedSentences.value.includes(node.dataset.translatedSentence))
    if (translated) {
      translated.closest('details').open = true
      translated.scrollIntoView({ behavior: 'smooth', block: 'center' })
    }
  }
}

const readingAttempt = useReadingAttempt()
let tauriAttemptId = ''
let nativeControls = null
const draftQueue = useDraftSaveQueue(writeTauriDraft)
const { error: draftError, saving: draftSaving } = draftQueue
function isSavedSuiteSwitch(to) {
  if (!suiteSwitchAssetId.value || to?.query?.suiteSessionId !== activeSuiteSessionId.value) return false
  const target = to.name === 'PracticeReadingSuiteReview'
    ? suiteSession.value?.sequence[Number(to.query.part)]?.assetId
    : to.params.assetId
  return target === suiteSwitchAssetId.value
}
useDraftLeaveGuard(async (to) => {
  if (isSavedSuiteSwitch(to)) return true
  if (endingSuite.value && suiteSession.value?.status === 'active') return false
  if (suiteSwitchAssetId.value && to) return false
  if (suiteOutdated.value) return Boolean((to || !document.hidden) && window.confirm(t('reading.suite-changed-leave')))
  if (!await flushReadingEdits()) return false
  if (idictationSending.value) {
    // A desktop close may interrupt the WebView only after this exact attempt
    // is durable. Route navigation still waits for the in-flight response.
    if (to || !tauriAttemptId) return false
    const state = await idictation.readingState(asset.value.id, tauriAttemptId)
    return state.attemptId === tauriAttemptId && (readingFrozen(state) || state.phase === 'completed')
  }
  if (props.embeddedSuiteReview || suiteSession.value?.status === 'completed') return true
  if (!canWriteDraft()) return
  if (submitting.value) return false
  if (to) commitPendingText()
  if (isEndlessMode.value) return draftQueue.flush()
  const wasRunning = timerRunning.value
  stopPracticeTimer()
  const saved = await (activeSuiteSessionId.value || tauriAttemptId ? draftQueue.save() : draftQueue.flush())
  if (!saved && wasRunning && !suiteOutdated.value) startPracticeTimer()
  return saved
}, (to, from) => !isSavedSuiteSwitch(to) && (to.path !== from.path ||
  ['mode', 'practiceMode', 'suiteSessionId', 'draftAttemptId', 'newRevision', 'endlessSessionId', 'readingVocabulary'].some(key => to.query[key] !== from.query[key])
  || (props.embeddedSuiteReview && to.query.part !== from.query.part)))
let snapshotMessageTimer = null

const {
  settingsPanelOpen,
  notesPanelOpen,
  settingsPanel,
  notesPanel,
  notesTextarea,
  notesText,
  notesReady,
  notesError,
  appendReadingNoteQuote,
  toggleSettingsPanel,
  toggleNotesPanel,
  handleSettingsDialogKeydown,
  handleNotesDialogKeydown,
  closeFloatingPanels,
  loadReadingNotes,
  flushReadingNotes,
  clearReadingNotesDraft
} = useReadingUiPreferences({
  assetSource: () => asset.value,
  persistenceEnabled: () => canAnnotate.value && pageAlive.value && examReady.value && !materialMode.value
})

const activeSuiteSessionId = computed(() => {
  if (materialMode.value || idictationExam.value) return ''
  const fromProp = String(props.suiteSessionId || '').trim()
  const fromQuery = Array.isArray(route.query.suiteSessionId)
    ? route.query.suiteSessionId[0]
    : route.query.suiteSessionId
  return fromProp || String(fromQuery || '').trim()
})
const pageTitle = computed(() => payload.value?.meta?.title || asset.value?.title || t('reading.reading-practice'))
watch(() => readingVocabAsset.value?.id, () => {
  readingVocabDialog.value?.close()
  readingVocabLocateStatus.value = ''
})
function readRouteQueryValue(key) {
  const value = route.query?.[key]
  return Array.isArray(value) ? value[0] : value
}
const activeEndlessSessionId = computed(() => {
  if (materialMode.value || idictationExam.value) return ''
  return String(readRouteQueryValue('endlessSessionId') || '').trim()
})

function normalizePracticeModeQueryValue(value) {
  return String(value || '').trim().toLowerCase()
}

const isEndlessMode = computed(() => {
  if (materialMode.value || idictationExam.value) return false
  const mode = normalizePracticeModeQueryValue(readRouteQueryValue('mode'))
  return mode === 'endless' && !activeSuiteSessionId.value
})
const isMemorizeMode = computed(() => {
  if (materialMode.value || idictationExam.value) return false
  const mode = normalizePracticeModeQueryValue(readRouteQueryValue('mode'))
  const practiceMode = normalizePracticeModeQueryValue(readRouteQueryValue('practiceMode'))
  return (mode === 'memorize' || practiceMode === 'memorize') && !props.sessionId
})
const activeMemorizeAttemptId = ref(String(readRouteQueryValue('memorizeAttemptId') || '').trim())
const headerSummary = computed(() => {
  if (materialMode.value) return t('reading.idictation-intensive-reading-text-and-sentence')
  if (!payload.value) return t('reading.preparing-reading-practice')
  const category = payload.value.meta?.category || asset.value?.category || t('reading.reading')
  const questionCount = suiteSession.value?.workflow?.passages[currentSuitePassageIndex.value]?.questionCount
    ?? (Number(payload.value.questionCount ?? payload.value.questionOrder?.length) || 0)
  const mode = activeSuiteSessionId.value
    ? t('reading.full-set-practice')
    : (isEndlessMode.value ? t('reading.endless-practice') : (isMemorizeMode.value ? t('reading.memorisation') : t('reading.single-passage')))
  return t('reading.questions', { p0: (category), p1: (questionCount), p2: (mode) })
})
const historyBack = computed(() => historyReturnPath(route))
// History wins, then the set being answered, then the library. Listening follows the same order.
const returnRoute = computed(() => historyBack.value || (activeSuiteSessionId.value
  ? { name: 'PracticeReadingSuite', params: { sessionId: activeSuiteSessionId.value } }
  : { name: 'PracticeLibrary' }))
const returnLabel = computed(() => (vocabularySourceMode.value ? t('reading.back-to-reading-vocabulary') : historyBack.value ? t('reading.back-to-history') : activeSuiteSessionId.value ? t('reading.back-to-the-set') : t('reading.back-to-the-reading-library')))
const replaySessionId = computed(() => String(props.sessionId || route.params.sessionId || '').trim())
const reviewMode = computed(() => Boolean(vocabularySourceMode.value || (submission.value
  && (replaySessionId.value || activeSuiteSessionId.value || isEndlessMode.value))))
const reviewSubmission = computed(() => reviewMode.value ? submission.value : null)
const isZyzImportedReview = computed(() => Boolean(replaySessionId.value && !activeSuiteSessionId.value
  && reviewSubmission.value?.attemptId?.startsWith('zyz-reading:')))
const nextLibraryReading = computed(() => reviewSubmission.value && !activeSuiteSessionId.value && !isEndlessMode.value
  ? nextPracticeLibraryEntry('reading', route.query, asset.value?.id)
  : null)
const pendingSingleReview = computed(() => Boolean(submission.value && !reviewMode.value))
const pendingCompletedSuiteReview = computed(() => Boolean(activeSuiteSessionId.value) && !replaySessionId.value
  && !props.embeddedSuiteReview && suiteSession.value?.status === 'completed')
watch(reviewSubmission, ready => { if (ready) void loadStudyMaterial() })
const practiceSuite = usePracticeSuite({
  activity: 'reading', suiteId: () => activeSuiteSessionId.value, assetId: () => String(props.assetId || route.params.assetId || '').trim(),
  session: suiteSession, readTimer: () => getPracticeTimerSnapshot()
})
const suiteSent = practiceSuite.sentLocked
const suiteOutdated = practiceSuite.outdated
watch(suiteOutdated, changed => { if (changed) stopPracticeTimer() })
// Sent answers and ended sets take no more edits.
const suiteFrozen = computed(() => !reviewMode.value && (suiteOutdated.value || suiteSent.value || practiceSuite.partSubmitted.value
  || ['cancelled', 'interrupted'].includes(suiteSession.value?.status)))
const readOnlyMode = computed(() => unavailableVersion.value || materialMode.value || reviewMode.value
  || Boolean(suiteSession.value && suiteFrozen.value)
  || (idictationExam.value && (!idictationState.value || idictationSending.value || idictationPending.value))
  || Boolean(replaySessionId.value) || pendingSingleReview.value || pendingCompletedSuiteReview.value || isMemorizeMode.value)
// Block interactions during the final flush, while leaving the draft writable.
const answersLocked = computed(() => readOnlyMode.value || practiceBusy.value
  || Boolean(suiteSession.value?.workflow && (!timerRunning.value || timerExpired.value)))
const {
  answeredCount,
  initializeAnswers: initializeReadingAnswers,
  assignAnswer,
  setAnswer,
  getAnswerValue,
  getRawAnswer,
  getAnswerEntries,
  hasAnswer,
  snapshotAnswers: snapshotAnswerMap
} = useReadingAnswers({
  payloadSource: () => payload.value,
  readOnlySource: readOnlyMode,
  onTrack: recordAnswerTimeline,
  onSyncNative: syncNativeControl,
  onMutate: (_questionId, _value, metadata) => {
    clearSnapshotMessage()
    submitError.value = ''
    // User edits (typed, ticked or dropped) autosave; hydration is untracked.
    if (metadata.changed && metadata.options.track) scheduleDraftAutosave()
  }
})
const {
  getInteraction,
  getDisplayLabel,
  isDragDropControl,
  dragInteractionStatus,
  handleWorkspaceClick,
  handleWorkspaceKeydown,
  handleDragStart,
  handleDragEnd,
  handleDragOver,
  handleDragLeave,
  handleDrop,
  dragSourceAt,
  dropTargetFor,
  dropDragPayload,
  clearDragSelection,
  syncDropzoneControl,
  syncPoolConsumedState,
  setReadOnlyDomControls
} = useReadingInteractions({
  payloadSource: controlPayload,
  displayMapSource: () => suiteDisplayMap.value,
  readOnlyModeSource: answersLocked,
  getAnswerValue,
  getRawAnswer,
  assignAnswer,
  recordQuestionVisit: (questionId) => recordQuestionVisit(questionId)
})
const touchDrag = useTouchDrag({
  root: shellRef,
  drag: { sourceAt: dragSourceAt, targetFor: dropTargetFor, drop: dropDragPayload, clearSelection: clearDragSelection },
  resetOn: [() => answersLocked.value, () => payload.value, () => props.assetId, () => idictationPart.value]
})
nativeControls = useNativeAnswerControls({
  payloadSource: controlPayload,
  readOnlySource: () => answersLocked.value,
  getInteraction,
  getRawAnswer,
  getAnswerEntries: () => idictationExam.value && visibleQuestionPayload.value
    ? visibleQuestionPayload.value.questionOrder.map(id => [id, getRawAnswer(id)])
    : getAnswerEntries(),
  setAnswer,
  isDragDropControl,
  syncDropzoneControl,
  onAnswerInput: (questionIds) => {
    questionIds.forEach((questionId) => recordQuestionVisit(questionId))
  }
})
// A saved attempt arrives before its asset has been verified. The question
// area only mounts once that check succeeds. Mark the current controls after
// Vue renders them, including when a different Part replaces their markup.
watch(
  [examReady, shellRef, () => reviewSubmission.value?.answerComparison, () => payload.value?.questionGroups, idictationPart],
  ([ready, shell, comparison]) => {
    if (!ready || !shell || !pageAlive.value) return
    const visible = idictationExam.value && comparison
      ? Object.fromEntries(visibleQuestionPayload.value.questionOrder.map(id => [id, comparison[id]]))
      : comparison
    applyResultsToQuestionArea(
      visible || null,
      payload.value?.questionDisplayMap || null,
      nativeControls.resolveNativeQuestionIds,
      shell
    )
  },
  { flush: 'post' }
)
const {
  timerRunning,
  activeElapsedMs,
  timerExpired,
  suiteTimerReady,
  formattedTimer,
  applySuiteTimerState,
  applyPracticeTimerState,
  getPracticeTimerSnapshot,
  resolvePracticeTiming,
  startPracticeTimer,
  stopPracticeTimer,
  toggleTimer: togglePracticeTimer,
  resetPracticeTimerClock,
  setPracticeTimerElapsedSeconds
} = useReadingTimer({
  enabled: timerEnabled,
  activeSuiteSessionId,
  reviewMode,
  suiteTimerSource: () => suiteSession.value?.timer,
  onAutoSubmit: () => submitAnswers(false, true)
})
const {
  coachQuery,
  coachLoading,
  coachError,
  coachResponse,
  coachRemembered,
  selectedContext,
  readingCoachOpen,
  llmReviewStatus,
  llmReviewMessage,
  canAskCoach,
  coachStatusText,
  coachTranscript,
  coachFollowUps,
  coachFeedback,
  coachAdjustments,
  coachMemoryCards,
  coachReaskableId,
  coachNotice,
  coachHistoryFailed,
  coachRetryKind,
  retryCoachQuery,
  reloadCoachHistory,
  resetReadingCoachState,
  setReadingCoachOpen,
  hydrateReadingCoachFromSubmission,
  toggleReadingCoachPanel,
  refreshSelectedContext,
  clearSelectedContext,
  askCoach,
  askCoachFollowUp,
  reaskCoachMessage,
  submitCoachFeedback,
  confirmCoachMemoryCard,
  dismissCoachMemoryCard,
  runCoachQuickAction,
  runCoachSelectionAction,
  runAutomaticReviewCoach,
  forgetRememberedPreference
} = useReadingCoach({
  submissionSource: () => reviewSubmission.value,
  setSubmission: (nextSubmission) => {
    submission.value = nextSubmission
  },
  assetIdSource: () => submission.value?.examId || asset.value?.id || props.assetId,
  resolveCoachMode: () => {
    if (activeSuiteSessionId.value) return 'suite'
    if (isEndlessMode.value) return 'endless'
    return props.sessionId || route.params.sessionId ? 'review' : 'single'
  },
  readCoachEnabled: () => canAnnotate.value && readingCoachEnabled.value && !materialMode.value,
  readSelectedContext: () => readSelectedContext(getDisplayLabel),
  readActiveQuestionId: () => activeQuestionId.value,
  getDisplayLabel,
  formatReviewAnswer,
  flushActiveQuestionVisit,
  onSubmissionHydrated: (loadedSubmission) => {
    restoreSubmittedMetadata(loadedSubmission)
    if (loadedSubmission?.answers) {
      Object.entries(loadedSubmission.answers).forEach(([questionId, value]) => {
        assignAnswer(questionId, value)
      })
    }
    syncDomAnswers()
  }
})
// Same gate as the coach panel/FAB: a submitted attempt with the coach enabled.
const canAskCoachFromSelection = computed(() => Boolean(reviewSubmission.value) && readingCoachEnabled.value)
const canLookupDictionary = computed(() => Boolean(reviewSubmission.value) || materialMode.value || vocabularySourceMode.value)
const sentenceAnalysisEnabled = computed(() => Boolean(reviewSubmission.value) && !materialMode.value && !vocabularySourceMode.value)
const sentenceSelection = ref(null)
watch([() => asset.value?.id, sentenceAnalysisEnabled], () => { sentenceSelection.value = null })
const {
  canAnalyzeSelection,
  openSentenceAnalysis,
  lookupTermInDictionary,
  saveTermToVocab,
  selectionToolbarVisible,
  selectionVocabTerm,
  selectionToolbarStyle,
  selectionHasMark,
  keepSelectionToolbar,
  highlightSnapshot,
  highlightRestoreWarning,
  dictionaryBubble,
  normalizeHighlightSnapshot: normalizeHighlightSnapshotState,
  resetHighlightUiState: resetHighlightUiStateFromComposable,
  flushHighlightWrites,
  restoreHighlightsFromRecords,
  applySelectionHighlight,
  applySelectionNote,
  removeSelectionHighlight,
  saveDictionaryBubbleWord,
  lookupSelectionWord,
  closeSelectionToolbar,
  closeDictionaryBubble,
  attachHighlightDocumentListeners,
  detachHighlightDocumentListeners,
  hydrateHighlightsFromStore,
  hydrateVocabularyOccurrences,
  locateVocabularyOccurrence,
  getTextNodes
} = useReadingHighlights({
  assetIdSource: () => asset.value?.id || props.assetId,
  vocabularySourceTitle: () => pageTitle.value,
  vocabularyOccurrenceId: () => typeof route.query.vocabularyOccurrence === 'string' ? route.query.vocabularyOccurrence : null,
  reviewModeSource: () => reviewMode.value || materialMode.value,
  // Marks made while reviewing a submitted attempt belong to that attempt.
  persistsMarks: () => canAnnotate.value && !materialMode.value && !vocabularySourceMode.value,
  dictionaryLookupEnabled: () => canLookupDictionary.value,
  sentenceAnalysisEnabled: () => sentenceAnalysisEnabled.value,
  onSentenceAnalysis: selection => { sentenceSelection.value = selection },
  getAttemptId: () => reviewSubmission.value?.attemptId || (isMemorizeMode.value ? activeMemorizeAttemptId.value : tauriAttemptId),
  getReadingPart: () => idictationExam.value ? idictationPart.value : null,
  ensureAttemptId: () => {
    if (readOnlyMode.value || !examReady.value) return ''
    if (!tauriAttemptId) {
      tauriAttemptId = readingAttempt.newAttemptId()
    }
    return tauriAttemptId
  },
  onAttemptEnsured: () => {
    if (canWriteDraft()) return draftQueue.ensureStored()
  },
  appendReadingNoteQuote,
  contextMenuEnabledSource: () => canAnnotate.value && examReady.value && !materialMode.value && !vocabularySourceMode.value
    && !isMemorizeMode.value && !pendingSingleReview.value && !suiteFrozen.value
})

function saveSentenceWord(entry) {
  return saveTermToVocab(entry, asset.value?.id || props.assetId, tauriAttemptId || null)
}

function askCoachAboutSentence({ text, analysis }) {
  if (!canAskCoachFromSelection.value || !sentenceSelection.value) return
  const paragraphText = sentenceSelection.value.paragraphText
  sentenceSelection.value = null
  setReadingCoachOpen(true)
  void runCoachSelectionAction('sentence_analysis', {
    text: Array.from(text).slice(0, 500).join(''),
    scope: 'passage',
    paragraphLabels: [],
    questionNumbers: [],
    sentenceText: text,
    paragraphText,
    analysis
  }, 'selection_bar')
}

// Capture the selection first: it is lost once focus moves to the coach panel.
function askCoachFromSelection() {
  if (!canAskCoachFromSelection.value) return
  const captured = readSelectedContext(getDisplayLabel)
  if (!captured?.text) return
  setReadingCoachOpen(true)
  void runCoachSelectionAction('explain_selection', captured, 'selection_bar')
}
const canSubmit = computed(() => Boolean(
  asset.value
  && !idictationPreview.value
  && payload.value
  && !loading.value
  && !practiceBusy.value && !suiteOutdated.value
  && (!readOnlyMode.value || (suiteSession.value && (suiteSent.value || suiteSubmitFailed.value === 'whole')) || (idictationPending.value && !submission.value && !reviewMode.value && !replaySessionId.value))
  && examReady.value
))
const canRecycleSubmittedAttempt = computed(() => Boolean(
  reviewSubmission.value
  && !idictationExam.value
  && !activeSuiteSessionId.value
  && !isEndlessMode.value
  && !submitting.value
))
const readingPageClassList = computed(() => ({
  ...displayClassList.value,
  'reading-memorize-mode': isMemorizeMode.value,
  'reading-pane-resizing': dividerDragging.value,
  'exam-mode': !readOnlyMode.value,
  'material-mode': materialMode.value
}))
// Suite runs map passage n to Part n; single practice follows the category.
const navCategory = computed(() => (
  activeSuiteSessionId.value && currentSuitePassageIndex.value >= 0
    ? `P${currentSuitePassageIndex.value + 1}`
    : String(payload.value?.meta?.category || asset.value?.category || 'P1')
))
const partIndex = computed(() => {
  const match = navCategory.value.toUpperCase().match(/P([123])/)
  return match ? Number(match[1]) : 1
})
const subHeaderInstruction = computed(() => {
  const order = Array.isArray(payload.value?.questionOrder) ? payload.value.questionOrder : []
  const labels = order
    .flatMap((questionId) => (String(getDisplayLabel(questionId)).match(/\d+/g) || []).map(Number))
    .filter((value) => Number.isFinite(value))
  if (!labels.length) return ''
  const first = Math.min(...labels)
  const last = Math.max(...labels)
  return first === last
    ? `Read the text and answer question ${first}.`
    : `Read the text and answer questions ${first}-${last}.`
})
const noteEntries = computed(() => (
  (highlightSnapshot.value || []).filter((entry) => entry.kind === 'note')
))
const primaryButtonLabel = computed(() => {
  if (submitting.value) return t('listening.submitting')
  if (idictationPending.value) return idictationState.value.phase === 'prepared'
    ? t('providers.idictation.send-saved-submission') : t('providers.idictation.check-receipt')
  if (isMemorizeMode.value) return t('reading.exit-memorisation')
  if (suiteSession.value?.workflow && suiteSession.value.flowMode === 'simulation') return t('reading.submit-full-set')
  return t('listening.submit-answers')
})
const primaryButtonDisabled = computed(() => {
  if (isMemorizeMode.value) return leaving.value
  return suiteSent.value || !canSubmit.value || Boolean(suiteSession.value?.workflow && !reviewMode.value && !timerRunning.value)
})
const resetButtonDisabled = computed(() => {
  if (idictationPending.value) return true
  if (isMemorizeMode.value) return leaving.value
  if (reviewMode.value) return !canRecycleSubmittedAttempt.value || leaving.value
  return answersLocked.value
})
const endlessStatusText = computed(() => {
  if (endlessCountdown.value > 0 && endlessNextAssetId.value) {
    return t('reading.endless-mode-opening-the-next-passage', { p0: (endlessCountdown.value) })
  }
  return t('reading.endless-mode-opens-the-next-passage')
})
const officialReviewExplanations = computed(() => (
  reviewMode.value && payload.value?.reviewExplanations
    ? payload.value.reviewExplanations
    : null
))
const officialPassageNotes = computed(() => {
  const notes = officialReviewExplanations.value?.passageNotes
  return Array.isArray(notes)
    ? notes
        .map((note, index) => ({
          paragraphId: note?.paragraphId,
          blockId: note?.blockId,
          sourceText: note?.sourceText,
          label: String(note?.label || t('reading.paragraph', { p0: (index + 1) })).trim(),
          text: String(note?.text || '').trim()
        }))
        .filter((note) => note.text)
    : []
})
const officialQuestionExplanationSections = computed(() => {
  const sections = officialReviewExplanations.value?.questionExplanations
  const normalized = Array.isArray(sections)
    ? sections
        .map((section, index) => normalizeOfficialQuestionExplanationSection(section, index))
        .filter(Boolean)
    : []
  if (!reviewMode.value) return normalized
  const existing = new Set(normalized.flatMap(section => section.items.map(item => item.questionId)))
  const recovered = Object.entries(payload.value?.studyMaterial?.questions || {})
    .filter(([id, item]) => !existing.has(id) && item.analyses?.length)
    .map(([questionId, item]) => ({
      questionId,
      questionNumber: getQuestionOfficialNumber(questionId),
      text: item.analyses.map(analysis => analysis.text).join('\n')
    }))
  if (recovered.length) {
    const official = normalized.find(section => section.sectionTitle === '官方解析')
    if (official) official.items.push(...recovered)
    else normalized.push({ sectionTitle: '官方解析', items: recovered, text: '', mode: '' })
  }
  return normalized
})
const suiteSequence = computed(() => (
  Array.isArray(suiteSession.value?.sequence) ? suiteSession.value.sequence : []
))
const currentSuitePassageIndex = computed(() => {
  const currentAssetId = String(asset.value?.id || props.assetId || route.params.assetId || '').trim()
  if (!currentAssetId) return -1
  return suiteSequence.value.findIndex((entry) => (
    String(entry?.assetId || '').trim() === currentAssetId
    || String(entry?.examId || '').trim() === currentAssetId
  ))
})
const canSwitchSuiteParts = computed(() => props.embeddedSuiteReview
  || suiteSession.value?.status === 'completed' || ['simulation', 'classic'].includes(suiteSession.value?.flowMode))
const canNavigateSuitePassagePrev = computed(() => canSwitchSuiteParts.value
  && canOpenSuiteEntry(suiteSequence.value[currentSuitePassageIndex.value - 1], currentSuitePassageIndex.value - 1))
const canNavigateSuitePassageNext = computed(() => canOpenSuiteEntry(suiteSequence.value[currentSuitePassageIndex.value + 1], currentSuitePassageIndex.value + 1))
const suitePartSummaries = computed(() => {
  if (!activeSuiteSessionId.value || !suiteSequence.value.length) return null
  const summaries = {}
  suiteSequence.value.forEach((entry, index) => {
    const sessionId = String(entry?.sessionId || entry?.attemptId || '').trim()
    const passage = suiteSession.value.workflow?.passages[index]
    const total = passage?.questionCount || Number(entry?.scoreInfo?.totalQuestions) || null
    summaries[`p${index + 1}`] = {
      answeredCount: passage?.answeredCount ?? (entry?.status === 'submitted' ? (total ?? 0) : 0),
      total: total ?? undefined,
      displayMap: props.reviewDisplayMaps?.[index] || passage?.displayMap,
      answerComparison: props.reviewAnswerComparisons?.[index],
      link: canSwitchSuiteParts.value && canOpenSuiteEntry(entry, index) && (entry.status !== 'submitted' || sessionId)
        ? { assetId: entry.assetId, sessionId: entry.status === 'submitted' ? sessionId : null, index }
        : null
    }
  })
  return summaries
})
const analysisSignals = computed(() => submission.value?.analysisSignals || submission.value?.analysisArtifacts?.analysisSignals || null)
const singleAttemptAnalysis = computed(() => submission.value?.singleAttemptAnalysis || submission.value?.analysisArtifacts?.singleAttemptAnalysis || null)
const singleAttemptAnalysisLlm = computed(() => (
  submission.value?.singleAttemptAnalysisLlm
  || submission.value?.analysisArtifacts?.singleAttemptAnalysisLlm
  || null
))
const singleAttemptLlmDiagnosis = computed(() => (
  Array.isArray(singleAttemptAnalysisLlm.value?.diagnosis)
    ? singleAttemptAnalysisLlm.value.diagnosis
        .map((entry, index) => ({
          code: String(entry?.code || entry?.type || `coach_diag_${index + 1}`),
          reason: String(entry?.reason || entry?.message || '').trim()
        }))
        .filter((entry) => entry.reason)
    : []
))
const singleAttemptLlmActions = computed(() => (
  Array.isArray(singleAttemptAnalysisLlm.value?.nextActions)
    ? singleAttemptAnalysisLlm.value.nextActions
        .map((entry, index) => ({
          type: String(entry?.type || `coach_action_${index + 1}`),
          target: String(entry?.target || 'reading').trim() || 'reading',
          instruction: String(entry?.instruction || entry?.action || '').trim()
        }))
        .filter((entry) => entry.instruction)
    : []
))
const singleAttemptLlmQuestionAnalyses = computed(() => (
  Array.isArray(singleAttemptAnalysisLlm.value?.reviewQuestionAnalyses)
    ? singleAttemptAnalysisLlm.value.reviewQuestionAnalyses
        .map((entry, index) => {
          const rawQuestionNumber = String(entry?.questionNumber || entry?.questionId || '').replace(/^q/i, '').trim()
          const questionLabel = t('listening.question-2', { p0: (rawQuestionNumber || index + 1) })
          return {
            questionLabel,
            likelyMistake: String(entry?.likelyMistake || '').trim(),
            whyUserChoseWrong: String(entry?.whyUserChoseWrong || '').trim(),
            whyCorrectAnswerWorks: String(entry?.whyCorrectAnswerWorks || '').trim(),
            whyWrongAnswerFails: String(entry?.whyWrongAnswerFails || '').trim(),
            nextRule: String(entry?.nextRule || '').trim()
          }
        })
        .filter((entry) => (
          entry.likelyMistake
          || entry.whyUserChoseWrong
          || entry.whyCorrectAnswerWorks
          || entry.whyWrongAnswerFails
          || entry.nextRule
        ))
    : []
))
const analysisKindRows = computed(() => {
  const rows = singleAttemptAnalysis.value?.radar?.byQuestionKind
  if (Array.isArray(rows) && rows.length) {
    return rows
  }
  const fallback = submission.value?.questionTypePerformance || {}
  return Object.values(fallback)
})

function clearSnapshotMessage() {
  snapshotMessage.value = ''
  if (snapshotMessageTimer) {
    clearTimeout(snapshotMessageTimer)
    snapshotMessageTimer = null
  }
}

function showSnapshotMessage(message, durationMs = 4200) {
  clearSnapshotMessage()
  snapshotMessage.value = message
  snapshotMessageTimer = setTimeout(() => {
    snapshotMessage.value = ''
    snapshotMessageTimer = null
  }, durationMs)
}

function resetAttemptReviewState() {
  attemptReviewComparison.value = null
  attemptReviewLoading.value = false
  attemptReviewStatus.value = 'idle'
  attemptReviewError.value = ''
  attemptReviewContent.value = ''
  attemptReviewToolCalls.value = []
}

async function loadAttemptReviewComparison() {
  if (props.embeddedSuiteReview || !featureFlags.readingAttemptReviewV1 || !submission.value?.attemptId || !asset.value?.id) {
    resetAttemptReviewState()
    return
  }
  attemptReviewLoading.value = true
  attemptReviewError.value = ''
  try {
    attemptReviewComparison.value = await learningRepository.compareAttemptsForAsset({
      assetId: asset.value.id,
      limit: 5,
      minimumGapHours: 12
    })
    attemptReviewStatus.value = 'idle'
  } catch (error) {
    attemptReviewComparison.value = null
    attemptReviewStatus.value = 'error'
    attemptReviewError.value = error?.message || t('reading.previous-practice-data-is-temporarily-unavailable')
  } finally {
    attemptReviewLoading.value = false
  }
}

async function runAttemptReview() {
  const attemptId = String(submission.value?.attemptId || '').trim()
  if (!featureFlags.readingAttemptReviewV1 || !attemptId || attemptReviewStatus.value === 'loading') return
  attemptReviewStatus.value = 'loading'
  attemptReviewError.value = ''
  attemptReviewContent.value = ''
  attemptReviewToolCalls.value = []
  try {
    const outcome = await learningRepository.runAttemptReview({ attemptId })
    attemptReviewContent.value = String(outcome?.content || '').trim()
    if (outcome?.runId) {
      const record = await learningRepository.getAgentRun(outcome.runId)
      attemptReviewToolCalls.value = Array.isArray(record?.toolCalls) ? record.toolCalls : []
    }
    attemptReviewStatus.value = 'success'
  } catch (error) {
    attemptReviewStatus.value = 'error'
    attemptReviewError.value = error?.message || t('reading.ai-comparison-is-temporarily-unavailable')
  }
}

const practicePreferencesReady = ref(false)
onMounted(async () => {
  if (!pageAlive.value) return
  await initializeDisplayPreferences()
  if (!pageAlive.value) return
  await loadReadingCoachPreference()
  if (!pageAlive.value) return
  practicePreferencesReady.value = true
})

// The coach context follows the learner's selection live; chips never re-read the DOM.
let stopSelectionWatch = () => {}
onMounted(() => {
  stopSelectionWatch = watchSelectionContext(getDisplayLabel, (captured) => {
    selectedContext.value = captured
  })
})

onBeforeUnmount(() => {
  stopSelectionWatch()
  cancelSubmittedViewport()
  clearReadingSearchFocus?.()
  pageAlive.value = false
  assetLoadGeneration++
  // Leaving the page closes the coach stream; a late reply must not land in a
  // transcript nobody is looking at.
  resetReadingCoachState()
  flushActiveQuestionVisit()
  stopPracticeTimer()
  draftQueue.reset()
  clearEndlessTimer()
  if (isMemorizeMode.value) void finishActiveMemorizeSession()
  clearSnapshotMessage()
  detachHighlightDocumentListeners()
  clearReadingAsset()
})

// One route transition can replace the passage, session and mode together.
// Wait for preferences once and load only the resulting practice identity.
const practiceLoadKey = [
  practicePreferencesReady,
  () => props.assetId,
  () => props.sessionId,
  activeSuiteSessionId,
  activeEndlessSessionId,
  () => readRouteQueryValue('mode'),
  () => readRouteQueryValue('practiceMode'),
  () => readRouteQueryValue('newRevision'),
  requestedDraftAttemptId,
  vocabularySourceMode
]
watch(practiceLoadKey, () => {
  if (practicePreferencesReady.value) void loadAsset()
})

function startCurrentRevision() {
  return router.push({ query: { ...route.query, draftAttemptId: undefined, newRevision: '1' } })
}

// Hydration, reset and Part navigation sync their own controls. Native input
// and timer ticks must leave the currently edited DOM alone.
watch([answersLocked, () => payload.value?.questionGroups], ([readOnly, groups], [, previousGroups]) => {
  if (!examReady.value || materialMode.value || !groups?.length) return
  if (groups !== previousGroups) syncDomAnswers()
  setReadOnlyDomControls(readOnly)
}, { flush: 'post' })

let clearReadingSearchFocus

watch(() => route.fullPath, updateReadingSearchFocus, { flush: 'post' })

function updateReadingSearchFocus() {
  clearReadingSearchFocus?.()
  clearReadingSearchFocus = route.name === 'PracticeReading' && examReady.value && !materialMode.value
    && asset.value?.id === route.params.assetId && shellRef.value
    ? focusReadingSearchMatch(shellRef.value, route.query, asset.value?.fingerprint)
    : undefined
}

async function loadAsset() {
  if (!pageAlive.value) return
  const generation = ++assetLoadGeneration
  const isCurrent = () => pageAlive.value && generation === assetLoadGeneration
  if (examReady.value && !suiteOutdated.value && (!await flushReadingEdits() || !isCurrent())) return
  examReady.value = false
  idictationState.value = null
  unavailableVersion.value = false
  previousVersionRecord.value = null
  detachHighlightDocumentListeners()
  draftQueue.reset()
  tauriAttemptId = ''
  const normalizedAssetId = String(props.assetId || route.params.assetId || '').trim()
  const replaySessionId = String(props.sessionId || route.params.sessionId || '').trim()
  if (localRecord.value?.assetId !== normalizedAssetId
    || (replaySessionId && localRecord.value?.id !== replaySessionId)) localRecord.value = null
  if (!normalizedAssetId) {
    error.value = t('reading.the-reading-material-id-is-missing')
    return
  }
  clearReadingAssetError()
  submitError.value = ''
  clearSnapshotMessage()
  submission.value = null
  materialError.value = ''
  reviewLoadError.value = ''
  reviewLoading.value = false
  locatedSentences.value = []
  readerProgressError.value = ''
  readerProgressMessage.value = ''
  resetAttemptReviewState()
  suiteSession.value = props.reviewSession || null
  practiceSuite.awaitingStatus.value = false
  suiteOutdated.value = false
  suiteSubmitFailed.value = false
  resetAttemptMetadata()
  resetReadingCoachState()
  closeFloatingPanels()
  resetHighlightUiStateFromComposable()
  clearReadingNotesDraft()
  clearEndlessTimer()
  resetPracticeTimerClock()
  endlessNextAssetId.value = ''
  let restoredTimer = null
  let savedDraft = null
  const openExam = idictationExam.value && !replaySessionId && !vocabularySourceMode.value
  localRecordLoading.value = openExam || Boolean(replaySessionId) || (isJiufenAsset(normalizedAssetId) && route.query.resume === '1')
  try {
    let savedDetail = null
    if (openExam) {
      const state = await prepareReadingPractice(normalizedAssetId)
      if (!isCurrent()) return
      idictationState.value = state
    }
    if (replaySessionId && !props.embeddedSuiteReview) {
      const target = await suiteReviewLocation(replaySessionId, activeSuiteSessionId.value, route.query.question)
      if (!isCurrent()) return
      if (target) {
        await router.replace(target)
        return
      }
    }
    if (replaySessionId) {
      // The original answers stay available even if the bundled passage is
      // absent on this device or has been replaced since the attempt.
      savedDetail = props.reviewDetail || await loadLocalCompletedDetail('reading', normalizedAssetId, replaySessionId).catch(failure => {
        if (isCurrent()) localRecord.value = null
        throw failure
      })
      if (!isCurrent()) return
      localRecord.value = savedDetail.attempt
    } else if (!activeSuiteSessionId.value && isJiufenAsset(normalizedAssetId) && route.query.resume === '1') {
      savedDraft = await getOpenReadingDraft(normalizedAssetId)
      if (!isCurrent()) return
      localRecord.value = savedDraft.attempt
      if (!localRecord.value) throw new Error(t('listening.this-draft-no-longer-exists-return'))
    }
    if (!savedDraft && !replaySessionId && isTauriRuntime() && !materialMode.value
      && !vocabularySourceMode.value && !isMemorizeMode.value) {
      // Pair the answers with a version obtained before reading the draft.
      if (activeSuiteSessionId.value) {
        await practiceSuite.load()
        if (!isCurrent()) return
      }
      const requestedAttemptId = readRouteQueryValue('draftAttemptId') || idictationState.value?.attemptId
      if (idictationState.value?.attemptId && requestedAttemptId !== idictationState.value.attemptId) {
        throw new Error(t('providers.idictation.resume-original-attempt'))
      }
      savedDraft = practiceSuite.entry?.value?.snapshot?.detail || await getOpenReadingDraft(
        normalizedAssetId, activeSuiteSessionId.value, activeEndlessSessionId.value, requestedAttemptId
      )
      if (!isCurrent()) return
      if (requestedAttemptId && !savedDraft.attempt) throw new Error(t('reading.this-draft-has-ended-return-to'))
    }
    localRecordLoading.value = false
    const selected = practiceSuite.entry?.value
    if (selected?.missingSnapshot) throw new Error(selected.loadError || t('providers.jiufen.loading-interrupted'))
    const data = await loadReadingAsset(normalizedAssetId, { snapshot: selected?.snapshot?.asset })
    if (!isCurrent() || !data) return
    if (vocabularySourceMode.value && isTauriRuntime()) {
      void rememberReadingVocabSource(normalizedAssetId, pageTitle.value).catch(error => {
        console.warn('Unable to save the reading vocabulary source visit', error)
      })
    }
    if (materialMode.value) {
      initializeReadingAnswers(data.payload)
      await nextTick()
      if (!isCurrent()) return
      const sentenceId = route.query.sentenceId
      if (typeof sentenceId === 'string' && /^idictation-reader-\d+-v\d+-s\d+$/.test(sentenceId)) {
        const node = [...document.querySelectorAll('#left [data-study-sentence]')]
          .find(node => node.dataset.studySentence === sentenceId)
        if (node) {
          locatedSentences.value = [sentenceId]
          node.scrollIntoView({ block: 'center' })
          return
        }
      }
      readingPassagePane.value?.restoreReadingPosition(readerState.value?.position)
      if (vocabularySourceMode.value) restoreHighlightsFromRecords([])
      return
    }
    if (vocabularySourceMode.value) {
      initializeReadingAnswers(data.payload)
      examReady.value = true
      await nextTick()
      if (!isCurrent()) return
      setReadOnlyDomControls(true)
      restoreHighlightsFromRecords([])
      attachHighlightDocumentListeners()
      return
    }
    if (isEndlessMode.value && !(await reconcileEndlessRoute(isCurrent))) {
      return
    }
    if (!isCurrent()) return
    initializeReadingAnswers(data?.payload, { prefillAnswerKey: isMemorizeMode.value })
    if (activeSuiteSessionId.value) {
      try {
        if (!suiteSession.value) await practiceSuite.load()
        if (!isCurrent()) return
        const entry = suiteSession.value.sequence.find(item => item.assetId === normalizedAssetId)
        if (!entry) throw new Error(t('reading.this-passage-does-not-belong-to'))
        if (!replaySessionId && entry.status === 'submitted') {
          await router.replace(practiceSuite.location(entry.index, route.query.question))
          return
        }
        if (!replaySessionId && suiteSession.value.sequence.some(item => item.assetVersionUnavailable)) {
          unavailableVersion.value = true
          localRecord.value = savedDraft?.attempt || null
          return
        }
        if (!replaySessionId && suiteSession.value.workflow && suiteSession.value.flowMode !== 'simulation' && entry.index !== suiteSession.value.currentIndex) {
          throw new Error(t('reading.resume-the-current-passage-from-the'))
        }
      } catch (suiteLoadError) {
        if (!replaySessionId) {
          throw suiteLoadError
        }
        console.warn('加载套题进度失败，继续回放已提交阅读记录:', suiteLoadError)
        suiteSession.value = null
      }
    }
    if (replaySessionId) {
      await loadSubmittedSession(replaySessionId, isCurrent, savedDetail)
    } else if (isTauriRuntime() && !isMemorizeMode.value) {
      previousVersionRecord.value = savedDraft?.previousVersionAttempt || null
      if (savedDraft?.assetVersionUnavailable) {
        if (activeSuiteSessionId.value || isEndlessMode.value || idictationPending.value || readRouteQueryValue('newRevision') !== '1') {
          unavailableVersion.value = true
          localRecord.value = savedDraft.attempt
          return
        }
        previousVersionRecord.value = savedDraft.attempt
        localRecord.value = null
        savedDraft = { attempt: null }
      }
      restoredTimer = await hydrateOpenDraft(
        normalizedAssetId,
        activeSuiteSessionId.value || null,
        activeEndlessSessionId.value || null,
        isCurrent,
        savedDraft
      )
    }
    if (!isCurrent()) return
    examReady.value = true
    loadReadingNotes()
    if (suiteSession.value && !suiteSession.value.workflow) applySuiteTimerState()
    else if (!suiteSession.value && restoredTimer) applyPracticeTimerState(restoredTimer)
  } catch (loadError) {
    if (!isCurrent()) return
    console.error('加载阅读资源失败:', loadError)
    const message = loadError?.message || String(loadError)
    if (savedDraft?.attempt) localRecord.value = savedDraft.attempt
    unavailableVersion.value = savedDraft?.assetVersionUnavailable === true
    error.value = localRecord.value ? t('reading.this-passage-is-unavailable-your-local', { p0: (message) }) : message
    examReady.value = false
    return
  } finally {
    if (isCurrent()) localRecordLoading.value = false
  }
  if (isCurrent() && examReady.value && !materialMode.value && asset.value && payload.value) {
    await ensureMemorizeSession(isCurrent)
    if (!isCurrent()) return
    await nextTick()
    if (!isCurrent()) return
    syncDomAnswers()
    if (isTauriRuntime() && suiteSession.value?.canAnnotate !== false) {
      const attemptScope = (isMemorizeMode.value ? activeMemorizeAttemptId.value : tauriAttemptId) || replaySessionId || null
      const passageDocument = getTextNodes(readingPassagePane.value?.$el).map(node => node.textContent || '').join('').trim()
      await hydrateHighlightsFromStore(asset.value.id, attemptScope, passageDocument || null, RESTORED_ANNOTATION_KINDS)
      if (!isCurrent()) return
    }
    restoreHighlightsFromRecords(highlightSnapshot.value)
    attachHighlightDocumentListeners()
    const position = suiteSession.value?.workflow?.passages[currentSuitePassageIndex.value]?.position
    if (!props.embeddedSuiteReview) {
      if (position) {
        document.querySelector('#left')?.scrollTo(0, position.passage || 0)
        document.querySelector('#right')?.scrollTo(0, position.questions || 0)
      }
      const questionId = readRouteQueryValue('question')
      if ((activeSuiteSessionId.value || reviewMode.value) && questionId) void scrollToQuestion(questionId)
    }
    applyMemorizeStudyLayer()
    const resumeSuite = route.query.suiteContinue === '1' || route.query.suiteStart === '1'
    if (suiteSession.value?.workflow) {
      applySuiteTimerState(suiteSession.value.workflow.elapsedMs, resumeSuite && !readOnlyMode.value)
    }
    if (suiteSession.value?.workflow && suiteFrozen.value) {
      // The saved clock may still say running; here it stands still.
      stopPracticeTimer()
      setReadOnlyDomControls(true)
    } else if (readOnlyMode.value) {
      const seconds = idictationPending.value ? Number(idictationState.value.durationMs || 0) / 1000 : submission.value?.duration
      setPracticeTimerElapsedSeconds(Math.max(0, Number(seconds || 0)))
      setReadOnlyDomControls(true)
    } else if (suiteSession.value?.workflow) {
      if (resumeSuite) {
        const repeated = route.query.suiteStart === '1'
          ? String(route.query.suiteRepeated || '').split(',').filter(category => /^P[1-3]$/.test(category))
          : []
        if (repeated.length) showSnapshotMessage(t('reading.you-ve-already-covered-all-passages', { p0: (repeated.join('、')) }))
        const query = { ...route.query, suiteContinue: undefined, suiteStart: undefined, suiteRepeated: undefined }
        void router.replace({ query })
      }
    } else if (restoredTimer?.running !== false) {
      // A draft paused by the student reopens paused.
      startPracticeTimer()
    }
    if (props.embeddedSuiteReview) {
      emit('suite-review-ready', {
        attemptId: replaySessionId,
        position,
        focus: id => { if (isCurrent()) activeQuestionId.value = id }
      })
    } else if (route.query.focusSearch) updateReadingSearchFocus()
  }
}

watch(
  () => [reviewSubmission.value?.attemptId || '', asset.value?.id || ''],
  ([attemptId, assetId], previous) => {
    if (attemptId && assetId && (attemptId !== previous?.[0] || assetId !== previous?.[1])) {
      void loadAttemptReviewComparison()
    }
  },
  { flush: 'post' }
)

async function loadSubmittedSession(sessionId, isCurrent, detail) {
  const loadedSubmission = mapHistoryDetailToSubmission(detail)
  if (!isCurrent() || materialMode.value) return
  if (loadedSubmission?.status !== 'completed') {
    throw new Error(t('reading.no-submitted-reading-record-was-found'))
  }
  const expectedAssetId = String(asset.value?.id || '').trim()
  const actualAssetId = String(loadedSubmission.assetId || loadedSubmission.examId || '').trim()
  if (expectedAssetId && actualAssetId && expectedAssetId !== actualAssetId) {
    throw new Error(t('reading.the-reading-record-does-not-match'))
  }
  const matchedImport = detail.attempt.annotations?.find(item => item.scope === 'source' && item.kind === 'zyz-import'
    && item.assetId === actualAssetId && item.attemptId === sessionId)
  const inSuite = activeSuiteSessionId.value && detail.attempt.suiteId === activeSuiteSessionId.value
    && suiteSession.value?.sequence?.some(item => item.assetId === actualAssetId && item.attemptId === sessionId)
  const frozen = inSuite && suiteSession.value?.workflow?.passages?.find(item => item.assetId === actualAssetId)
  const fingerprint = detail.submittedAssetFingerprint || frozen?.fingerprint || matchedImport?.anchor?.matchedFingerprint
  if (asset.value?.sourceKind === 'builtin' && !fingerprint) {
    throw new Error(t('reading.unverified-history-version'))
  }
  if (fingerprint && fingerprint !== asset.value?.fingerprint) {
    localRecord.value = detail.attempt
    throw new Error(t('reading.the-library-version-used-for-this'))
  }
  submission.value = loadedSubmission
  // Field contraction: store may omit correctAnswer; fill from asset answerKey for review UI.
  fillCorrectAnswersFromPayload(loadedSubmission)
  const attemptScope = String(loadedSubmission.sessionId || loadedSubmission.attemptId || sessionId || '').trim()
  if (isTauriRuntime() && asset.value?.id && suiteSession.value?.canAnnotate !== false) {
    const persisted = await hydrateHighlightsFromStore(asset.value.id, attemptScope || null, null, RESTORED_ANNOTATION_KINDS)
    if (!isCurrent() || materialMode.value) return
    if (!persisted.length) {
      highlightSnapshot.value = normalizeHighlightSnapshotState(
        loadedSubmission.highlights || loadedSubmission.analysisArtifacts?.highlights || []
      )
    }
  } else {
    highlightSnapshot.value = normalizeHighlightSnapshotState(
      loadedSubmission.highlights || loadedSubmission.analysisArtifacts?.highlights || []
    )
  }
  hydrateReadingCoachFromSubmission(loadedSubmission, {
    open: false,
    pendingIfMissing: true,
    successMessage: 'AI 复盘已载入',
    pendingMessage: 'AI 复盘待补全'
  })
  restoreSubmittedMetadata(loadedSubmission)
  if (loadedSubmission.answers) {
    Object.entries(loadedSubmission.answers).forEach(([questionId, value]) => {
      assignAnswer(questionId, value)
    })
  }
  await nextTick()
  if (!isCurrent() || materialMode.value) return
  syncDomAnswers()
  setReadOnlyDomControls(true)
  restoreHighlightsFromRecords(highlightSnapshot.value)
  if (!props.embeddedSuiteReview) restoreSubmittedViewport(loadedSubmission)
  void loadProviderReview(sessionId, isCurrent)
}

async function loadProviderReview(sessionId, isCurrent) {
  const currentPayload = payload.value
  const currentSubmission = submission.value
  const assetId = asset.value?.id
  const fetch = isJiufenAsset(assetId) ? jiufen.review : isIdictationReading(assetId) ? idictation.readingReview : null
  if (!fetch) return
  const active = () => isCurrent() && payload.value === currentPayload && submission.value === currentSubmission
  reviewLoading.value = true
  reviewLoadError.value = ''
  try {
    const review = await fetch(assetId, sessionId)
    if (!active()) return
    Object.assign(currentPayload, review)
    fillCorrectAnswersFromPayload(currentSubmission)
  } catch (failure) {
    if (active()) reviewLoadError.value = t('reading.official-review-material-is-unavailable-your', { p0: (failure?.message || String(failure)) })
  } finally {
    if (active()) reviewLoading.value = false
  }
}

function retryProviderReview() {
  if (reviewLoading.value || !submission.value) return
  const generation = assetLoadGeneration
  const sessionId = replaySessionId.value || submission.value.attemptId || submission.value.sessionId
  return loadProviderReview(sessionId, () => pageAlive.value && generation === assetLoadGeneration)
}

async function hydrateOpenDraft(assetId, suiteId = null, endlessSessionId = null, isCurrent = () => true, savedDraft = null) {
  try {
    const scope = { suiteId, endlessSessionId }
    const { attempt, timer, timelineState } = savedDraft || await getOpenReadingDraft(
      assetId,
      String(suiteId || '').trim() || null,
      String(endlessSessionId || '').trim() || null
    )
    if (!isCurrent() || materialMode.value) return
    if (!attempt?.id) return
    if (!readingDraftOwnerMatches(attempt, scope)) {
      console.warn('忽略不属于当前阅读范围的草稿', {
        attemptId: attempt.id,
        scope,
        draftOwnerId: attempt.suiteId || attempt.suite_id || null
      })
      return
    }
    tauriAttemptId = String(attempt.id)
    draftQueue.markStored()
    // Every saved answer is restored, typed text included: the next autosave
    // replaces the stored set with whatever the store holds.
    const answers = attempt.answers || []
    hydrateFromDraftAnswers(answers, timelineState)
    for (const entry of answers) {
      const questionId = String(entry.questionId || entry.question_id || '').trim()
      if (questionId && entry.answer != null) assignAnswer(questionId, entry.answer)
    }
    showSnapshotMessage(t('listening.unsubmitted-draft-restored'))
    return timer
  } catch (draftError) {
    console.warn('加载阅读草稿失败:', draftError)
    throw new Error(t('reading.could-not-restore-the-draft-practice'))
  }
}

function fillCorrectAnswersFromPayload(loadedSubmission) {
  const comparison = loadedSubmission?.answerComparison
  const answerKey = payload.value?.answerKey || payload.value?.answers || null
  if (!comparison || typeof comparison !== 'object' || !answerKey || typeof answerKey !== 'object') {
    return
  }
  Object.keys(comparison).forEach((questionId) => {
    const row = comparison[questionId]
    if (!row || row.correctAnswer != null) return
    if (Object.prototype.hasOwnProperty.call(answerKey, questionId)) {
      row.correctAnswer = answerKey[questionId]
    }
  })
}

let submittedViewportFrame = null
function cancelSubmittedViewport() {
  if (submittedViewportFrame === null) return
  window.cancelAnimationFrame(submittedViewportFrame)
  submittedViewportFrame = null
}

function restoreSubmittedViewport(loadedSubmission) {
  cancelSubmittedViewport()
  const scrollY = Number(loadedSubmission?.metadata?.scrollY ?? loadedSubmission?.scrollY)
  if (!Number.isFinite(scrollY) || scrollY <= 0 || typeof window === 'undefined') {
    return
  }
  const generation = assetLoadGeneration
  submittedViewportFrame = window.requestAnimationFrame(() => {
    submittedViewportFrame = null
    if (!pageAlive.value || generation !== assetLoadGeneration) return
    window.scrollTo(0, Math.max(0, Math.round(scrollY)))
  })
}

function resetAttemptMetadata() {
  resetQuestionTimeline()
}

async function loadReadingCoachPreference() {
  readingCoachSettingError.value = ''
  try {
    readingCoachEnabled.value = await readingCoachSettingsApi.getEnabled()
  } catch (error) {
    readingCoachEnabled.value = true
    console.warn('加载阅读 AI 教练设置失败，继续使用默认开启:', error)
  }
  if (!readingCoachEnabled.value) {
    resetReadingCoachState()
  }
}

function syncReadingCoachStateWithSetting(enabled) {
  if (!enabled) {
    resetReadingCoachState()
    return
  }
  if (submission.value) {
    hydrateReadingCoachFromSubmission(submission.value, {
      pendingIfMissing: true,
      successMessage: 'AI 复盘已载入',
      pendingMessage: 'AI 复盘待补全'
    })
  }
}

async function updateReadingCoachEnabled(enabled) {
  const normalized = Boolean(enabled)
  if (readingCoachSettingSaving.value || readingCoachEnabled.value === normalized) {
    return
  }
  const previous = readingCoachEnabled.value
  readingCoachEnabled.value = normalized
  readingCoachSettingError.value = ''
  syncReadingCoachStateWithSetting(normalized)
  readingCoachSettingSaving.value = true
  try {
    await readingCoachSettingsApi.updateEnabled(normalized)
  } catch (error) {
    readingCoachEnabled.value = previous
    syncReadingCoachStateWithSetting(previous)
    readingCoachSettingError.value = 'AI 教练设置保存失败，请稍后重试。'
    console.error('保存阅读 AI 教练设置失败:', error)
  } finally {
    readingCoachSettingSaving.value = false
  }
}

function restoreSubmittedMetadata(loadedSubmission) {
  hydrateFromSubmission(loadedSubmission)
}

function resetAnswers() {
  if (answersLocked.value) {
    return
  }
  initializeReadingAnswers(payload.value, { prefillAnswerKey: isMemorizeMode.value })
  resetAttemptMetadata()
  if (!activeSuiteSessionId.value) {
    resetPracticeTimerClock()
    startPracticeTimer()
  }
  syncDomAnswers()
  if (tauriAttemptId && canWriteDraft()) void draftQueue.save()
  showSnapshotMessage(t('reading.cleared-the-answers-on-this-page'))
}

async function recycleSubmittedAttempt() {
  if (!canRecycleSubmittedAttempt.value || leaving.value) return
  leaving.value = true
  submitError.value = ''
  try {
    const failure = await router.replace({ name: 'PracticeReading', params: { assetId: asset.value.id }, query: practiceLibraryQueueQuery(route.query) })
    if (failure) throw failure
  } catch (failure) {
    console.warn('重新打开阅读练习失败:', failure)
    submitError.value = t('reading.could-not-redo-this-passage-try')
  } finally {
    leaving.value = false
  }
}

async function openNextLibraryReading() {
  let entry = nextLibraryReading.value
  if (!entry || leaving.value) return
  const origin = route.fullPath
  leaving.value = true
  submitError.value = ''
  try {
    if (!await flushReadingEdits() || !pageAlive.value || route.fullPath !== origin) return
    if (!entry.provider) {
      const { items } = await listReadingAssets()
      if (!pageAlive.value || route.fullPath !== origin) return
      const availableIds = new Set(items.filter(hasReadingPracticePayload).map(item => item.id))
      entry = nextPracticeLibraryEntry('reading', route.query, asset.value?.id,
        candidate => candidate.provider || availableIds.has(candidate.assetId))
      if (!entry) {
        submitError.value = t('reading.there-are-no-other-passages-to')
        return
      }
    }
    const target = entry.provider
      ? await (entry.provider === 'idictation-exam' ? openReading : openNativeUnit)(entry)
      : { name: 'PracticeReading', params: { assetId: entry.assetId } }
    if (!pageAlive.value || route.fullPath !== origin) return
    const query = advancePracticeLibraryQueue('reading', route.query, entry, target.params?.assetId)
    const failure = await router.push({ ...target, query })
    if (failure) throw failure
  } catch (failure) {
    if (!pageAlive.value || route.fullPath !== origin) return
    console.warn('打开下一篇阅读失败:', failure)
    submitError.value = t('reading.could-not-open-the-next-passage')
  } finally {
    leaving.value = false
  }
}

// Wrappers: useReadingAnswers needs the sync hook before the controls exist.
function handleQuestionInput(event) { return nativeControls.handleQuestionInput(event) }
function syncDomAnswers() {
  nativeControls.syncDomAnswers()
  // Non-reusable pools grey out cards already placed in a dropzone.
  syncPoolConsumedState()
}
function syncNativeControl(questionId, explicitValue) {
  nativeControls.syncNativeControl(questionId, explicitValue)
  syncPoolConsumedState()
}

function scheduleDraftAutosave() {
  if (canWriteDraft()) draftQueue.schedule()
}

async function flushReadingEdits() {
  if (!await flushReadingNotes()) {
    submitError.value = notesError.value
    return false
  }
  if (!await flushHighlightWrites()) {
    submitError.value = t('reading.highlights-and-selection-notes-haven-t')
    return false
  }
  return true
}

function canWriteDraft() {
  const committed = suiteSession.value?.sequence?.some(entry => entry.assetId === asset.value?.id && entry.status === 'submitted')
  return isTauriRuntime() && examReady.value && Boolean(asset.value?.id) && !readOnlyMode.value && !committed
}

async function writeTauriDraft() {
  if (!canWriteDraft()) return
  flushActiveQuestionVisit()
  const draft = {
    assetId: asset.value.id,
    assetRevision: asset.value.schemaVersion ?? null,
    assetFingerprint: asset.value.fingerprint || null,
    answers: snapshotAnswerMap(),
    markedQuestions: markedQuestions.value.slice(),
    questionTimeline: buildPersistedQuestionTimeline(),
    titleSnapshot: asset.value.title || asset.value.name || null,
    timerSnapshot: getPracticeTimerSnapshot()
  }
  const suiteId = activeSuiteSessionId.value
  const sessionId = isEndlessMode.value && activeEndlessSessionId.value
  if (!suiteId && !sessionId) {
    if (!tauriAttemptId) tauriAttemptId = readingAttempt.newAttemptId()
    await readingAttempt.persistDraft({ ...draft, attemptId: tauriAttemptId })
    return
  }
  const attempt = suiteId
    ? await practiceSuite.save({ ...draft, position: suiteSession.value?.workflow ? suitePosition() : undefined })
    : (await saveEndlessPassageDraft({ ...draft, sessionId })).result?.attempt
  tauriAttemptId = String(attempt?.id || tauriAttemptId || '')
}

function toggleTimer() {
  if (practiceBusy.value || materialMode.value || idictationPending.value || pendingSingleReview.value || pendingCompletedSuiteReview.value || !examReady.value) return
  if (suiteSession.value?.workflow && (timerExpired.value || suiteFrozen.value)) return
  togglePracticeTimer()
  if (canWriteDraft()) void draftQueue.save()
}

async function submitSingleAttempt(input) {
  if (!isIdictationReading(input.assetId)) return readingAttempt.submit(input)
  const generation = assetLoadGeneration
  idictationSending.value = true
  try {
    return await submitReadingPractice(input, idictationState.value, readingAttempt.submit, state => {
      if (!pageAlive.value || generation !== assetLoadGeneration) return
      idictationState.value = state
      if (readingFrozen(state)) draftQueue.reset()
    })
  } finally {
    idictationSending.value = false
  }
}

const suiteSubmitFailed = ref(false)
const suiteEndable = computed(() => Boolean(activeSuiteSessionId.value && !reviewMode.value && !suiteOutdated.value
  && suiteSession.value?.status === 'active' && (suiteSent.value || suiteSubmitFailed.value)))

async function endReadingSuite() {
  if (practiceBusy.value || !suiteEndable.value || suiteSession.value?.canCancel === false) return
  const sessionId = activeSuiteSessionId.value
  endingSuite.value = true
  submitError.value = ''
  try {
    if (!await flushReadingEdits()) return
    if (canWriteDraft() && !await draftQueue.save()) return
    const ended = await practiceSuite.end(message => window.confirm(message))
    if (!ended) return
    stopPracticeTimer()
    suiteSession.value = ended
    await router.replace({ name: 'PracticeReadingSuite', params: { sessionId } })
  } catch (failure) {
    submitError.value = t('reading.could-not-end-the-set', { p0: failure?.message || String(failure) })
  } finally {
    endingSuite.value = false
  }
}

// Blank answers in a whole-set submission. Nothing to ask once the answers are sent or time is up.
function unansweredInSet(whole) {
  const session = suiteSession.value
  const passages = session?.workflow?.passages
  const wholeSet = passages && (session.flowMode === 'simulation' || (whole && session.allowSubmitAll))
  if (!wholeSet || suiteSent.value || timerExpired.value) return 0
  return session.sequence.reduce((count, entry, index) => entry.status === 'submitted' ? count
    : count + Math.max(0, (passages[index]?.questionCount || 0) - (passages[index]?.answeredCount || 0)), 0)
}

const modeFlow = useReadingModeFlow({
  practiceSuite,
  unansweredInSet,
  suiteSubmitFailed,
  restoreSubmittedMetadata,
  loadSourceSubmission: async id => {
    const submitted = mapHistoryDetailToSubmission(await loadLocalCompletedDetail('reading', asset.value.id, id))
    fillCorrectAnswersFromPayload(submitted)
    return submitted
  },
  loadSourceReview: () => retryProviderReview(),
  flushDraft: async () => {
    commitPendingText()
    if (!await flushReadingNotes()) {
      submitError.value = notesError.value
      return false
    }
    if (idictationPending.value) return true
    return activeSuiteSessionId.value ? draftQueue.save() : draftQueue.flush()
  },
  router,
  routeQuerySource: () => route.query,
  reviewRouteQuery: () => practiceLibraryQueueQuery(route.query),
  assetSource: () => asset.value,
  submission,
  suiteSession,
  submitting,
  leaving,
  submitError,
  snapshotMessage,
  endlessCountdown,
  endlessNextAssetId,
  activeMemorizeAttemptId,
  activeSuiteSessionId,
  activeEndlessSessionId,
  isEndlessMode,
  isMemorizeMode,
  reviewMode,
  canSubmit,
  canRecycleSubmittedAttempt,
  returnRoute,
  getAttemptId: () => tauriAttemptId,
  setAttemptId: (id) => { tauriAttemptId = id },
  newAttemptId: () => readingAttempt.newAttemptId(),
  submitSingleAttempt,
  buildRevisions,
  snapshotAnswerMap,
  markedQuestions,
  flushHighlightWrites,
  highlightSnapshot,
  buildPersistedQuestionTimeline,
  getPracticeTimerSnapshot,
  resolvePracticeTiming,
  flushActiveQuestionVisit,
  stopPracticeTimer,
  startPracticeTimer,
  setPracticeTimerElapsedSeconds,
  assignAnswer,
  syncDomAnswers,
  setReadOnlyDomControls,
  restoreHighlightsFromRecords,
  setReadingCoachOpen,
  resetAnswers,
  recycleSubmittedAttempt
})

function submitAnswers(whole = false, auto = false) { return modeFlow.submitAnswers(whole, auto) }
let suiteCheckpointTimer
onMounted(() => { suiteCheckpointTimer = window.setInterval(() => { if (suiteSession.value?.workflow && timerRunning.value && canWriteDraft() && !practiceBusy.value) void draftQueue.save() }, 10000) })
onBeforeUnmount(() => window.clearInterval(suiteCheckpointTimer))
function clearEndlessTimer() { return modeFlow.clearEndlessTimer() }
function navigateSuitePassage(direction) {
  if (!(direction === 'prev' ? canNavigateSuitePassagePrev.value : canNavigateSuitePassageNext.value)) return
  const entry = suiteSequence.value[currentSuitePassageIndex.value + (direction === 'prev' ? -1 : 1)]
  if (entry) return openSuitePart({ assetId: entry.assetId, sessionId: entry.status === 'submitted' ? entry.attemptId : null })
}
function goToNextEndlessAsset() { return modeFlow.goToNextEndlessAsset() }
function stopEndlessMode() { return modeFlow.stopEndlessMode() }
async function handleLeave() {
  if (!suiteOutdated.value && !await flushReadingEdits()) return
  if (idictationPending.value) return router.push(readingBank)
  if (vocabularySourceMode.value) {
    return router.push({ name: 'Vocabulary', query: { readingSources: '1', vocabularyAsset: asset.value?.id || props.assetId } })
  }
  if (returnToHistory(router, route)) return
  if (materialMode.value) return router.push({ name: 'PracticeLibrary', query: { view: 'browse' } })
  return modeFlow.handleLeave()
}
function reconcileEndlessRoute(isCurrent) { return modeFlow.reconcileEndlessRoute(isCurrent) }
function handleResetButton() { if (!idictationPending.value) return modeFlow.handleResetButton() }
function handlePrimaryButton() { return modeFlow.handlePrimaryButton() }
function ensureMemorizeSession(isCurrent) { return modeFlow.ensureMemorizeSession(isCurrent) }
function finishActiveMemorizeSession() { return modeFlow.finishActiveMemorizeSession() }

function canOpenSuiteEntry(entry, index) {
  if (!suiteSession.value || !entry) return false
  if (props.embeddedSuiteReview) return entry.status === 'submitted'
  if (unavailableVersion.value && entry.status !== 'submitted') return false
  return practiceSuite.canOpen(index)
}

async function openSuitePart(link) {
  if (!link?.assetId || practiceBusy.value) return
  const target = suiteSequence.value.findIndex(entry => entry.assetId === link.assetId)
  if (target === currentSuitePassageIndex.value) return
  if (!canOpenSuiteEntry(suiteSequence.value[target], target)) return
  if (props.embeddedSuiteReview && link.sessionId) {
    // The route guard flushes edits on a part change. Send the intent before
    // any asynchronous work so older clicks cannot navigate after newer ones.
    emit('suite-review-part', target, link.questionId)
    return
  }
  const wasRunning = timerRunning.value
  const continuePractice = wasRunning || reviewMode.value
  suiteSwitchAssetId.value = link.assetId
  if (link.sessionId) stopPracticeTimer()
  try {
    commitPendingText()
    if (!await flushReadingEdits()) return
    if (canWriteDraft() && !await draftQueue.save()) return
    const destination = await practiceSuite.switchPart(target, link.questionId, suitePosition(), continuePractice)
    if (destination) await router.replace(destination)
  } catch (failure) {
    submitError.value = failure.message
  } finally {
    if (link.sessionId && wasRunning && !suiteOutdated.value && route.params.assetId === asset.value?.id) startPracticeTimer()
    suiteSwitchAssetId.value = ''
  }
}

const suiteDisplayMap = computed(() => {
  const index = currentSuitePassageIndex.value
  return props.reviewDisplayMaps?.[index < 0 ? Number(route.query.part) || 0 : index]
    || suiteSession.value?.workflow?.passages[index]?.displayMap
})
const suiteModeLabel = computed(() => ({ simulation: t('reading.exam-simulation'), classic: t('reading.classic-practice'), stationary: t('reading.review-after-each-passage') })[suiteSession.value?.flowMode] || t('reading.full-set-practice'))
function suitePosition() { return { passage: document.querySelector('#left')?.scrollTop || 0, questions: document.querySelector('#right')?.scrollTop || 0 } }
function suiteHtml(html, questionBody = false) { return projectSuiteHtml(html, payload.value?.questionDisplayMap, suiteDisplayMap.value, questionBody) }

function openNoteEditor() {
  if (!notesPanelOpen.value) toggleNotesPanel()
}

async function locateNote(note) {
  const part = /^(?:passage|questions)-([1-3])$/.exec(note.scope)?.[1]
  if (idictationExam.value && part && !await openReadingPart(Number(part))) return
  // Persisted notes carry an annotation id; unsynced ones are located by their text.
  let anchor = note.id
    ? document.querySelector(`[data-note-id="${escapeCss(note.id)}"], [data-annotation-id="${escapeCss(note.id)}"]`)
    : null
  if (!anchor) {
    const candidates = document.querySelectorAll('#left .hl[data-hl-type="note"], #left .hl[data-note-id]')
    anchor = Array.from(candidates).find((node) => normalizeComparableText(node.textContent) === note.text) || null
  }
  if (!anchor) return
  anchor.scrollIntoView({ block: 'center', behavior: 'smooth' })
  anchor.classList.add('reading-note-flash')
  setTimeout(() => anchor.classList.remove('reading-note-flash'), 1200)
}

function applyMemorizeStudyLayer() {
  clearMemorizeLocatorHighlights()
  if (!isMemorizeMode.value || !payload.value?.answerKey) {
    return
  }
  Object.entries(payload.value.answerKey).forEach(([questionId, answer]) => {
    const text = formatReviewAnswer(answer)
    if (text) {
      applyMemorizeLocatorHighlights(questionId, text, getTextNodes)
    }
  })
  setReadOnlyDomControls(true)
}

function getReviewEntry(questionId) {
  return reviewSubmission.value?.answerComparison?.[questionId] || null
}

function getReviewClass(questionId) {
  const entry = getReviewEntry(questionId)
  if (!entry) return ''
  if (entry.isCorrect === true) return 'review-correct'
  if (entry.isCorrect === false) return 'review-incorrect'
  return 'review-neutral'
}

function getLegacyResultClass(questionId) {
  const entry = getReviewEntry(questionId)
  if (entry?.isCorrect === true) return 'result-correct'
  if (entry?.isCorrect === false) return 'result-incorrect'
  return ''
}

async function scrollToQuestion(questionId) {
  const normalized = normalizeQuestionId(questionId)
  if (!normalized) return
  if (props.embeddedSuiteReview) {
    emit('suite-review-part', undefined, normalized)
    return
  }
  if (idictationExam.value) {
    const section = idictationSections.value?.find(part => part.questionIds.includes(normalized))
    if (section && section.section !== idictationPart.value && !await openReadingPart(section.section)) return
  }
  // Review navigation changes the visible focus without adding practice telemetry.
  activeQuestionId.value = normalized
  recordQuestionVisit(normalized)
  const aliases = resolveAnswerAliases(normalized).map((entry) => escapeCss(entry))
  const directSelectors = aliases.flatMap((alias) => [
    `#${alias}-anchor`,
    `.question-panel [data-question="${alias}"]`,
    `.question-panel [data-question-id="${alias}"]`,
    `.question-panel [name="${alias}"]`
  ])
  const directTarget = directSelectors
    .map((selector) => document.querySelector(selector))
    .find(Boolean)
  if (directTarget) {
    directTarget.scrollIntoView({ behavior: 'smooth', block: 'center' })
    return
  }
  const groupTarget = Array.from(document.querySelectorAll('.question-panel [data-question-ids]')).find((group) => {
    const ids = String(group.dataset.questionIds || '')
      .split(',')
      .map((entry) => normalizeQuestionId(entry))
      .filter(Boolean)
    return ids.includes(normalized)
  })
  groupTarget?.scrollIntoView?.({ behavior: 'smooth', block: 'start' })
}

function getReviewLabel(questionId) {
  const entry = getReviewEntry(questionId)
  if (!entry) return ''
  if (entry.isCorrect === true) return t('reading.correct')
  if (entry.isCorrect === false) return t('reading.incorrect')
  return t('reading.ungraded')
}

function formatReviewAnswer(value) {
  if (Array.isArray(value)) {
    return value.map((entry) => String(entry || '').trim()).filter(Boolean).join(' / ')
  }
  return String(value == null ? '' : value).trim()
}

function formatDuration(seconds) {
  const totalSeconds = Math.max(0, Number(seconds) || 0)
  const minutes = Math.floor(totalSeconds / 60)
  const rest = totalSeconds % 60
  return minutes > 0 ? t('reading.m-s', { p0: (minutes), p1: (rest) }) : t('reading.s', { p0: (rest) })
}

function formatDensity(value) {
  const numeric = Number(value)
  return Number.isFinite(numeric) ? numeric.toFixed(1) : '0.0'
}

function getSeverityLabel(severity) {
  const labels = {
    high: t('reading.high'),
    medium: t('reading.medium'),
    low: t('reading.low')
  }
  return labels[severity] || t('reading.hint')
}

function normalizeOfficialQuestionExplanationSection(section, index) {
  const rawItems = Array.isArray(section?.items) ? section.items : []
  const items = rawItems
    .map((item) => {
      const questionNumber = Number(item?.questionNumber)
      const text = String(item?.text || '').trim()
      if (!Number.isFinite(questionNumber) || !text) return null
      return {
        questionNumber,
        questionId: normalizeQuestionId(item?.questionId),
        text
      }
    })
    .filter(Boolean)
  const text = String(section?.text || '').trim()
  if (!items.length && !text) return null
  return {
    sectionTitle: String(section?.sectionTitle || t('reading.question-explanation', { p0: (index + 1) })).trim(),
    mode: String(section?.mode || '').trim(),
    questionRange: normalizeOfficialQuestionRange(section?.questionRange),
    text,
    items
  }
}

function normalizeOfficialQuestionRange(range) {
  const start = Number(range?.start)
  const end = Number(range?.end)
  return Number.isFinite(start) && Number.isFinite(end) ? { start, end } : null
}

function getQuestionOfficialNumber(questionId) {
  const normalized = normalizeQuestionId(questionId)
  const displayNumber = Number(String(payload.value?.questionDisplayMap?.[normalized] || '').match(/\d+/)?.[0])
  if (Number.isFinite(displayNumber)) return displayNumber
  const internalNumber = Number(String(normalized || '').replace(/^q/i, ''))
  return Number.isFinite(internalNumber) ? internalNumber : null
}

function getGroupOfficialQuestionNumbers(group) {
  return (Array.isArray(group?.questionIds) ? group.questionIds : [])
    .map((questionId) => getQuestionOfficialNumber(questionId))
    .filter((value) => Number.isFinite(value))
}

function sectionOverlapsOfficialNumbers(section, questionNumbers) {
  if (!questionNumbers.length) return false
  const itemNumbers = new Set((section.items || []).map((item) => Number(item.questionNumber)).filter((value) => Number.isFinite(value)))
  if (questionNumbers.some((value) => itemNumbers.has(value))) return true
  const range = section.questionRange
  if (!range) return false
  return questionNumbers.some((value) => value >= range.start && value <= range.end)
}

function getGroupOfficialExplanations(group) {
  if (!reviewMode.value) return []
  const questionNumbers = getGroupOfficialQuestionNumbers(group)
  if (!questionNumbers.length) return []
  const splitMode = EXPLANATION_SPLIT_KINDS.has(String(group?.kind || ''))
  const questionIds = new Set((group.questionIds || []).map(normalizeQuestionId))
  return officialQuestionExplanationSections.value
    .map((section) => {
      const matchedItems = (section.items || []).filter((item) => item.questionId
        ? questionIds.has(item.questionId) : questionNumbers.includes(Number(item.questionNumber)))
      const belongs = section.items.length ? matchedItems.length > 0 : sectionOverlapsOfficialNumbers(section, questionNumbers)
      if (!belongs) return { ...section, text: '', items: [] }
      const groupMode = (section.mode === 'group' || (!splitMode && section.text))
        && (!section.items.length || matchedItems.length === section.items.length)
      return {
        ...section,
        text: groupMode || (!matchedItems.length && section.text) ? section.text : '',
        items: groupMode ? [] : matchedItems
      }
    })
    .filter((section) => section.text || section.items.length)
}

function resolveAnswerAliases(questionId) {
  return resolveAnswerAliasesFromIds(questionId, payload.value?.questionDisplayMap || null)
}

function getGroupRange(group) {
  const ids = Array.isArray(group.questionIds) ? group.questionIds : []
  if (!ids.length) return t('listening.questions-2')
  const labels = ids.map((questionId) => getDisplayLabel(questionId)).filter(Boolean)
  if (labels.length <= 1) return t('listening.question-2', { p0: (labels[0] || '') })
  return t('reading.questions-2', { p0: (labels[0]), p1: (labels[labels.length - 1]) })
}

function getQuestionKindLabel(kind) {
  const labels = {
    matching: t('reading.matching'),
    table_completion: t('reading.table-completion'),
    summary_completion: t('reading.summary-completion'),
    multi_choice: t('reading.multiple-answers'),
    true_false_not_given: t('reading.true-false-not-given')
  }
  return labels[kind] || kind || t('reading.question-group')
}

</script>

<style src="../modules/reading-unified/styles/unified.css"></style>
<style src="../modules/practice-reading/styles/host-extras.css"></style>
<style>
::highlight(reading-library-match) { background: #ffe08a; color: #3b2605; }
@supports not selector(::highlight(reading-library-match)) {
  [data-reading-library-focus] { outline: 2px solid #d79d26; outline-offset: 3px; }
}
</style>
<style scoped>
/* Fixed full-viewport mount: the exam owns the window, escaping the SPA
   shell padding (the skin itself lays out header/sub-header/shell/nav). */
#runified-root {
  position: fixed;
  inset: 0;
  z-index: 3000;
}
.reading-vocabulary-dialog {
  width: min(46rem, calc(100vw - 2rem));
  min-height: 0;
  max-height: calc(100dvh - 3rem);
  margin: auto;
  padding: 0;
  overflow: auto;
  border: 1px solid var(--anth-border);
  border-radius: var(--anth-radius-card);
  background: var(--anth-surface-raised);
  color: var(--anth-ink);
  box-shadow: var(--anth-shadow-lg);
}
.reading-vocabulary-dialog::backdrop { background: rgba(25, 21, 19, .45); }
.reading-vocabulary-dialog > :deep(.reading-sources) {
  padding: clamp(16px, 3vw, 28px);
  border: 0;
  background: transparent;
  box-shadow: none;
}
.reading-vocabulary-dialog :deep(.reading-sources__head > div > h3) {
  font-size: var(--anth-text-h2-size);
  line-height: var(--anth-text-h2-line);
}
.reading-vocabulary-dialog :deep(.reading-sources__actions .input) { padding-inline: 0.75rem; }
.reading-vocabulary-dialog :deep(.reading-sources__actions select) {
  min-inline-size: 8rem;
  appearance: auto;
  background-image: none;
}
#runified-root :deep(:is([data-group-kind="true_false_not_given"], [data-group-kind="yes_no_not_given"]) .radio-group) {
  margin-block-start: 0.5rem;
}
#runified-root :deep(:is([data-group-kind="true_false_not_given"], [data-group-kind="yes_no_not_given"]) .radio-group label) {
  align-items: center;
  column-gap: 0.5rem;
}
</style>

<style scoped>
.suite-pause-cover { position: fixed; inset: 135px 0 78px; z-index: 70; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 16px; background: var(--bg, #f5f3ed); }
</style>
