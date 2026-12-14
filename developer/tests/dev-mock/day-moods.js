// `day_moods` and `day_mood_set` for the browser preview. Picks work as in
// crates/ielts-db/src/day_mood.rs; the automatic mood follows the same idea without the streak.
import { MOOD_NAMES } from '../../../apps/writing-vue/src/components/mascot/moods.js'
import { addDays, localDayOf } from '../../../apps/writing-vue/src/modules/checklist/checklistCore.js'

const STEP = { improving: 1, recurring: -1, steady: 0 }

export function createDayMoods(fail, journals, history) {
  const picks = new Map()
  const changeOf = (day) => journals[day]?.facts.skillDeltas.reduce((sum, skill) => sum + STEP[skill.trend], 0)

  function automatic(day) {
    const recent = [0, 1, 2, 3, 4].map((back) => changeOf(addDays(day, -back))).filter((change) => change !== undefined)
    const total = recent.reduce((sum, change) => sum + change, 0)
    if (!total) return 'calm'
    if (total < 0) return 'focused'
    return total >= 2 * recent.length ? 'proud' : 'joyful'
  }

  function read({ from, to }) {
    const today = localDayOf(Date.now())
    const days = [today]
    for (let day = from; day <= to && day < today; day = addDays(day, 1)) days.push(day)
    const practised = new Set(history().map((item) => localDayOf(item.submittedAt)))
    const moods = {}
    for (const day of days) {
      if (picks.has(day)) moods[day] = { mood: picks.get(day), chosen: true }
      else if (day === today || journals[day] || practised.has(day)) moods[day] = { mood: automatic(day), chosen: false }
    }
    return { today, moods }
  }

  function set({ day, mood }) {
    if (day > localDayOf(Date.now())) throw fail('day_mood.rejected', '还没到这一天')
    if (mood === null) picks.delete(day)
    else if (MOOD_NAMES.includes(mood)) picks.set(day, mood)
    else throw fail('day_mood.rejected', '没有这个情绪')
    return read({ from: day, to: day })
  }

  return { read, set }
}
