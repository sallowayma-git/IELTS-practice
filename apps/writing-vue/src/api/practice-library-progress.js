import { invokeCommand, unwrapCommandResponse } from './tauri-bridge.js'

async function call(command, args) {
  return unwrapCommandResponse(await invokeCommand(command, args), command)
}

export function getPracticeLibraryProgress(activity) {
  return call('practice_library_progress', { activity })
}

export function updatePracticeLibraryFlags(activity, assetId, patch) {
  return call('practice_library_update_flags', {
    cmd: { activity, assetId, isFavorite: patch.isFavorite, isManuallyDone: patch.isManuallyDone }
  })
}
