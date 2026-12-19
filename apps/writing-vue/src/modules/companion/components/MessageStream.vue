<template>
  <div class="co-stream-wrap">
    <div ref="scroller" class="co-stream" role="log" :aria-label="t('companion.conversation')" @scroll.passive="onScroll">
      <div class="co-stream__inner">
        <button v-if="conversation.hasMore.value" class="btn btn-ghost btn-sm co-stream__older" type="button" :disabled="conversation.loading.value" @click="loadOlder">
          {{ t('companion.load-older') }}
        </button>
        <p v-if="conversation.loadError.value" class="co-error" role="alert">{{ conversation.loadError.value }}</p>

        <slot name="empty" />

        <template v-for="message in conversation.messages.value" :key="message.id">
          <UserNote v-if="message.role === 'user'" :message="message" />
          <AssistantMessage
            v-else
            :message="message"
            :name="name"
            :can-retry="canRetry && message.id === lastAssistantId && message.error?.retryable !== false && !conversation.readOnly.value"
            @retry="$emit('retry', message)"
            @open-ref="$emit('open-ref', $event)"
            @update="conversation.patchMessage(message.id, $event)"
          />
        </template>

        <template v-if="conversation.orphan.value">
          <UserNote v-if="!conversation.orphan.value.request.retryUserMessageId" :message="conversation.orphan.value.request" />
          <div class="co-answer__fail co-answer__fail--orphan" role="alert">
            <p>{{ conversation.orphan.value.unconfirmed ? t('companion.reply-unconfirmed') : conversation.orphan.value.error.message }}</p>
            <button v-if="conversation.orphan.value.unconfirmed || conversation.orphan.value.error.retryable"
              class="btn btn-secondary btn-sm" type="button" @click="conversation.retryOrphan()">
              {{ conversation.orphan.value.unconfirmed ? t('companion.check-reply') : t('companion.retry') }}
            </button>
          </div>
        </template>

        <DraftAnswer v-if="conversation.draft.value" :draft="conversation.draft.value" :name="name" />
      </div>
    </div>
    <button v-if="!stuck" class="btn btn-secondary btn-sm co-stream__latest" type="button" @click="scrollToBottom({ smooth: true, force: true })">
      ↓ {{ t('companion.back-to-latest') }}
    </button>
  </div>
</template>

<script setup>
import { computed, ref, watch } from 'vue'
import { t } from '@/i18n/index.js'
import { useStickToBottom } from '../composables/useStickToBottom.js'
import AssistantMessage from './AssistantMessage.vue'
import DraftAnswer from './DraftAnswer.vue'
import UserNote from './UserNote.vue'

const props = defineProps({
  conversation: { type: Object, required: true },
  name: { type: String, default: '' },
  canRetry: { type: Boolean, default: true }
})
defineEmits(['retry', 'open-ref'])

const scroller = ref(null)
const { stuck, onScroll, scrollToBottom, keepPositionAround } = useStickToBottom(scroller)

const lastAssistantId = computed(() => !props.conversation.orphan.value && props.conversation.messages.value.at(-1)?.id)
const loadOlder = () => keepPositionAround(() => props.conversation.loadOlder())

// A newly sent or opened conversation always lands at the bottom; streaming follows only while stuck.
watch(() => props.conversation.thread.value?.id, () => scrollToBottom({ force: true }), { flush: 'post' })
watch(() => props.conversation.sending.value, (sending) => { if (sending) scrollToBottom({ force: true }) })
watch(() => props.conversation.messages.value.length, () => scrollToBottom(), { flush: 'post' })
watch(() => props.conversation.draft.value, () => scrollToBottom(), { deep: true, flush: 'post' })

defineExpose({ scrollToBottom })
</script>
