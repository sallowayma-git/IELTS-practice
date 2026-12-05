export const apiKeySettingsRoute = { name: 'Settings', query: { setup: 'api-key' } }
export const apiKeyRecoveryEvent = 'atlas:api-key-recovery'

export function suggestsApiKey(error) {
  return error?.context?.suggest_api_key === true || error?.suggest_api_key === true
    || String(error?.code || '').startsWith('ai.subscription.')
}
