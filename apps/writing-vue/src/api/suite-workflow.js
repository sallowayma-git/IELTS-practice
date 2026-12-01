import { invokeCommand, unwrapCommandResponse } from './tauri-bridge.js'

async function call(name, args = {}) {
  return unwrapCommandResponse(await invokeCommand(name, args), name)
}

export const suiteWorkflow = {
  review: suiteId => call('suite_get_review', { suiteId }),
  compare: suiteId => call('suite_compare', { suiteId }),
  restart: cmd => call('suite_restart', { cmd }),
  aiReview: suiteId => call('suite_get_ai_review', { suiteId }),
  runAiReview: suiteId => call('suite_run_ai_review', { suiteId }),
  owner: attemptId => call('reading_suite_owner', { attemptId }),
  prepare: (cmd) => call('suite_prepare', { cmd }),
  start: (cmd) => call('suite_start', { cmd }),
  progress: (cmd) => call('suite_save_progress', { cmd }),
  submit: (suiteId) => call('suite_submit_all', { cmd: { suiteId, idempotencyKey: `${suiteId}:finalize` } }),
  active: () => call('suite_list_active')
}
