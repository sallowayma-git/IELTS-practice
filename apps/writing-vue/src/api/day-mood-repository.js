import { invokeCommand, unwrapCommandResponse } from './tauri-bridge.js'

/**
 * Both answer `{ today, moods: { 'YYYY-MM-DD': { mood, chosen } } }`: the days
 * asked for that have a monster, and always today's.
 */
export async function getDayMoods(from, to) {
  return unwrapCommandResponse(await invokeCommand('day_moods', { from, to }), 'day moods')
}

/** `mood: null` hands the day back to the automatic rule. */
export async function setDayMood(day, mood) {
  return unwrapCommandResponse(await invokeCommand('day_mood_set', { day, mood }), 'day mood')
}
