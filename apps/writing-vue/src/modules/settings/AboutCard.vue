<template>
  <section id="settings-info" class="card settings-card system-info-panel" aria-labelledby="settings-info-title">
    <div class="panel-header">
      <div class="settings-card__head">
        <h2 id="settings-info-title">{{ t('settings.about') }}</h2>
        <p class="field-help">{{ t('settings.app-version-runtime-and-feedback') }}</p>
      </div>
    </div>
    <div class="about-identity">
      <p class="about-identity__name">IELTS Atlas</p>
      <p class="version">{{ t('settings.version') }} {{ appVersion }}</p>
    </div>
    <dl class="about-info">
      <div class="info-row"><dt class="label">{{ t('settings.app-type') }}</dt><dd class="value">{{ t('settings.native-tauri-2-desktop-client') }}</dd></div>
      <div class="info-row"><dt class="label">{{ t('settings.app-and-data-backend') }}</dt><dd class="value">Rust + SQLite</dd></div>
      <div class="info-row"><dt class="label">{{ t('settings.desktop-host') }}</dt><dd class="value">{{ hostName }}</dd></div>
      <div class="info-row"><dt class="label">{{ t('settings.tauri-version') }}</dt><dd class="value">{{ tauriVersion }}</dd></div>
      <div class="info-row"><dt class="label">{{ t('settings.data-folder') }}</dt><dd class="value settings-path" :title="userDataPath || pathsLoadingLabel">{{ userDataPath || pathsLoadingLabel }}</dd></div>
      <div v-if="backupsPath || pathsResolved" class="info-row"><dt class="label">{{ t('settings.snapshot-folder-3') }}</dt><dd class="value settings-path" :title="backupsPath || ''">{{ backupsPath || t('settings.unavailable') }}</dd></div>
    </dl>
    <div class="about-features">
      <h3>{{ t('settings.features') }}</h3>
      <ul>
        <li><span>{{ t('settings.writing') }}</span>{{ t('settings.topic-bank-free-writing-draft-recovery-and') }}</li>
        <li><span>{{ t('settings.reading') }}</span>{{ t('settings.practice-sets-endless-mode-answering-and-review') }}</li>
        <li><span>{{ t('settings.data') }}</span>{{ t('settings.rust-and-sqlite-store-practice-settings-and') }}</li>
        <li><span>{{ t('settings.security') }}</span>{{ t('settings.api-keys-are-stored-in-the-system') }}</li>
        <li><span>{{ t('settings.restore') }}</span>{{ t('settings.export-and-verify-imports-or-restore-from') }}</li>
        <li><span>{{ t('settings.updates') }}</span>{{ t('settings.release-builds-can-enable-native-tauri-update') }}</li>
      </ul>
    </div>
    <div class="settings-credit">
      <a href="https://docs.qq.com/doc/DSXZhWUtqeVN0d1ZT" target="_blank" rel="noopener noreferrer" class="btn btn-link btn-sm inline-hover-link">{{ t('settings.send-feedback') }}</a>
      <a href="https://github.com/sallowayma-git" target="_blank" rel="noopener noreferrer" class="btn btn-link btn-sm">{{ t('settings.created-by-salloway') }}</a>
    </div>
  </section>
</template>

<script setup>
import { t } from '@/i18n/index.js'
import { computed, onMounted, ref } from 'vue'
import { invokeCommand } from '@/api/tauri-bridge.js'

const emit = defineEmits(['version'])

const hostName = ref('Tauri')
const tauriVersion = ref('N/A')
const appVersion = ref('N/A')
const userDataPath = ref('')
const backupsPath = ref('')
const pathsResolved = ref(false)
const pathsLoadingLabel = computed(() => (pathsResolved.value ? t('settings.unavailable') : t('settings.loading')))

async function loadTauriAboutInfo() {
  try {
    const info = await invokeCommand('get_app_info')
    hostName.value = info?.host || 'tauri'
    tauriVersion.value = info?.tauriVersion || info?.tauri_version || 'N/A'
    appVersion.value = info?.version || 'N/A'
    emit('version', appVersion.value)
    const paths = await invokeCommand('get_app_data_paths')
    userDataPath.value = paths?.appData || paths?.app_data || ''
    backupsPath.value = paths?.backups || ''
  } catch (error) {
    hostName.value = 'tauri'
    tauriVersion.value = 'N/A'
    userDataPath.value = t('settings.unavailable-outside-the-tauri-runtime')
    backupsPath.value = ''
  } finally {
    pathsResolved.value = true
  }
}

onMounted(loadTauriAboutInfo)
</script>

<style scoped>
.settings-credit { display: flex; flex-wrap: wrap; gap: var(--anth-space-3); margin-top: var(--anth-space-3); }

.info-row {
  display: grid;
  grid-template-columns: 9em minmax(0, 1fr);
  gap: var(--anth-space-3);
  padding: var(--anth-space-2) 0;
  border-bottom: 1px solid var(--anth-rule);
  font-size: var(--anth-text-small-size);
}

.info-row:last-child { border-bottom: 0; }
.info-row .label { color: var(--anth-ink-muted); }
.info-row .value { min-width: 0; margin: 0; overflow-wrap: anywhere; }

.about-identity { display: flex; flex-wrap: wrap; align-items: baseline; gap: var(--anth-space-1) var(--anth-space-3); }
.about-identity__name { margin: 0; color: var(--anth-ink-strong); font-family: var(--anth-font-serif); font-size: var(--anth-text-lg); }
.version { margin: 0; color: var(--anth-ink-muted); font-size: var(--anth-text-small-size); font-variant-numeric: tabular-nums; }
.about-info { display: grid; margin: var(--anth-space-4) 0 0; border-top: 1px solid var(--anth-rule); border-bottom: 1px solid var(--anth-rule); }
.about-features { margin-top: var(--anth-space-4); }
.about-features h3 { margin: 0 0 var(--anth-space-2); }

.about-features ul {
  display: grid;
  gap: 6px;
  margin: 0;
  padding: 0;
  list-style: none;
  font-size: var(--anth-text-small-size);
}

.about-features li span { display: inline-block; min-width: 3em; margin-right: var(--anth-space-3); color: var(--anth-ink-muted); }

@media (max-width: 640px) {
  .info-row { grid-template-columns: minmax(0, 1fr); gap: 2px; }
}
</style>
