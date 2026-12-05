export const PROVIDER_DEFAULTS = Object.freeze({
  openai: {
    base_url: 'https://api.openai.com/v1',
    protocol: 'chat'
  },
  openrouter: {
    base_url: 'https://openrouter.ai/api/v1',
    protocol: 'chat'
  },
  deepseek: {
    base_url: 'https://api.deepseek.com/v1',
    protocol: 'chat'
  },
  anthropic: {
    base_url: 'https://api.anthropic.com',
    protocol: 'anthropic'
  },
  custom: {
    base_url: '',
    protocol: 'chat'
  }
})

export function normalizeProviderUrl(url) {
  return String(url || '').trim().replace(/\/+$/, '')
}

export function getProviderDefaultBaseUrl(provider) {
  return PROVIDER_DEFAULTS[provider]?.base_url || ''
}

export function isProviderDefaultUrl(provider, url) {
  const defaults = PROVIDER_DEFAULTS[provider]
  return Boolean(defaults && normalizeProviderUrl(url) === normalizeProviderUrl(defaults.base_url))
}

export function resolveProviderBaseUrlOnChange({ provider, currentBaseUrl, isLinked }) {
  if (!isLinked) {
    return String(currentBaseUrl || '')
  }
  return PROVIDER_DEFAULTS[provider]?.base_url ?? String(currentBaseUrl || '')
}
