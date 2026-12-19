import { invokeData as call } from './tauri-bridge.js'

export const onlineReadingSuite = {
  create: (selections, idempotencyKey) => call('online_suite_create', { selections, idempotencyKey }),
  get: suiteId => call('online_suite_get', { suiteId }),
  progress: suiteId => call('online_suite_get', { suiteId, progressOnly: true }),
  list: () => call('online_suite_list'),
  retry: suiteId => call('online_suite_retry', { suiteId }),
  // A null answers value saves only the time checkpoint.
  save: (suiteId, part, answers, durationMs) => call('online_suite_save', { suiteId, part, answers, durationMs }, { allowNull: true }),
  submit: (suiteId, part, answers, durationMs) => call('online_suite_submit', { suiteId, part, answers, durationMs }),
  restart: (suiteId, idempotencyKey) => call('online_suite_restart', { suiteId, idempotencyKey })
}
