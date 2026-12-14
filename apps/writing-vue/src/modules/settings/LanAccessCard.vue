<template>
  <section id="settings-lan" class="card settings-card lan-card" aria-labelledby="settings-lan-title">
    <div class="panel-header">
      <div class="settings-card__head">
        <h2 id="settings-lan-title">{{ t('lan.title') }}</h2>
        <p class="field-help">{{ t('lan.card-help') }}</p>
      </div>
    </div>

    <div v-if="lan.error.value" class="inline-message inline-message-error" role="alert">
      {{ t('lan.error', { message: lan.error.value }) }}
    </div>

    <div class="setting-row">
      <div class="setting-row__copy">
        <strong id="lan-switch-title">{{ t('lan.switch-title') }}</strong>
        <span id="lan-switch-help">{{ t('lan.switch-help') }}</span>
      </div>
      <div class="setting-row__control">
        <label class="check-label">
          <SettingSwitch id="lan-switch" :model-value="running" :disabled="busy || !ready"
            aria-labelledby="lan-switch-title" aria-describedby="lan-switch-help" @update:model-value="toggle" />
          <span>{{ busy ? t('lan.starting') : running ? t('settings.on') : t('settings.off') }}</span>
        </label>
      </div>
    </div>

    <div v-if="device" class="setting-row lan-device">
      <div class="setting-row__copy">
        <strong>{{ t('lan.connected') }}</strong>
        <span class="lan-device__name">
          {{ device.name || t('lan.device-unknown') }}
          <span :class="['tag', device.online ? 'tag-success' : 'tag-neutral']">{{ device.online ? t('lan.online') : t('lan.offline') }}</span>
        </span>
        <span>{{ t('lan.disconnect-help') }}</span>
      </div>
      <div class="setting-row__control">
        <button class="btn btn-secondary" type="button" :disabled="busy" @click="disconnect">{{ t('lan.disconnect') }}</button>
      </div>
    </div>

    <div v-else-if="running && address" class="lan-pairing">
      <img v-if="qrSrc" class="lan-pairing__qr" :src="qrSrc" :alt="t('lan.qr-alt')" width="176" height="176" />
      <div class="lan-pairing__copy">
        <p class="lan-pairing__label">{{ t('lan.scan') }}</p>
        <p class="lan-pairing__label">{{ t('lan.code') }}</p>
        <p class="lan-pairing__code" aria-live="polite">{{ code }}</p>
        <p class="lan-pairing__label">{{ t('lan.enter-manually') }}</p>
        <label v-if="status.addresses.length > 1" class="lan-pairing__pick">
          <span class="lan-pairing__label">{{ t('lan.address-pick') }}</span>
          <select class="select" v-model="pickedIndex">
            <option v-for="(item, index) in status.addresses" :key="item.url" :value="index">{{ item.name }} · {{ item.ip }}</option>
          </select>
        </label>
        <span class="settings-path" :title="address.url">{{ address.url }}</span>
      </div>
    </div>

    <ul v-if="running" class="lan-hints">
      <li>{{ t('lan.hint-wifi') }}</li>
      <li>{{ t('lan.hint-firewall') }}</li>
      <li>{{ t('lan.hint-isolation') }}</li>
      <li>{{ t('lan.hint-awake') }}</li>
      <li>{{ t('lan.hint-plain') }}</li>
    </ul>
  </section>
</template>

<script setup>
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { t } from '@/i18n/index.js'
import { useLanState } from '@/composables/useLanState.js'
import SettingSwitch from './SettingSwitch.vue'

const lan = useLanState()
const busy = ref(false)
const pickedIndex = ref(0)

const status = computed(() => lan.status.value)
const ready = computed(() => status.value !== null)
const running = computed(() => status.value?.running === true)
const device = computed(() => status.value?.device || null)
const code = computed(() => status.value?.pairingCode || '')
const address = computed(() => {
  const list = status.value?.addresses || []
  return list[pickedIndex.value] || list[0] || null
})
// The SVG is rendered through <img>, never injected as markup.
const qrSrc = computed(() => address.value?.qrSvg ? `data:image/svg+xml;charset=utf-8,${encodeURIComponent(address.value.qrSvg)}` : '')

watch(() => status.value?.addresses?.length, () => { pickedIndex.value = 0 })

async function run(call) {
  busy.value = true
  try {
    await call()
  } catch {
    // The composable already put the message in lan.error.
  } finally {
    busy.value = false
  }
}

const toggle = (on) => run(on ? lan.start : lan.stop)
const disconnect = () => run(lan.disconnect)

onMounted(lan.retain)
onBeforeUnmount(lan.release)
</script>

<style scoped>
.lan-pairing {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--anth-space-4) var(--anth-space-5);
  padding: var(--anth-space-3) 0;
  border-top: 1px solid var(--anth-rule);
}

.lan-pairing__qr {
  flex: none;
  inline-size: 176px;
  block-size: 176px;
  padding: var(--anth-space-2);
  border: 1px solid var(--anth-card-border);
  border-radius: var(--anth-radius-card);
  background: #fff;
}

.lan-pairing__copy {
  display: grid;
  flex: 1 1 220px;
  gap: var(--anth-space-1);
  min-width: 0;
}

.lan-pairing__label {
  margin: 0;
  color: var(--anth-ink-muted);
  font-size: var(--anth-text-small-size);
}

.lan-pairing__code {
  margin: 0;
  color: var(--anth-ink-strong);
  font-family: var(--anth-font-mono);
  font-size: var(--anth-text-2xl);
  font-variant-numeric: tabular-nums;
  letter-spacing: 0.2em;
}

.lan-pairing__pick { display: grid; gap: var(--anth-space-1); }

.lan-device__name { display: flex; align-items: center; gap: var(--anth-space-2); }

.lan-hints {
  margin: 0;
  padding: var(--anth-space-3) 0 0 var(--anth-space-5);
  border-top: 1px solid var(--anth-rule);
  color: var(--anth-ink-muted);
  font-size: var(--anth-text-small-size);
}
</style>
