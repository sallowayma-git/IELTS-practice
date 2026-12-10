/**
 * Custom prompt profiles — Tauri only. Rust/SQLite owns profiles, the one-active
 * invariant and the injection-point catalogue; this module is a thin command
 * adapter. Original system prompts never cross this boundary.
 */

import { invokeCommand, unwrapCommandResponse } from '@/api/tauri-bridge.js'

async function call(command, args) {
  return unwrapCommandResponse(await invokeCommand(command, args), command)
}

/** [{ pointId, group, maxChars }] (labels live in the i18n catalog) */
export const listPromptPoints = () => call('prompt_points_list').then((rows) => rows || [])

/** { activeId, profiles: [{ id, name, isActive, updatedAt, customizedPoints }] } */
export const getPromptProfilesState = () => call('prompt_profiles_state')

export const getPromptItem = (pointId) => call('prompt_profile_item_get', { pointId })

export const savePromptItem = (pointId, body) => call('prompt_profile_item_save', { pointId, body })

export const createPromptProfile = (name) => call('prompt_profile_create', { name })

export const activatePromptProfile = (id) => call('prompt_profile_activate', { id })

export const renamePromptProfile = (id, name) => call('prompt_profile_rename', { id, name })

export const deletePromptProfile = (id) => call('prompt_profile_delete', { id })
