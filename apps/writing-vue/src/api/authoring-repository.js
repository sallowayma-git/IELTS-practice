import { invokeData } from './tauri-bridge.js'

// Actions and answers: developer/docs/practice-sets.md
export const authoringAction = (action) => invokeData('authoring', { action })
export const pickExamAudio = () => invokeData('authoring_pick_audio')
export const practiceSetsAction = (action) => invokeData('practice_sets', { action })
