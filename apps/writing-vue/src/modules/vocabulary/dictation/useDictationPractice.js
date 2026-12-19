// The practice engine for typed and choice modes. Walkman has its own loop (useWalkman).
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { buildAnswerCommand } from './answerOutbox.js'
import { buildChoices } from './choiceOptions.js'
import { modeSpec, resolveMode, showsMeaning } from './dictationModes.js'
import { answer, currentEntry, distinctIds, isFinished, previous, previousAnswer, queueAnswer } from './dictationQueue.js'
import { playDictationSound } from './dictationSounds.js'
import { closestDiff } from './letterDiff.js'
import { choiceAnswerText, spellingMatches } from './spellingMatch.js'

const AUTO_SUBMIT_MS = 300
const CHOICE_UNKNOWN = -1

/**
 * ctx: { round (shallowRef), baseMode() (settings mode or the round's override), commit(round), itemOf(id), library(), settings (ref),
 *        active(), player, flush(), onLoopTip(), focusInput() }
 * `hold` keeps the word that was just answered on screen (retype or choice reveal) while the round has already moved on.
 */
export function useDictationPractice(ctx) {
  const { round, commit, itemOf, settings, player } = ctx
  const typed = ref('')
  const phase = ref('prompt')
  const hold = ref(null)
  const choices = ref([])
  const picked = ref(null)
  const countdown = ref(null)
  const announce = ref({ key: '', n: 0 })
  const composing = ref(false)
  const phoneticShown = ref(false)
  const answerVisible = ref(false)
  const exampleOverride = ref(null)
  const notice = ref('')
  const timers = new Set()
  const lastOrders = new Map()
  let retryTimer = null
  let epoch = 0
  let autoTimer = null

  const entry = computed(() => currentEntry(round.value))
  const current = computed(() => itemOf(entry.value?.itemId))
  const promptMode = computed(() => resolveMode(ctx.baseMode(), current.value, round.value.pool))
  const mode = computed(() => hold.value?.mode ?? promptMode.value)
  const spec = computed(() => modeSpec(mode.value))
  const shown = computed(() => (hold.value ? itemOf(hold.value.itemId) : current.value))
  const finished = computed(() => isFinished(round.value) && !hold.value)
  const showExample = computed(() => exampleOverride.value ?? settings.value.showExample)
  const showMeaning = computed(() => showsMeaning(spec.value, settings.value))
  const showPhonetic = computed(() => settings.value.showPhonetic || phoneticShown.value)
  const previousCard = computed(() => previousCardOf(round.value, Boolean(hold.value), itemOf, settings.value))

  function later(fn, ms) {
    const timer = setTimeout(() => { timers.delete(timer); fn() }, ms)
    timers.add(timer)
    return timer
  }

  function clearTimers() {
    timers.forEach(clearTimeout)
    timers.clear()
    retryTimer = null
    countdown.value = null
  }

  function record(correct, text, selectedItemId) {
    const command = buildAnswerCommand({
      round: round.value, itemId: current.value.id, practiceMode: mode.value, correct, typed: text, selectedItemId,
      requestId: crypto.randomUUID(), answeredAt: new Date().toISOString()
    })
    commit(answer(queueAnswer(round.value, command), correct, text))
    void ctx.flush()
  }

  function feedback(correct) {
    playDictationSound(correct === true ? 'correct' : 'wrong', settings.value)
    announce.value = { key: correct === true ? 'dictation.announce-correct' : 'dictation.announce-wrong', n: announce.value.n + 1 }
    if (correct !== true && settings.value.wrongWordLoop) ctx.onLoopTip()
  }

  function poolItems() {
    return distinctIds(round.value).map(itemOf).filter(Boolean)
  }

  function enterPrompt() {
    clearTimers()
    epoch++
    hold.value = null
    typed.value = ''
    phase.value = 'prompt'
    picked.value = null
    notice.value = ''
    phoneticShown.value = false
    answerVisible.value = false
    if (spec.value.input === 'none' || !current.value) return player.stop()
    if (spec.value.input === 'choice') prepareChoices()
    if (ctx.active()) playPrompt()
  }

  function playPrompt() {
    if (!current.value || spec.value.input === 'none') return
    if (spec.value.audioOnLoad) {
      void player.play(current.value.term)
      preloadNext()
    } else startCountdown()
    ctx.focusInput()
  }

  function preloadNext() {
    const next = itemOf(round.value.queue[round.value.index + 1]?.itemId)
    player.preload(next?.term || '')
  }

  function prepareChoices() {
    const id = current.value.id
    choices.value = buildChoices(current.value, poolItems(), { fallback: ctx.library(), previous: lastOrders.get(id) })
    lastOrders.set(id, choices.value.map(option => option.itemId))
  }

  function startCountdown() {
    const { continuous, intervalSeconds } = settings.value
    if (!ctx.active() || !continuous || phase.value !== 'prompt' || !current.value) return
    clearTimers()
    let left = intervalSeconds
    countdown.value = left
    const tick = () => {
      if (!ctx.active()) return
      left -= 1
      countdown.value = left
      if (left > 0) return later(tick, 1000)
      countdown.value = null
      autoAnswer()
    }
    later(tick, 1000)
  }

  function autoAnswer() {
    if (spec.value.input === 'choice') return pick(CHOICE_UNKNOWN)
    submitTyped(true)
  }

  // ---- typed answers ----
  function settleTyped(correct, text) {
    clearTimers()
    player.stop()
    const item = current.value
    feedback(correct)
    if (correct && mode.value === 'recall' && settings.value.speakAfterCorrectRecall) void player.playOnce(item.term)
    const retype = correct !== true && settings.value.retypeOnWrong
    if (retype) beginHold(item, 'retype', text)
    record(correct, text)
    if (retype) scheduleRetryReset()
  }

  function submitTyped(allowSkip = false) {
    if (!ctx.active()) return
    if (phase.value === 'retype') return submitRetype()
    if (phase.value !== 'prompt' || !current.value) return
    const text = typed.value
    if (!text.trim()) return allowSkip ? settleTyped(null, '') : undefined
    settleTyped(spellingMatches(current.value.term, text), text)
  }

  function skip() {
    if (!ctx.active()) return
    if (phase.value === 'retype') return endHold()
    if (phase.value === 'prompt' && spec.value.input === 'type') settleTyped(null, typed.value)
  }

  function beginHold(item, kind, text) {
    hold.value = { itemId: item.id, kind, typed: text, mode: promptMode.value }
    phase.value = kind
    typed.value = ''
    answerVisible.value = true
  }

  function endHold() {
    hold.value = null
    if (!isFinished(round.value)) enterPrompt()
  }

  function scheduleRetryReset() {
    if (!ctx.active() || settings.value.keepAnswerUntilEnter) return
    const letters = (shown.value?.term || '').length
    if (retryTimer) { clearTimeout(retryTimer); timers.delete(retryTimer) }
    retryTimer = later(hideAnswer, Math.max(2000, letters * 100))
  }

  // The timer only hides the answer; whatever the learner has already typed stays.
  function hideAnswer() {
    retryTimer = null
    answerVisible.value = false
    ctx.focusInput()
  }

  function resetRetry() {
    clearTimers()
    hideAnswer()
    typed.value = ''
  }

  function submitRetype() {
    const text = typed.value
    if (!text.trim()) return answerVisible.value ? resetRetry() : revealRetry()
    if (spellingMatches(shown.value.term, text)) return endHold()
    hold.value = { ...hold.value, typed: text }
    typed.value = ''
    revealRetry()
    scheduleRetryReset()
  }

  function revealRetry() {
    answerVisible.value = true
  }

  // ---- choice answers ----
  function pick(index) {
    if (!ctx.active() || phase.value !== 'prompt' || spec.value.input !== 'choice' || !current.value) return
    const option = choices.value[index]
    if (index !== CHOICE_UNKNOWN && !option) return
    const correct = option ? option.itemId === current.value.id : null
    const answerText = option ? choiceAnswerText(option.term) : ''
    clearTimers()
    player.stop()
    const item = current.value
    feedback(correct)
    picked.value = { index, correct, revealCorrect: correct === true }
    beginHold(item, 'reveal', answerText)
    record(correct, answerText, option?.itemId)
    void revealChoice(epoch)
  }

  async function revealChoice(mine) {
    const item = shown.value
    if (!item) return endHold()
    const option = choices.value[picked.value.index]
    if (!picked.value.revealCorrect && picked.value.correct === false && option) await player.playOnce(option.term)
    if (mine !== epoch || !ctx.active()) return
    picked.value = { ...picked.value, revealCorrect: true }
    await player.playOnce(item.term)
    if (mine !== epoch || !ctx.active()) return
    later(endHold, Math.max(600, item.term.length * 300))
  }

  // ---- shortcuts ----
  function goPrevious() {
    if (phase.value !== 'prompt') return
    commit(previous(round.value))
  }

  async function replay() {
    const item = shown.value
    if (!item || !ctx.active()) return
    const prompt = phase.value === 'prompt'
    const mine = epoch
    if (prompt) clearTimers()
    const completed = await player.playOnce(item.term)
    if (completed && prompt && mine === epoch) startCountdown()
  }

  const actions = {
    previous: goPrevious,
    replay,
    toggleExample: () => { exampleOverride.value = !showExample.value },
    revealPhonetic: () => { phoneticShown.value = true },
    retryWrong: () => (phase.value === 'prompt' ? undefined : advanceOrRetry()),
    skipWrong: () => (phase.value === 'prompt' ? undefined : endHold()),
    choice1: () => pick(0), choice2: () => pick(1), choice3: () => pick(2), choice4: () => pick(3),
    choice5: () => pick(CHOICE_UNKNOWN)
  }

  function advanceOrRetry() {
    if (phase.value === 'reveal') return endHold()
    submitTyped()
  }

  function act(actionId) {
    actions[actionId]?.()
  }

  // ---- wiring ----
  watch(() => `${round.value.sessionId}:${round.value.index}:${entry.value?.itemId}:${entry.value?.copy}:${promptMode.value}`, () => {
    if (!hold.value) enterPrompt()
  }, { immediate: true, flush: 'post' })

  function queueAutoSubmit(text) {
    clearTimeout(autoTimer)
    const target = shown.value
    if (!ctx.active() || !settings.value.autoSubmitWhenCorrect || !target || spec.value.input !== 'type' || !text) return
    autoTimer = setTimeout(() => {
      if (ctx.active() && !composing.value && spellingMatches(target.term, typed.value)) submitTyped()
    }, AUTO_SUBMIT_MS)
  }

  watch(typed, (text) => {
    if (phase.value === 'retype' && answerVisible.value && text) scheduleRetryReset()
    queueAutoSubmit(text)
  })

  watch(ctx.active, (active) => {
    if (!active) {
      clearTimeout(autoTimer)
      clearTimers()
      epoch++
      player.stop()
      return
    }
    if (ctx.baseMode() === 'walkman') return
    if (phase.value === 'reveal') return void revealChoice(epoch)
    if (phase.value === 'retype') {
      if (answerVisible.value) scheduleRetryReset()
      ctx.focusInput()
    } else playPrompt()
    queueAutoSubmit(typed.value)
  }, { flush: 'post' })

  player.onFinished = startCountdown
  player.onUnavailable = () => { notice.value = 'dictation.audio-unavailable' }
  onBeforeUnmount(() => {
    clearTimeout(autoTimer)
    clearTimers()
    epoch++
    player.onFinished = null
    player.onUnavailable = null
    player.stop()
  })

  return {
    typed, phase, hold, choices, picked, countdown, announce, composing, notice, answerVisible,
    entry, current, shown, mode, spec, finished, showExample, showMeaning, showPhonetic, previousCard,
    submitTyped, skip, pick, act, replay, enterPrompt, refocus: () => ctx.focusInput()
  }
}

function previousCardOf(round, holding, itemOf, settings) {
  const last = previousAnswer(round, holding ? 2 : 1)
  const item = itemOf(last?.itemId)
  if (!item || (last.correct === true && !settings.showAnswer)) return null
  return { item, typed: last.typed, correct: last.correct, diff: last.correct === true ? null : closestDiff(item.term, last.typed) }
}
