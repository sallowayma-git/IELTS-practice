import { invoke } from '@tauri-apps/api/core'

export const isJiufenAsset = id => String(id || '').startsWith('jiufen-native-')

let pendingRestore
function restoreSession() {
  // Child routes can load before App.onMounted starts library synchronization.
  // Share only in-flight work; Rust owns renewal, expiry and logout state.
  if (!pendingRestore) {
    pendingRestore = invoke('jiufen_restore').finally(() => { pendingRestore = null })
  }
  return pendingRestore
}

async function invokeAuthenticated(command, args) {
  // An active session can serve cached material while background renewal or
  // catalog refresh is offline. Only a cold account needs restoration here.
  if (!await invoke('jiufen_is_connected')) await restoreSession()
  return invoke(command, args)
}

export const jiufen = {
  connected: () => invoke('jiufen_is_connected'),
  restore: restoreSession,
  send: email => invoke('jiufen_send_code', { email }),
  login: (email, code) => invoke('jiufen_login', { email, code }),
  logout: () => invoke('jiufen_disconnect'),
  library: refresh => invoke('jiufen_library', { refresh }),
  payload: assetId => invokeAuthenticated('jiufen_asset_payload', { assetId }),
  draftAssets: channel => invoke('jiufen_draft_assets', { channel }),
  recover: (channel, assetId, attemptId) => invokeAuthenticated('jiufen_submit', {
    cmd: { channel, assetId, attemptId, answers: {}, markedQuestions: [], recoverOnly: true },
  }),
  openUnit: (unitId, channel) => invokeAuthenticated('jiufen_open_unit', { unitId, channel }),
  listeningAudio: assetId => invokeAuthenticated('jiufen_listening_audio', { assetId }),
  submit: (channel, {assetId,attemptId,answers,markedQuestions,durationMs,questionTimeline}) =>
    invokeAuthenticated('jiufen_submit', {cmd: {channel,assetId,attemptId,answers:answers || {},markedQuestions:markedQuestions || [],questionTimeline:questionTimeline || [],durationMs}}),
  review: (assetId, attemptId) => invokeAuthenticated('jiufen_review', {assetId, attemptId}),
  studyMaterial: (assetId, channel, attemptId = null, retryMissing = false) =>
    invokeAuthenticated('jiufen_study_material', { assetId, channel, attemptId, retryMissing }),
}
