import { t, formatUiError } from '@/i18n/index.js'
import { computed, ref, watch } from 'vue'
import { configs } from '@/api/client.js'
import { createRequestGate } from '@/utils/request-gate.js'
import {
  PROVIDER_DEFAULTS,
  isProviderDefaultUrl,
  resolveProviderBaseUrlOnChange
} from '@/utils/provider-form.js'

const blankForm = () => ({
  id: null,
  config_name: '',
  provider: 'openai',
  protocol: 'chat',
  base_url: 'https://api.openai.com/v1',
  api_key: '',
  default_model: 'gpt-4o-mini'
})

// One list for the whole page: the AI card counts it, the dialog edits it.
const apiConfigs = ref([])
const apiLoading = ref(false)
const apiForm = ref(blankForm())
const isApiFormUrlLinked = ref(true)
// What the form held when it was last loaded or reset; anything else is unsaved typing.
const formBaseline = ref(JSON.stringify(apiForm.value))
const isApiFormDirty = computed(() => JSON.stringify(apiForm.value) !== formBaseline.value)
const testingConfigId = ref(null)
const gate = createRequestGate()

watch(() => apiForm.value.base_url, (nextBaseUrl) => {
  isApiFormUrlLinked.value = isProviderDefaultUrl(apiForm.value.provider, nextBaseUrl)
})

const enabledConfigCount = computed(() => apiConfigs.value.filter((item) => item.is_enabled).length)
const totalConfigCount = computed(() => apiConfigs.value.length)
const usesSubscription = computed(() => apiConfigs.value.some(
  (config) => config.is_default && config.credential?.kind === 'subscription'
))
const editingConfigNeedsKey = computed(() => {
  const id = apiForm.value.id
  if (!id) return false
  return apiConfigs.value.find((item) => item.id === id)?.has_secret === false
})

/**
 * Resolves true unless the reload failed; a superseded request is not a failure.
 * Mutations gate their success message on it, so a green banner never paints
 * over a stale list.
 */
async function loadApiConfigs(onError = () => {}) {
  const requestId = gate.begin()
  apiLoading.value = true
  try {
    const next = await configs.list()
    if (gate.isCurrent(requestId)) apiConfigs.value = next
    return true
  } catch (error) {
    if (!gate.isCurrent(requestId)) return true
    console.error(t('settings.could-not-load-api-configurations'), error)
    onError(t('settings.could-not-load-api-configurations') + ' ' + formatUiError(error))
    return false
  } finally {
    if (gate.isCurrent(requestId)) apiLoading.value = false
  }
}

function resetApiForm() {
  apiForm.value = blankForm()
  formBaseline.value = JSON.stringify(apiForm.value)
  isApiFormUrlLinked.value = true
}

function editConfig(item) {
  apiForm.value = {
    id: item.id,
    config_name: item.config_name,
    provider: item.provider,
    protocol: item.protocol,
    base_url: item.base_url,
    api_key: '',
    default_model: item.default_model
  }
  formBaseline.value = JSON.stringify(apiForm.value)
  isApiFormUrlLinked.value = isProviderDefaultUrl(item.provider, item.base_url)
}

function onApiProviderChange(provider) {
  if (!apiForm.value.id && provider === 'gemini' && apiForm.value.default_model === 'gpt-4o-mini') {
    apiForm.value.default_model = ''
  }
  apiForm.value.protocol = PROVIDER_DEFAULTS[provider].protocol
  apiForm.value.base_url = resolveProviderBaseUrlOnChange({
    provider,
    currentBaseUrl: apiForm.value.base_url,
    isLinked: isApiFormUrlLinked.value
  })
}

const isToggleBlocked = (item) => Boolean(item.is_enabled && enabledConfigCount.value <= 1)

function getToggleBlockedReason(item) {
  return isToggleBlocked(item) ? t('settings.keep-at-least-one-enabled-configuration') : ''
}

function isDeleteBlocked(item) {
  if (totalConfigCount.value <= 1) return true
  return Boolean(item.is_enabled && enabledConfigCount.value <= 1)
}

function getDeleteBlockedReason(item) {
  if (totalConfigCount.value <= 1) return t('settings.keep-at-least-one-usable-configuration')
  if (item.is_enabled && enabledConfigCount.value <= 1) return t('settings.keep-at-least-one-enabled-configuration-before')
  return ''
}

export function useAiConfigs() {
  return {
    apiConfigs,
    apiLoading,
    apiForm,
    isApiFormUrlLinked,
    isApiFormDirty,
    testingConfigId,
    enabledConfigCount,
    totalConfigCount,
    usesSubscription,
    editingConfigNeedsKey,
    loadApiConfigs,
    resetApiForm,
    editConfig,
    onApiProviderChange,
    isToggleBlocked,
    getToggleBlockedReason,
    isDeleteBlocked,
    getDeleteBlockedReason
  }
}
