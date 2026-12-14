<template>
  <Teleport to="body">
    <div v-if="shown" ref="root" class="lan-takeover atlas-paper" role="alertdialog" aria-modal="true"
      aria-labelledby="lan-takeover-title" aria-describedby="lan-takeover-body">
      <div class="lan-takeover__card">
        <h2 id="lan-takeover-title">{{ t('lan.overlay-title') }}</h2>
        <p id="lan-takeover-body">{{ t('lan.overlay-body', { device: deviceName }) }}</p>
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

// While a tablet holds the session the desktop must not write: leave the
// current page first (route guards flush drafts), lock everything beneath, and
// reload once control is back so no stale page can overwrite the tablet's saves.
const SETTINGS_ROUTE = { path: '/settings', hash: '#settings-lan' }

const router = useRouter()
const lan = useLanState()
const shown = ref(false)
const taking = ref(false)
const failure = ref('')
const root = ref(null)
const button = ref(null)
let entering = false

const device = computed(() => lan.status.value?.device || null)
const deviceName = computed(() => device.value?.name || t('lan.device-unknown'))

function reload() {
  window.location.reload()
}

async function enter() {
  entering = true
  // A guard may veto the navigation; the tablet is connected either way.
  if (router.currentRoute.value.name !== 'Settings') await router.push(SETTINGS_ROUTE).catch(() => {})
  entering = false
  if (!device.value) return
  shown.value = true
  await nextTick()
  button.value?.focus()
}

watch(device, (now) => {
  if (now && !shown.value && !entering) void enter()
  else if (!now && shown.value) reload()
})

async function takeBack() {
  taking.value = true
  failure.value = ''
  try {
    await lan.disconnect()
    reload()
  } catch (cause) {
    taking.value = false
    failure.value = cause?.message || String(cause)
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
  const action = on ? 'addEventListener' : 'removeEventListener'
  window[action]('keydown', swallowKeys, true)
})

onMounted(() => {
  if (isLanMode()) return
  lan.retain()
  if (device.value) void enter()
})
onBeforeUnmount(() => {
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
