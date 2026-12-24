<template>
  <div class="workspace co-page has-rail" :class="{ 'is-drawer': drawer }" data-companion-page @keydown.esc="closeRail">
    <button v-if="drawer && railOpen" class="co-scrim" type="button" tabindex="-1" :aria-label="t('companion.close-history')" @click="closeRail"></button>
    <CompanionSidebar
      v-show="!drawer || railOpen"
      id="co-history"
      ref="sidebar"
      :list="list"
      :active-id="activeId"
      :name="coachName"
      @new="openThread(null)"
      @open="openThread"
      @rename="renameThread"
      @pin="pinThread"
      @remove="removeThread"
    />

    <section class="co-main" :inert="drawer && railOpen">
      <CompanionHeader :thread="conversation.thread.value" :name="coachName" :read-only="conversation.readOnly.value" @rename="renameThread">
        <button v-if="drawer" ref="railToggle" class="btn btn-secondary btn-sm" type="button" data-companion-history aria-controls="co-history"
          :aria-expanded="railOpen ? 'true' : 'false'" @click="openRail">{{ t('companion.history') }}</button>
      </CompanionHeader>

      <p v-if="practiceThread" class="co-banner">
        <span>{{ t('companion.practice-banner') }}</span>
        <button v-if="practiceThread.source?.ref" class="btn btn-secondary btn-sm" type="button" @click="openRef(practiceThread.source.ref)">{{ t('companion.back-to-practice') }}</button>
      </p>

      <MessageStream :conversation="conversation" :name="coachName" @retry="retry" @open-ref="openRef">
        <template #empty>
          <WelcomePanel
            v-if="showWelcome"
            :profile="profile"
            :name="coachName"
            :load-error="profileError"
            :disabled="conversation.sending.value || conversation.sendBlocked.value"
            @pick="conversation.send($event)"
            @reload="reloadProfile"
          />
        </template>
      </MessageStream>

      <div v-if="!conversation.readOnly.value" class="co-dock">
        <p v-if="notice" class="co-error" role="alert">{{ notice }}</p>
        <p v-if="needsAi" class="co-aibar" role="status">
          <span>{{ t('companion.ai-missing') }}</span>
          <SettingsLink class="btn btn-secondary btn-sm" :to="{ name: 'Settings', hash: '#settings-ai' }">{{ t('companion.ai-settings') }}</SettingsLink>
        </p>
        <Composer :key="activeId" :sending="conversation.sending.value" :disabled="conversation.sendBlocked.value" :name="coachName" @send="conversation.send" @stop="conversation.stop()" />
      </div>
    </section>
  </div>
</template>

<script setup>
import SettingsLink from '@/components/SettingsLink.vue'
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { t, formatUiError } from '@/i18n/index.js'
import CompanionHeader from './components/CompanionHeader.vue'
import CompanionSidebar from './components/CompanionSidebar.vue'
import Composer from './components/Composer.vue'
import MessageStream from './components/MessageStream.vue'
import WelcomePanel from './components/WelcomePanel.vue'
import { useCompanionConversation } from './composables/useCompanionConversation.js'
import { loadCompanionProfile, useCompanionProfile } from './composables/useCompanionProfile.js'
import { useCompanionThreads } from './composables/useCompanionThreads.js'
import { resolveRefRoute } from './refs.js'
import './companion.css'

const route = useRoute()
const router = useRouter()
const { profile, loadError: profileError, coachName, reload: reloadProfile } = useCompanionProfile()
const list = useCompanionThreads()
const sidebar = ref(null)
const notice = ref('')
let disposed = false

// Every thread summary the backend pushes keeps the sidebar and the URL in step.
const conversation = useCompanionConversation({
  onThread(thread) {
    if (disposed || route.name !== 'Coach') return
    list.upsert(thread)
    if (route.query.thread !== thread.id) router.replace({ name: 'Coach', query: { thread: thread.id } })
  }
})

const activeId = computed(() => conversation.thread.value?.id ?? '')
const practiceThread = computed(() => (conversation.readOnly.value ? conversation.thread.value : null))
const needsAi = computed(() => profile.value?.aiConfigured === false || conversation.notConfigured.value)
const showWelcome = computed(() => !conversation.thread.value && !conversation.messages.value.length
  && !conversation.loading.value && !conversation.loadError.value && !conversation.sending.value && !conversation.orphan.value)

let noticeTimer = 0
function report(error, fallback = 'companion.action-failed') {
  notice.value = formatUiError(error, fallback)
  clearTimeout(noticeTimer)
  noticeTimer = setTimeout(() => { notice.value = '' }, 5000)
}

// Narrower than this the rail leaves the conversation under 480px, so it becomes a drawer.
const drawerQuery = window.matchMedia('(max-width: 820px)')
const drawer = ref(drawerQuery.matches)
const railOpen = ref(false)
const railToggle = ref(null)
const onDrawerChange = (event) => { drawer.value = event.matches; railOpen.value = false }

async function openRail() {
  railOpen.value = true
  await nextTick()
  sidebar.value?.focusSearch()
}

async function closeRail() {
  if (!drawer.value || !railOpen.value) return
  railOpen.value = false
  await nextTick()
  railToggle.value?.focus()
}

function openThread(id) {
  void closeRail()
  return router.push(id ? { name: 'Coach', query: { thread: id } } : { name: 'Coach' })
}

function syncFromRoute(id) {
  if (!id) conversation.startNew()
  else if (id !== activeId.value) conversation.open(id)
}
watch(() => route.query.thread, (id) => {
  syncFromRoute(id ? String(id) : '')
  // A goal may have been set or undone without remounting the page.
  if (!id) reloadProfile()
})

async function openRef(ref) {
  if (ref.kind === 'thread') return openThread(ref.id)
  try {
    const location = await resolveRefRoute(ref)
    if (location) router.push(location)
  } catch (error) {
    report(error, 'companion.open-failed')
  }
}

async function renameThread(id, title) {
  try {
    await list.rename(id, title)
    const current = conversation.thread.value
    if (current?.id === id) conversation.thread.value = { ...current, title }
  } catch (error) {
    report(error)
  }
}

async function pinThread(id, pinned) {
  try {
    await list.pin(id, pinned)
  } catch (error) {
    report(error)
  }
}

async function removeThread(id) {
  try {
    await list.remove(id)
    if (id === activeId.value) openThread(null)
  } catch (error) {
    report(error)
  }
}

function retry(message) {
  const messages = conversation.messages.value
  const userMessage = messages[messages.findIndex((m) => m.id === message.id) - 1]
  if (userMessage?.role === 'user') conversation.retry(userMessage)
}

function onKeydown(event) {
  if (!(event.ctrlKey || event.metaKey) || event.key.toLowerCase() !== 'k') return
  event.preventDefault()
  if (drawer.value) void openRail()
  else sidebar.value?.focusSearch()
}

onMounted(() => {
  window.addEventListener('keydown', onKeydown)
  drawerQuery.addEventListener('change', onDrawerChange)
  loadCompanionProfile()
  list.refresh()
  syncFromRoute(route.query.thread ? String(route.query.thread) : '')
})
onBeforeUnmount(() => {
  disposed = true
  window.removeEventListener('keydown', onKeydown)
  drawerQuery.removeEventListener('change', onDrawerChange)
  clearTimeout(noticeTimer)
})
</script>
