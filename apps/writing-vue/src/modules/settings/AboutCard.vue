<template>
  <section id="settings-info" class="card settings-card" aria-labelledby="settings-info-title">
    <div class="settings-card__head">
      <h2 id="settings-info-title">{{ t('settings.about') }}</h2>
    </div>

    <div class="about-identity">
      <div class="about-identity__brand">
        <AppLogo :size="56" />
        <p class="about-identity__name">{{ APP_NAME }}</p>
      </div>
      <p class="version">{{ t('settings.version') }} {{ appVersion }}</p>
    </div>

    <div class="about-updates">
      <div class="setting-row">
        <div class="setting-row__copy">
          <strong>{{ t('settings.app-updates') }}</strong>
        </div>
        <div class="setting-row__control">
          <button class="btn btn-secondary" id="check-updates-btn" type="button" data-update-action="open-modal"
            @click="emit('updates')">{{ t('settings.check-for-updates') }}</button>
        </div>
      </div>
      <div class="setting-row">
        <div class="setting-row__copy">
          <strong id="ota-auto-check-title">{{ t('settings.check-for-updates-automatically') }}</strong>
          <span id="ota-auto-check-help">{{ t('settings.auto-check-updates-help') }}</span>
        </div>
        <div class="setting-row__control">
          <label class="check-label">
            <SettingSwitch id="ota-auto-check" :model-value="otaAutoCheck" aria-labelledby="ota-auto-check-title"
              aria-describedby="ota-auto-check-help" @update:model-value="saveOtaAutoCheck" />
            <span>{{ otaAutoCheck ? t('settings.on') : t('settings.off') }}</span>
          </label>
        </div>
      </div>
    </div>

    <footer class="about-footer">
      <a :href="PROFILE_URL" target="_blank" rel="noopener noreferrer" class="about-signature"
        :aria-label="t('settings.author-on-github')" :title="t('settings.author-on-github')"
        @click="openGitHub($event, 'open_author_profile', 'settings.author-on-github-error')">
        <img class="about-signature__horse" :src="horse" alt="" />
        <img class="about-signature__ink" :src="signature" alt="Salloway" />
      </a>
      <a :href="REPOSITORY_URL" target="_blank" rel="noopener noreferrer" class="btn btn-ghost btn-icon about-github"
        :aria-label="t('settings.project-on-github')" :title="t('settings.project-on-github')"
        @click="openGitHub($event, 'open_project_repository', 'settings.project-on-github-error')">
        <svg viewBox="0 0 16 16" width="22" height="22" fill="currentColor" aria-hidden="true">
          <path d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82a7.65 7.65 0 0 1 2-.27c.68 0 1.36.09 2 .27 1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.013 8.013 0 0 0 16 8c0-4.42-3.58-8-8-8Z" />
        </svg>
      </a>
    </footer>
    <p v-if="githubError" class="inline-message inline-message-error" role="alert">{{ githubError }}</p>
  </section>
</template>

<script setup>
import { onMounted, ref } from 'vue'
import { invokeCommand, isTauriRuntime } from '@/api/tauri-bridge.js'
import horse from '@/assets/branding/salloway-horse.png'
import signature from '@/assets/branding/salloway-mark.png'
import AppLogo from '@/components/AppLogo.vue'
import { AUTO_CHECK_KEY } from '@/composables/useAppUpdates.js'
import { useTauriPreferences } from '@/composables/useTauriPreferences.js'
import { APP_NAME } from '@/config/branding.js'
import { t } from '@/i18n/index.js'
import { version as bundledVersion } from '../../../../../src-tauri/tauri.conf.json'
import SettingSwitch from './SettingSwitch.vue'

const REPOSITORY_URL = 'https://github.com/sallowayma-git/IELTS-practice'
const PROFILE_URL = 'https://github.com/sallowayma-git'
const emit = defineEmits(['version', 'updates'])
const appVersion = ref(bundledVersion)
const githubError = ref('')
const otaPreferences = useTauriPreferences()
const otaAutoCheck = ref(true)

otaPreferences.hydrate().then(() => {
  otaAutoCheck.value = otaPreferences.get(AUTO_CHECK_KEY, true) !== false
})

function saveOtaAutoCheck(enabled) {
  otaAutoCheck.value = enabled
  otaPreferences.set(AUTO_CHECK_KEY, enabled)
}

async function openGitHub(event, command, errorKey) {
  if (!isTauriRuntime()) return
  event.preventDefault()
  githubError.value = ''
  try {
    await invokeCommand(command)
  } catch {
    githubError.value = t(errorKey)
  }
}

onMounted(async () => {
  emit('version', appVersion.value)
  if (!isTauriRuntime()) return
  const info = await invokeCommand('get_app_info').catch(() => null)
  if (!info?.version) return
  appVersion.value = info.version
  emit('version', appVersion.value)
})
</script>

<style scoped>
.about-identity {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: var(--anth-space-1) var(--anth-space-3);
}

.about-identity__brand {
  display: flex;
  align-items: center;
  gap: var(--anth-space-3);
}

.about-identity__name {
  margin: 0;
  color: var(--anth-ink-strong);
  font-family: var(--anth-font-serif);
  font-size: min(var(--anth-text-h1-size), 10vw);
  font-weight: var(--anth-weight-bold);
  line-height: var(--anth-text-h1-line);
}

.version {
  margin: 0;
  color: var(--anth-ink-muted);
  font-size: var(--anth-text-small-size);
  font-variant-numeric: tabular-nums;
}

.about-updates,
.about-footer {
  border-top: 1px solid var(--anth-rule);
}

.about-footer {
  display: flex;
  align-items: end;
  justify-content: space-between;
  gap: var(--anth-space-3);
  padding-block-start: var(--anth-space-4);
}

.about-signature {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  align-items: center;
  flex: 0 1 20.5rem;
  min-inline-size: 0;
}

.about-signature img {
  display: block;
  grid-area: 1 / 1;
}

.about-signature__horse {
  justify-self: start;
  inline-size: 23%;
}

.about-signature__ink {
  justify-self: end;
  inline-size: 94%;
  transform: scale(0.94);
  transform-origin: left center;
}

:global([data-atlas-theme='dark']) .about-signature__ink { filter: invert(1); }
.about-github { flex: none; }
</style>
