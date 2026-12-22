<template>
  <div ref="root" class="settings-detail-modal" role="dialog" aria-modal="true" :aria-label="t('settings.ai-configuration')" v-on="scrim">
    <section class="dialog dialog-lg settings-detail-panel">
      <div class="settings-detail-chrome">
        <header class="settings-detail-head">
          <div class="settings-detail-head__copy">
            <h3>{{ activeTabMeta.title }}</h3>
            <p class="field-help">{{ activeTabMeta.description }}</p>
          </div>
          <button class="btn btn-icon settings-detail-close" type="button" :aria-label="t('settings.close-ai-configuration')" @click="requestClose">×</button>
        </header>
        <DiscardBar
          v-if="discarding"
          :label="t('settings.discard-unsaved-changes')"
          :message="t('settings.discard-your-unsaved-changes')"
          :keep-label="t('settings.keep-editing')"
          :confirm-label="t('settings.discard-changes')"
          :return-focus="firstField"
          @keep="discarding = false"
          @confirm="emit('close')"
        />

        <nav class="tabs settings-tabs" :aria-label="t('settings.ai-configuration-sections')">
          <button
            v-for="tab in TABS"
            :key="tab.key"
            type="button"
            :class="['tab settings-tab', { active: activeTab === tab.key }]"
            @click="activeTab = tab.key"
          >
            {{ tab.label }}
          </button>
        </nav>
      </div>

      <!-- API 配置 -->
        <section v-if="activeTab === 'api'" class="settings-panel">
          <div class="panel-header settings-panel__head">
            <div>
              <h3>{{ t('settings.evaluation-channel') }}</h3>
              <p>{{ t('settings.the-default-configuration-must-be-enabled-with') }}</p>
              <p>{{ t('settings.tool-probe-hint') }}</p>
            </div>
            <div class="settings-badges">
              <span class="tag tag-neutral">{{ totalConfigCount }} {{ t('settings.configurations') }}</span>
              <span class="tag tag-success">{{ enabledConfigCount }} {{ t('settings.enabled') }}</span>
            </div>
          </div>
          <div v-if="sectionMessages.api.message" :class="['inline-message', `inline-message-${sectionMessages.api.type}`]">
            {{ sectionMessages.api.message }}
          </div>
          <div v-if="apiLoading" class="settings-loading">{{ t('settings.loading-configurations') }}</div>
          <div v-else-if="!apiConfigs.length" class="settings-empty">{{ t('settings.no-api-configurations-yet') }}</div>
          <div v-else class="list settings-list">
            <div v-for="item in apiConfigs" :key="item.id" class="list-row settings-list__row">
              <div class="list-row-main">
                <div class="settings-list__title">
                  <strong>{{ item.config_name }}</strong>
                  <span v-if="item.is_default" class="tag tag-accent">{{ t('settings.default') }}</span>
                  <span :class="['tag', item.is_enabled ? 'tag-success' : 'tag-neutral']">
                    {{ item.is_enabled ? t('settings.enabled-2') : t('settings.disabled') }}
                  </span>
                  <span v-if="!item.has_secret" class="tag tag-neutral">{{ item.credential?.kind === 'subscription' ? t('settings.sign-in-again') : t('settings.re-enter-api-key') }}</span>
                </div>
                <div class="list-row-meta">
                  <span>{{ item.provider }}</span>
                  <span>{{ item.default_model }}</span>
                </div>
              </div>
              <div class="list-row-trail">
                <button v-if="item.credential?.kind === 'subscription'" class="btn btn-ghost btn-sm" type="button" @click="emit('subscriptions')">{{ t('settings.manage-subscriptions') }}</button>
                <button v-else class="btn btn-ghost btn-sm" type="button" @click="editConfig(item)">{{ t('settings.edit') }}</button>
                <button
                  class="btn btn-ghost btn-sm"
                  type="button"
                  :disabled="testingConfigId === item.id || !item.has_secret"
                  :title="item.has_secret ? '' : t('settings.re-enter-and-save-this-configuration-s')"
                  @click="testConfig(item.id)"
                >
                  {{ testingConfigId === item.id ? t('settings.testing') : t('settings.test') }}
                </button>
                <button
                  class="btn btn-ghost btn-sm"
                  type="button"
                  :disabled="item.is_default || !item.is_enabled || !item.has_secret"
                  :title="item.is_default ? t('settings.already-the-default') : (!item.is_enabled ? t('settings.enable-the-configuration-before-setting-it-as') : (!item.has_secret ? t('settings.re-enter-this-configuration-s-api-key') : ''))"
                  @click="setDefaultConfig(item.id)"
                >
                  {{ t('settings.set-as-default') }}
                </button>
                <button
                  class="btn btn-ghost btn-sm"
                  type="button"
                  :disabled="isToggleBlocked(item)"
                  :title="getToggleBlockedReason(item)"
                  @click="toggleConfig(item.id)"
                >
                  {{ item.is_enabled ? t('settings.disabled') : t('settings.enabled-2') }}
                </button>
                <button
                  class="btn btn-danger-ghost btn-sm"
                  type="button"
                  :disabled="isDeleteBlocked(item)"
                  :title="getDeleteBlockedReason(item)"
                  @click="requestRemoveConfig(item.id)"
                >
                  {{ t('settings.delete') }}
                </button>
              </div>
            </div>
          </div>
        </section>

        <section v-if="activeTab === 'api'" ref="apiKeyForm" class="settings-panel">
          <div class="panel-header settings-panel__head">
            <div>
              <h3>{{ apiForm.id ? t('settings.edit-configuration') : t('settings.new-configuration') }}</h3>
              <p>{{ apiForm.id ? (editingConfigNeedsKey ? t('settings.this-configuration-was-imported-and-its-api') : t('settings.leave-the-api-key-blank-to-keep')) : t('settings.enter-an-api-key-for-the-new') }}</p>
            </div>
          </div>
          <div class="settings-form-grid">
            <label class="field">
              <span class="field-label">{{ t('settings.configuration-name') }}</span>
              <input class="input" v-model="apiForm.config_name" :placeholder="t('settings.for-example-openai-primary')" />
            </label>
            <label class="field">
              <span class="field-label">{{ t('settings.provider') }}</span>
              <select class="select" v-model="apiForm.provider" @change="onApiProviderChange($event.target.value)">
                <option value="openai">OpenAI</option>
                <option value="openrouter">OpenRouter</option>
                <option value="deepseek">DeepSeek</option>
                <option value="anthropic">Anthropic</option>
                <option value="gemini">Google Gemini</option>
                <option value="custom">{{ t('settings.custom') }}</option>
              </select>
            </label>
            <label class="field">
              <span class="field-label">{{ t('settings.protocol') }}</span>
              <select class="select" v-model="apiForm.protocol">
                <option value="chat">Chat Completions</option>
                <option value="responses">Responses</option>
                <option value="anthropic">Anthropic Messages</option>
                <option value="gemini">Gemini</option>
              </select>
            </label>
            <label class="field field--wide">
              <span class="field-label">Base URL</span>
              <input class="input" v-model="apiForm.base_url" :placeholder="apiForm.protocol === 'gemini' ? 'https://generativelanguage.googleapis.com/v1beta' : 'https://api.openai.com/v1'" />
              <small v-if="apiForm.protocol === 'gemini'" class="field-help">{{ t('settings.gemini-hint') }}</small>
              <small v-else class="field-help">{{ isApiFormUrlLinked ? t('settings.using-the-provider-s-default-address') : t('settings.using-a-custom-address') }}</small>
            </label>
            <label class="field">
              <span class="field-label">{{ t('settings.default-model') }}</span>
              <input class="input" v-model="apiForm.default_model" :placeholder="apiForm.protocol === 'gemini' ? 'gemini-4-neon' : 'gpt-4o-mini'" />
            </label>
            <label class="field">
              <span class="field-label">API Key</span>
              <input class="input" v-model="apiForm.api_key" :data-autofocus="focusForm || undefined" type="password" autocomplete="off" :placeholder="t('settings.leave-blank-to-keep-the-existing-key')" />
            </label>
          </div>
          <div class="form-actions">
            <button class="btn btn-primary" type="button" @click="saveApiConfig">{{ t('settings.save-configuration') }}</button>
            <button class="btn btn-secondary btn-warm-sand" type="button" @click="resetApiForm">{{ t('settings.reset') }}</button>
          </div>
        </section>

      <!-- 模型参数 -->
        <section v-if="activeTab === 'model'" class="settings-panel settings-panel--model">
          <div class="panel-header settings-panel__head">
            <div>
              <h3>{{ t('settings.temperature-mode') }}</h3>
              <p>{{ t('settings.temperature-affects-ai-scoring-strictness-and-the') }}</p>
            </div>
            <span v-if="!usesSubscription && modelSettings" class="tag tag-accent">{{ currentTemperatureSummary }}</span>
          </div>
          <div v-if="sectionMessages.model.message" :class="['inline-message', `inline-message-${sectionMessages.model.type}`]">
            {{ sectionMessages.model.message }}
          </div>

          <p v-if="modelLoading" class="settings-loading">{{ t('settings.loading-setting') }}</p>
          <button v-else-if="!modelSettings" class="btn btn-secondary" type="button" @click="loadSettings()">{{ t('settings.reload') }}</button>
          <p v-else-if="usesSubscription" class="inline-message inline-message-info">{{ t('settings.this-subscription-does-not-support-temperature-the') }}</p>
          <div v-else class="list temperature-modes">
            <button
              v-for="mode in temperatureModes"
              :key="mode.value"
              :class="['list-row mode-card', { active: modelSettings.temperature_mode === mode.value, 'is-selected': modelSettings.temperature_mode === mode.value }]"
              type="button"
              :disabled="modelSaving"
              @click="modelSettings.temperature_mode = mode.value"
            >
              <span class="mode-copy">
                <span class="mode-name">{{ mode.name }}</span>
                <span class="mode-desc">{{ mode.desc }}</span>
              </span>
              <span class="mode-temp">{{ getModeTemperatureLabel(mode) }}</span>
            </button>
          </div>

          <div v-if="!usesSubscription && modelSettings?.temperature_mode === 'custom'" class="custom-temperature-panel">
            <div class="panel-header settings-panel__head">
              <div>
                <h4>{{ t('settings.custom-task-temperatures') }}</h4>
                <p>{{ t('settings.set-each-task-separately-in-the-range') }}</p>
              </div>
            </div>
            <div class="custom-temperature-grid">
              <label class="field">
                <span class="field-label">Task 1</span>
                <input
                  class="input"
                  v-model.number="modelSettings.temperature_task1"
                  :disabled="modelSaving"
                  type="number"
                  min="0"
                  max="2"
                  step="0.1"
                />
              </label>
              <label class="field">
                <span class="field-label">Task 2</span>
                <input
                  class="input"
                  v-model.number="modelSettings.temperature_task2"
                  :disabled="modelSaving"
                  type="number"
                  min="0"
                  max="2"
                  step="0.1"
                />
              </label>
            </div>
          </div>

          <div v-if="modelSettings && !usesSubscription" class="settings-savebar">
            <div>
              <strong>{{ currentMode?.name || t('settings.current-mode') }}</strong>
              <span>{{ currentMode?.desc || t('settings.applies-to-future-evaluations-after-saving') }}</span>
            </div>
            <button class="btn btn-primary" type="button" @click="saveModelSettings" :disabled="modelSaving">
              {{ modelSaving ? t('settings.saving') : t('settings.save-settings') }}
            </button>
          </div>
        </section>
    </section>
  </div>
</template>

<script setup>
import { t, formatUiError } from '@/i18n/index.js'
import { computed, nextTick, onBeforeUnmount, onMounted, ref } from 'vue'
import { configs, settings } from '@/api/client.js'
import { createRequestGate } from '@/utils/request-gate.js'
import { useAiConfigs } from './useAiConfigs.js'
import DiscardBar from './DiscardBar.vue'
import { useModal } from '@/composables/useModal.js'
import { useSettingsConfirm } from './useSettingsConfirm.js'

const props = defineProps({
  initialTab: { type: String, default: 'api' },
  focusForm: { type: Boolean, default: false }
})
const emit = defineEmits(['close', 'subscriptions'])
const root = ref(null)
const discarding = ref(false)

// Typed form values are never dropped silently: the first dismissal asks, the next goes back to editing.
function requestClose() {
  if (discarding.value) discarding.value = false
  else if (isApiFormDirty.value) discarding.value = true
  else emit('close')
}
// "Keep editing" returns to the form, not to the close button that raised the bar.
const firstField = () => root.value?.querySelector('.settings-panel :is(input, select, textarea):not([disabled]):not([type="hidden"])')
const { scrim } = useModal({ root, close: requestClose, escape: true })
const confirm = useSettingsConfirm()

const TABS = [
  { key: 'api', label: t('settings.api-configuration'), title: t('settings.api-configuration'), description: t('settings.manage-evaluation-providers-default-models-and-connection') },
  { key: 'model', label: t('settings.model-parameters'), title: t('settings.model-parameters'), description: t('settings.choose-a-temperature-mode-for-evaluations-saved') }
]

const {
  apiConfigs, apiLoading, apiForm, isApiFormDirty, isApiFormUrlLinked, testingConfigId, enabledConfigCount, totalConfigCount,
  usesSubscription, editingConfigNeedsKey, loadApiConfigs, resetApiForm, editConfig, onApiProviderChange,
  isToggleBlocked, getToggleBlockedReason, isDeleteBlocked, getDeleteBlockedReason
} = useAiConfigs()

const activeTab = ref(TABS.some((tab) => tab.key === props.initialTab) ? props.initialTab : 'api')
const activeTabMeta = computed(() => TABS.find((tab) => tab.key === activeTab.value))
const apiKeyForm = ref(null)
const modelSaving = ref(false)
const modelLoading = ref(true)
const sectionMessages = ref({
  api: { type: 'info', message: '' },
  model: { type: 'info', message: '' }
})
const settingsGate = createRequestGate()

function setSectionMessage(section, type, message) {
  sectionMessages.value[section] = { type, message: String(message || '').trim() }
}

const clearSectionMessage = (section) => setSectionMessage(section, 'info', '')
const reloadConfigs = () => loadApiConfigs((message) => setSectionMessage('api', 'error', message))

// 温度模式配置
const temperatureModes = [
  {
    value: 'precise',
    name: t('settings.precise'),
    task1: 0.3,
    task2: 0.3,
    desc: t('settings.consistent-output-suitable-for-objective-scoring')
  },
  {
    value: 'balanced',
    name: t('settings.balanced'),
    task1: 0.5,
    task2: 0.5,
    desc: t('settings.recommended-balance-of-accuracy-and-detail')
  },
  {
    value: 'creative',
    name: t('settings.creative'),
    task1: 0.8,
    task2: 0.8,
    desc: t('settings.detailed-feedback-suitable-for-learning-and-analysis')
  },
  {
    value: 'custom',
    name: t('settings.custom-2'),
    task1: null,
    task2: null,
    desc: t('settings.works-with-older-settings-and-lets-you')
  }
]

const modelSettings = ref(null)
let savedModelSettings = null

const currentMode = computed(() => findTemperatureMode(modelSettings.value?.temperature_mode))
const currentTemperatureSummary = computed(() => `${resolveModeTemperature('task1')} / ${resolveModeTemperature('task2')}`)

function normalizeTemperatureValue(value, fallback = 0.5) {
  const parsed = typeof value === 'string' && value.trim() ? Number(value) : value
  return Number.isFinite(parsed) ? Math.max(0, Math.min(parsed, 2)) : fallback
}

function findTemperatureMode(modeValue) {
  return temperatureModes.find((mode) => mode.value === modeValue) || null
}

function resolveModeTemperature(taskKey) {
  const mode = findTemperatureMode(modelSettings.value.temperature_mode)
  if (!mode) return 0.5
  if (mode.value === 'custom') {
    return normalizeTemperatureValue(modelSettings.value[`temperature_${taskKey}`])
  }
  return mode[taskKey] ?? 0.5
}

function getModeTemperatureLabel(mode) {
  if (mode.value === 'custom') {
    return `Task 1 ${resolveModeTemperature('task1')} / Task 2 ${resolveModeTemperature('task2')}`
  }
  return `Task 1 ${mode.task1} / Task 2 ${mode.task2}`
}

async function saveApiConfig() {
  try {
    if (!apiForm.value.config_name || !apiForm.value.base_url || !apiForm.value.default_model) {
      setSectionMessage('api', 'error', t('settings.fill-in-all-required-fields'))
      return
    }

    const payload = {
      config_name: apiForm.value.config_name,
      provider: apiForm.value.provider,
      protocol: apiForm.value.protocol,
      base_url: apiForm.value.base_url,
      default_model: apiForm.value.default_model
    }
    if (apiForm.value.api_key) {
      payload.api_key = apiForm.value.api_key
    }

    if (apiForm.value.id) {
      if (editingConfigNeedsKey.value && !payload.api_key) {
        setSectionMessage('api', 'error', t('settings.this-configuration-has-no-usable-api-key'))
        return
      }
      await configs.update(apiForm.value.id, payload)
    } else {
      if (!payload.api_key) {
        setSectionMessage('api', 'error', t('settings.new-configurations-require-an-api-key'))
        return
      }
      await configs.create(payload)
    }

    resetApiForm()
    if (await reloadConfigs()) {
      setSectionMessage('api', 'success', t('settings.api-configuration-saved'))
    } else {
      setSectionMessage('api', 'error', t('settings.the-configuration-was-saved-but-the-list'))
    }
  } catch (error) {
    console.error(t('settings.could-not-save-the-api-configuration'), error)
    setSectionMessage('api', 'error', t('settings.could-not-save-the-api-configuration') + ' ' + formatUiError(error))
  }
}

function requestRemoveConfig(id) {
  const target = apiConfigs.value.find((item) => item.id === id)
  if (!target) return
  if (isDeleteBlocked(target)) {
    setSectionMessage('api', 'error', getDeleteBlockedReason(target))
    return
  }
  confirm({
    title: t('settings.delete-api-configuration'),
    message: t('settings.delete-the-configuration', { p0: (target.config_name) }),
    confirmLabel: t('settings.confirm-deletion'),
    onConfirm: async () => {
      await configs.delete(id)
      await reloadConfigs()
      setSectionMessage('api', 'success', t('settings.configuration-deleted'))
    }
  })
}

async function setDefaultConfig(id) {
  try {
    await configs.setDefault(id)
    if (await reloadConfigs()) {
      setSectionMessage('api', 'success', t('settings.default-configuration-updated'))
    } else {
      setSectionMessage('api', 'error', t('settings.the-default-was-updated-but-the-list'))
    }
  } catch (error) {
    console.error(t('settings.could-not-set-the-default'), error)
    setSectionMessage('api', 'error', t('settings.could-not-set-the-default') + ' ' + formatUiError(error))
  }
}

async function toggleConfig(id) {
  const target = apiConfigs.value.find((item) => item.id === id)
  if (!target) return

  if (isToggleBlocked(target)) {
    setSectionMessage('api', 'error', getToggleBlockedReason(target))
    return
  }

  try {
    await configs.toggleEnabled(id)
    if (await reloadConfigs()) {
      setSectionMessage('api', 'success', target.is_enabled ? t('settings.configuration-disabled') : t('settings.configuration-enabled'))
    } else {
      setSectionMessage('api', 'error', t('settings.the-status-changed-but-the-list-could'))
    }
  } catch (error) {
    console.error(t('settings.could-not-change-whether-the-configuration-is'), error)
    setSectionMessage('api', 'error', t('settings.could-not-change-the-status') + ' ' + formatUiError(error))
  }
}

async function testConfig(id) {
  const target = apiConfigs.value.find((item) => item.id === id)
  if (!target) {
    setSectionMessage('api', 'error', t('settings.the-api-configuration-to-test-does-not'))
    return
  }
  if (!target.has_secret) {
    editConfig(target)
    setSectionMessage('api', 'error', t('settings.re-enter-this-configuration-s-api-key-2'))
    return
  }
  testingConfigId.value = id
  clearSectionMessage('api')
  try {
    const result = await configs.test(id)
    setSectionMessage('api', 'success', t('settings.connected-ms-latency', { p0: (result.latencyMs ?? result.latency_ms ?? 0) }))
  } catch (error) {
    if (error?.code === 'ai.invalid_tool_probe') {
      setSectionMessage('api', 'error', t('settings.tool-probe-failed'))
      return
    }
    const message = error?.code === 'ai.test_output_truncated'
      ? t('settings.test-output-truncated')
      : t('settings.connection-failed') + ' ' + formatUiError(error)
    setSectionMessage('api', 'error', message)
  } finally {
    testingConfigId.value = null
  }
}

async function loadSettings(saveError = '') {
  const requestId = settingsGate.begin()
  modelLoading.value = true
  modelSettings.value = null
  clearSectionMessage('model')
  try {
    const allSettings = await settings.getAll()
    if (!settingsGate.isCurrent(requestId)) return
    savedModelSettings = {
      temperature_mode: findTemperatureMode(String(allSettings.temperature_mode).toLowerCase())?.value ?? 'balanced',
      temperature_task1: normalizeTemperatureValue(allSettings.temperature_task1, 0.3),
      temperature_task2: normalizeTemperatureValue(allSettings.temperature_task2, 0.5)
    }
    modelSettings.value = { ...savedModelSettings }
    if (saveError) setSectionMessage('model', 'error', saveError)
  } catch (error) {
    if (!settingsGate.isCurrent(requestId)) return
    console.error(t('settings.could-not-load-settings'), error)
    setSectionMessage('model', 'error', [saveError, t('settings.could-not-load-settings'), formatUiError(error)].filter(Boolean).join(' '))
  } finally {
    if (settingsGate.isCurrent(requestId)) modelLoading.value = false
  }
}

// 保存模型设置
async function saveModelSettings() {
  if (modelSaving.value || !modelSettings.value || usesSubscription.value) return
  const mode = modelSettings.value.temperature_mode
  // A preset keeps the last saved custom values, including when the learner
  // switched away from an unfinished custom edit.
  const updates = mode === 'custom' ? { ...modelSettings.value } : { ...savedModelSettings, temperature_mode: mode }
  if (![updates.temperature_task1, updates.temperature_task2].every(n => Number.isFinite(n) && n >= 0 && n <= 2)) {
    setSectionMessage('model', 'error', t('settings.set-custom-temperatures-between-0-0-and'))
    return
  }
  modelSaving.value = true
  clearSectionMessage('model')
  try {
    await settings.update(updates)
    savedModelSettings = updates
    modelSettings.value = { ...updates }
    setSectionMessage('model', 'success', mode === 'custom' ? t('settings.custom-temperatures-saved') : t('settings.model-settings-saved'))
  } catch (error) {
    console.error(t('settings.save-failed'), error)
    await loadSettings(t('settings.save-failed') + ' ' + formatUiError(error))
  } finally {
    modelSaving.value = false
  }
}

// The typed API Key must not outlive the dialog.
onBeforeUnmount(resetApiForm)

onMounted(async () => {
  loadSettings()
  if (props.focusForm) {
    await nextTick()
    apiKeyForm.value?.scrollIntoView({ block: 'nearest' })
  }
})
</script>
