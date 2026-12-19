<template>
  <section id="right" class="pane reading-pane question-panel"
    @input="$emit('question-input', $event)" @change="$emit('question-input', $event)"
    @focusout="$emit('question-input', $event)" @keydown.enter="$emit('question-input', $event)"
    @compositionstart="$emit('question-input', $event)" @compositionend="$emit('question-input', $event)">
    <slot name="review-tools" />
    <div id="question-groups">
      <article
        v-for="(group, index) in payload.questionGroups"
        :key="group.groupId"
        class="unified-group question-group"
        :data-group-id="group.groupId"
        :data-question-group-id="readingSearchId(group.groupId, index)"
        :data-question-ids="(group.questionIds || []).join(',')"
        :data-group-kind="group.kind"
        :data-allow-option-reuse="group.allowOptionReuse === true ? 'true' : null"
      >
        <div v-if="group.leadHtml" class="reading-html unified-group__lead group-lead" v-html="group.leadHtml" />
        <div class="reading-html group-body" v-html="group.bodyHtml" />
        <section
          v-if="getGroupOfficialExplanations(group).length"
          class="reading-question-explanation-list"
          data-reading-official-explanations
        >
          <h5>{{ getGroupRange(group) }} {{ t('reading.official-explanation') }}</h5>
          <article
            v-for="section in getGroupOfficialExplanations(group)"
            :key="group.groupId + ':' + section.sectionTitle"
            class="reading-explanation-section"
          >
            <div
              v-if="section.text && !section.items.length"
              class="reading-explanation-card reading-group-explanation"
            >
              <div class="reading-explanation-card__label">{{ section.sectionTitle === '官方解析' ? t('reading.official-explanation') : section.sectionTitle }}</div>
              <div class="reading-explanation-card__text">{{ section.text }}</div>
            </div>
            <template v-else>
              <div
                v-for="item in section.items"
                :key="section.sectionTitle + ':' + item.questionNumber"
                class="reading-explanation-card reading-question-explanation-item"
                :data-reading-official-question-explanation="normalizeQuestionId(item.questionId || item.questionNumber)"
              >
                <div class="reading-explanation-card__label">Q{{ getDisplayLabel(item.questionId || normalizeQuestionId(item.questionNumber)) }} {{ t('reading.explanation-2') }}</div>
                <template v-if="payload.studyMaterial?.questions?.[item.questionId]?.analyses?.length">
                  <div v-for="(analysis, index) in payload.studyMaterial.questions[item.questionId].analyses" :key="index" class="reading-explanation-card__text">
                    <strong v-if="analysis.label">{{ analysis.label }}</strong>
                    <p>{{ analysis.text }}</p>
                  </div>
                </template>
                <div v-else class="reading-explanation-card__text">{{ item.text }}</div>
                <button v-if="payload.studyMaterial?.questions?.[item.questionId]?.sentenceIds?.length" type="button" class="btn-text"
                  :data-locate-answer="item.questionId" @click="$emit('locate-answer', item.questionId)">{{ t('reading.locate-evidence-in-the-passage') }}</button>
              </div>
            </template>
          </article>
        </section>
      </article>
    </div>

    <section v-if="isMemorizeMode" class="reading-panel memorize-panel" data-reading-memorize-panel>
      <div class="panel-heading">
        <span class="panel-kicker">Memorize</span>
        <strong>{{ t('reading.memorisation-2') }} {{ payload.questionCount }} {{ t('listening.questions') }}</strong>
      </div>
      <div class="memorize-answer-grid">
        <div
          v-for="questionId in payload.questionOrder"
          :key="questionId"
          class="memorize-answer-card"
          :data-memorize-answer-question-id="questionId"
        >
          <span>{{ getDisplayLabel(questionId) }}</span>
          <strong>{{ formatReviewAnswer(payload.answerKey?.[questionId]) || t('reading.unavailable') }}</strong>
        </div>
      </div>
    </section>

    <slot />
  </section>
</template>

<script setup>
import { t } from '../../../i18n/index.js'
import { readingSearchId } from '../readingSearchFocus.js'

defineProps({
  payload: { type: Object, required: true },
  isMemorizeMode: { type: Boolean, default: false },
  getGroupOfficialExplanations: { type: Function, required: true },
  getGroupRange: { type: Function, required: true },
  normalizeQuestionId: { type: Function, required: true },
  getDisplayLabel: { type: Function, required: true },
  formatReviewAnswer: { type: Function, required: true }
})

defineEmits(['question-input', 'locate-answer'])
</script>
