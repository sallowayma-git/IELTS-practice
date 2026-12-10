<template>
  <!-- v-if, not [hidden]: the unified skin sets #results { display: block }. -->
  <section
    v-if="submission"
    id="results"
    class="review-panel"
    data-reading-review-panel
  >
    <!-- Results block mirrors the unified page's #results: header bar,
         per-question table, then host-only analysis sections. -->
    <div class="results-header-bar">
      <div class="results-header-summary">
        <h4>{{ t('reading.results') }}</h4>
        <p class="results-score-text">{{ t('reading.score') }} {{ submission.scoreInfo.correct }} / {{ submission.scoreInfo.totalQuestions }} · {{ submission.scoreInfo.percentage }}{{ t('reading.time-spent') }} {{ formatDuration(submission.duration) }}</p>
      </div>
    </div>
    <table class="review-table results-table">
      <thead>
        <tr>
          <th>{{ t('reading.question-number') }}</th>
          <th>{{ t('reading.your-answer') }}</th>
          <th>{{ t('reading.correct-answer') }}</th>
          <th>{{ t('reading.result') }}</th>
        </tr>
      </thead>
      <tbody>
        <tr
          v-for="questionId in payload.questionOrder"
          :key="questionId"
          :class="getReviewClass(questionId)"
          :data-review-question-id="questionId"
        >
          <td><button type="button" class="question-jump-btn" @click="$emit('jump', questionId)">{{ getDisplayLabel(questionId) }}</button></td>
          <td>{{ formatReviewAnswer(submission.answerComparison[questionId]?.userAnswer) || t('reading.unanswered') }}</td>
          <td>{{ formatReviewAnswer(submission.answerComparison[questionId]?.correctAnswer) }}</td>
          <td :class="getLegacyResultClass(questionId)">{{ getReviewLabel(questionId) }}</td>
        </tr>
      </tbody>
    </table>
    <section
      v-if="attemptReviewEnabled"
      class="attempt-review-evidence"
      data-reading-attempt-review
    >
      <div class="attempt-review-heading">
        <div>
          <span class="panel-kicker">Learning evidence</span>
          <h3>{{ t('reading.previous-attempts') }}</h3>
        </div>
        <button
          class="btn-text"
          type="button"
          :disabled="attemptReviewStatus === 'loading' || !attemptReviewAvailable"
          data-reading-attempt-review-run
          @click="$emit('run-attempt-review')"
        >
          {{ attemptReviewStatus === 'loading' ? t('reading.analysing') : t('reading.ai-comparison') }}
        </button>
      </div>
      <p v-if="attemptReviewStatus === 'error'" class="settings-help settings-help-error" role="alert">
        {{ attemptReviewError || t('reading.previous-practice-data-is-temporarily-unavailable') }}
      </p>
      <p v-else-if="attemptReviewLoading" class="settings-help" role="status">{{ t('reading.loading-previous-attempts') }}</p>
      <p v-else-if="!attemptReviewAvailable" class="settings-help">{{ t('reading.submit-at-least-one-reading-attempt') }}</p>
      <template v-else>
        <p v-if="attemptReviewComparison?.repeatFamiliarityWarning" class="settings-help">
          {{ t('reading.repetition-over-a-short-period-can') }}
        </p>
        <table v-if="attemptReviewComparison.attempts?.length" class="review-table attempt-review-table">
          <thead>
            <tr><th>{{ t('reading.attempt') }}</th><th>{{ t('reading.completed-at') }}</th><th>{{ t('reading.correct-answers') }}</th><th>{{ t('listening.time-spent') }}</th><th>{{ t('reading.answers-changed') }}</th></tr>
          </thead>
          <tbody>
            <tr v-for="attempt in attemptReviewComparison.attempts" :key="attempt.attemptId">
              <td>{{ attempt.ordinal }}</td>
              <td>{{ attempt.completedAt }}</td>
              <td>{{ attempt.correctCount ?? '-' }}/{{ attempt.questionCount ?? '-' }}</td>
              <td>{{ formatDuration(Math.round(Number(attempt.durationMs || 0) / 1000)) }}</td>
              <td>{{ attempt.changeCount ?? 0 }}</td>
            </tr>
          </tbody>
        </table>
        <p v-else class="settings-help">{{ t('reading.no-other-completed-attempts-on-this') }}</p>
        <div v-if="attemptReviewContent" class="attempt-review-explanation" data-reading-attempt-review-explanation>
          <h4>{{ t('reading.ai-comparison') }}</h4>
          <p>{{ attemptReviewContent }}</p>
        </div>
        <details v-if="attemptReviewToolCalls?.length" class="attempt-review-trace" data-reading-attempt-review-trace>
          <summary>{{ t('reading.view-tool-activity') }}{{ attemptReviewToolCalls.length }}）</summary>
          <ul>
            <li v-for="call in attemptReviewToolCalls" :key="call.callId || call.sequence">
              <strong>{{ call.toolName }}</strong><span>{{ call.status }}</span>
            </li>
          </ul>
        </details>
      </template>
    </section>
    <section
      v-if="analysisSignals || singleAttemptAnalysis || singleAttemptAnalysisLlm || llmReviewStatus !== 'idle'"
      class="review-analysis"
      data-reading-analysis-panel
    >
      <div
        v-if="llmReviewStatus !== 'idle'"
        class="llm-review-status"
        :data-reading-llm-review-status="llmReviewStatus"
      >
        <span>AI 复盘</span>
        <strong>{{ llmReviewMessage }}</strong>
        <button
          v-if="llmReviewStatus === 'failed'"
          class="btn-text llm-review-retry"
          type="button"
          data-reading-llm-review-retry
          @click="$emit('retry-review')"
        >
          重新复盘
        </button>
      </div>
      <div v-if="analysisSignals" class="analysis-strip" data-reading-analysis-signals>
        <div v-if="analysisSignals.unansweredCount != null">
          <span>{{ t('reading.unanswered') }}</span>
          <strong>{{ analysisSignals.unansweredCount }}</strong>
        </div>
        <div v-if="analysisSignals.changedAnswerCount != null">
          <span>{{ t('reading.answers-changed') }}</span>
          <strong>{{ analysisSignals.changedAnswerCount }}</strong>
        </div>
        <div v-if="analysisSignals.markedQuestionCount != null">
          <span>{{ t('reading.flagged') }}</span>
          <strong>{{ analysisSignals.markedQuestionCount }}</strong>
        </div>
        <div v-if="analysisSignals.interactionDensity != null">
          <span>{{ t('reading.interaction-rate') }}</span>
          <strong>{{ formatDensity(analysisSignals.interactionDensity) }}</strong>
        </div>
      </div>
      <div v-if="singleAttemptAnalysis" class="analysis-body">
        <div>
          <h3>{{ t('reading.review-decision') }}</h3>
          <ul class="analysis-list">
            <li
              v-for="item in (singleAttemptAnalysis.diagnosis || [])"
              :key="item.type + item.message"
              :data-analysis-diagnosis-type="item.type"
            >
              <strong>{{ getSeverityLabel(item.severity) }}</strong>
              <span>{{ item.message }}</span>
            </li>
          </ul>
        </div>
        <div>
          <h3>{{ t('reading.next-steps') }}</h3>
          <ul class="analysis-list">
            <li
              v-for="item in (singleAttemptAnalysis.nextActions || [])"
              :key="item.type + item.target"
              :data-analysis-action-type="item.type"
            >
              <strong>{{ item.target }}</strong>
              <span>{{ item.instruction }}</span>
            </li>
          </ul>
        </div>
      </div>
      <div v-if="singleAttemptAnalysisLlm" class="analysis-body llm-analysis-body" data-reading-llm-review-panel>
        <div>
          <h3>AI 错因复盘</h3>
          <ul class="analysis-list">
            <li
              v-for="item in singleAttemptLlmDiagnosis"
              :key="item.code + item.reason"
              :data-reading-llm-diagnosis="item.code"
            >
              <strong>AI</strong>
              <span>{{ item.reason }}</span>
            </li>
          </ul>
        </div>
        <div>
          <h3>AI 下一步训练</h3>
          <ul class="analysis-list">
            <li
              v-for="item in singleAttemptLlmActions"
              :key="item.type + item.target + item.instruction"
              :data-reading-llm-action="item.type"
            >
              <strong>{{ item.target }}</strong>
              <span>{{ item.instruction }}</span>
            </li>
          </ul>
        </div>
        <section
          v-if="singleAttemptLlmQuestionAnalyses.length"
          class="llm-question-analysis-list"
          data-reading-llm-question-analyses
        >
          <h3>{{ t('reading.review-by-question') }}</h3>
          <article
            v-for="item in singleAttemptLlmQuestionAnalyses"
            :key="item.questionLabel + item.likelyMistake + item.nextRule"
            class="llm-question-analysis"
            :data-reading-llm-question-analysis="item.questionLabel"
          >
            <strong>{{ item.questionLabel }}</strong>
            <dl>
              <template v-if="item.likelyMistake">
                <dt>{{ t('reading.reason') }}</dt>
                <dd>{{ item.likelyMistake }}</dd>
              </template>
              <template v-if="item.whyUserChoseWrong">
                <dt>{{ t('reading.why-this-answer-was-incorrect') }}</dt>
                <dd>{{ item.whyUserChoseWrong }}</dd>
              </template>
              <template v-if="item.whyCorrectAnswerWorks">
                <dt>{{ t('reading.evidence-for-the-correct-answer') }}</dt>
                <dd>{{ item.whyCorrectAnswerWorks }}</dd>
              </template>
              <template v-if="item.whyWrongAnswerFails">
                <dt>{{ t('reading.why-the-alternative-is-incorrect') }}</dt>
                <dd>{{ item.whyWrongAnswerFails }}</dd>
              </template>
              <template v-if="item.nextRule">
                <dt>{{ t('reading.rule-to-use-next-time') }}</dt>
                <dd>{{ item.nextRule }}</dd>
              </template>
            </dl>
          </article>
        </section>
      </div>
      <div v-if="analysisKindRows.length" class="analysis-kind-bars" data-reading-kind-performance>
        <div
          v-for="kind in analysisKindRows"
          :key="kind.kind"
          class="kind-bar-row"
          :data-analysis-kind="kind.kind"
        >
          <span>{{ kind.label || getQuestionKindLabel(kind.kind) }}</span>
          <div class="kind-bar-track">
            <i :style="{ width: `${Math.round((Number(kind.accuracy) || 0) * 100)}%` }" />
          </div>
          <strong>{{ kind.correct }}/{{ kind.total }}</strong>
        </div>
      </div>
    </section>
  </section>
</template>

<script setup>
import { t } from '../../../i18n/index.js'
defineProps({
  submission: { type: Object, default: null },
  payload: { type: Object, required: true },
  analysisSignals: { type: Object, default: null },
  singleAttemptAnalysis: { type: Object, default: null },
  singleAttemptAnalysisLlm: { type: Object, default: null },
  llmReviewStatus: { type: String, default: 'idle' },
  llmReviewMessage: { type: String, default: '' },
  attemptReviewEnabled: { type: Boolean, default: false },
  attemptReviewLoading: { type: Boolean, default: false },
  attemptReviewAvailable: { type: Boolean, default: false },
  attemptReviewComparison: { type: Object, default: null },
  attemptReviewStatus: { type: String, default: 'idle' },
  attemptReviewError: { type: String, default: '' },
  attemptReviewContent: { type: String, default: '' },
  attemptReviewToolCalls: { type: Array, default: () => [] },
  singleAttemptLlmDiagnosis: { type: Array, default: () => [] },
  singleAttemptLlmActions: { type: Array, default: () => [] },
  singleAttemptLlmQuestionAnalyses: { type: Array, default: () => [] },
  analysisKindRows: { type: Array, default: () => [] },
  formatDuration: { type: Function, required: true },
  formatDensity: { type: Function, required: true },
  getSeverityLabel: { type: Function, required: true },
  getQuestionKindLabel: { type: Function, required: true },
  getReviewClass: { type: Function, required: true },
  getDisplayLabel: { type: Function, required: true },
  formatReviewAnswer: { type: Function, required: true },
  getLegacyResultClass: { type: Function, required: true },
  getReviewLabel: { type: Function, required: true }
})

defineEmits(['retry-review', 'run-attempt-review', 'jump'])
</script>
