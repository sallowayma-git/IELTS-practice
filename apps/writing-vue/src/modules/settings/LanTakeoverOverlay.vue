<template>
  <Teleport to="body">
    <div v-if="shown" ref="root" class="lan-takeover atlas-paper" role="alertdialog" aria-modal="true"
      aria-labelledby="lan-takeover-title" aria-describedby="lan-takeover-body">
      <div class="lan-takeover__card">
        <h2 id="lan-takeover-title">{{ t('lan.overlay-title') }}</h2>
        <p id="lan-takeover-body">{{ device ? t('lan.overlay-body', { device: deviceName }) : t('lan.waiting') }}</p>
        <p v-if="failure" class="inline-message inline-message-error" role="alert">{{ t('lan.take-back-failed', { message: failure }) }}</p>
        <button ref="button" class="btn btn-primary" type="button" :disabled="taking" @click="takeBack">
          {{ taking ? t('lan.taking-back') : t('lan.take-back') }}
        </button>
      </div>
    </div>
  </Teleport>
</template>

<script setup>
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { t } from '@/i18n/index.js'
import { useLanState } from '@/composables/useLanState.js'
import { isLanMode } from '@/utils/lan-mode.js'
import { leaveForLan } from './lanTakeover.js'

const router = useRouter()
const lan = useLanState()
const approving = ref(null)
const taking = ref(false)
const failure = ref('')
const root = ref(null)
const button = ref(null)
const pending = computed(() => lan.status.value?.pendingPairId || null)
const device = computed(() => lan.status.value?.device || null)
const deviceName = computed(() => device.value?.name || t('lan.device-unknown'))
const shown = computed(() => Boolean(device.value || (pending.value && pending.value === approving.value)))

// Inert controls do not stop history navigation or global shortcuts.
const removeGuard = router.beforeResolve(() => !shown.value)

watch(pending, async (id, _, onCleanup) => {
  if (!id || isLanMode()) return
  let live = true
  onCleanup(() => { live = false })
  const isCurrent = () => live && pending.value === id
  const approved = await leaveForLan(router, isCurrent)
  if (approved) {
    // Lock only after a successful departure, before the host can issue a cookie.
    approving.value = id
    await nextTick()
  }
  if (!isCurrent()) return
  try {
    await lan.resolvePair(id, approved)
  } catch {
    // A lost IPC response may still have reached the host.
    await lan.refresh()
  }
}, { immediate: true })

// Only a previously issued session can have changed data on the tablet.
// Both the command response and the state event report the same transition.
watch(() => Boolean(device.value), (connected) => {
  if (!connected) window.location.reload()
})

async function takeBack() {
  if (taking.value) return
  taking.value = true
  failure.value = ''
  try {
    await lan.disconnect()
  } catch (cause) {
    failure.value = cause?.message || String(cause)
  } finally {
    taking.value = false
  }
}

// Everything under #app is inert; the keyboard may only reach the button.
function lock(on) {
  const app = document.getElementById('app')
  if (app) app.inert = on
}

function swallowKeys(event) {
  if (root.value?.contains(event.target)) return
  event.stopPropagation()
  if (event.key === 'Tab') {
    event.preventDefault()
    button.value?.focus()
  } else {
    event.preventDefault()
  }
}

watch(shown, (on) => {
  lock(on)
  if (on) {
    failure.value = ''
    void nextTick(() => button.value?.focus())
  }
  const action = on ? 'addEventListener' : 'removeEventListener'
  window[action]('keydown', swallowKeys, true)
}, { immediate: true })

onMounted(() => {
  if (isLanMode()) return
  lan.retain()
})
onBeforeUnmount(() => {
  removeGuard()
  if (!isLanMode()) lan.release()
  lock(false)
  window.removeEventListener('keydown', swallowKeys, true)
})
</script>

<style scoped>
.lan-takeover {
  position: fixed;
  inset: 0;
  z-index: calc(var(--anth-z-skip-link) + 1);
  display: flex;
  align-items: center;
  justify-content: center;
  padding: var(--anth-space-5);
  background: var(--anth-canvas);
  color: var(--anth-ink);
}

.lan-takeover__card {
  display: grid;
  gap: var(--anth-space-3);
  justify-items: start;
  max-width: 28rem;
  padding: var(--anth-space-6);
  border: 1px solid var(--anth-card-border);
  border-radius: var(--anth-radius-card);
  background: var(--anth-surface-raised);
  box-shadow: var(--anth-shadow-2);
}

.lan-takeover__card h2 { margin: 0; font-family: var(--anth-font-serif); }
.lan-takeover__card p { margin: 0; color: var(--anth-ink-soft); }
</style>
