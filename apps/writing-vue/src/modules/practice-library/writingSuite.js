import { formatUiError, t } from '../../i18n/index.js'
import { listWritingTopics } from '../../api/topics-repository.js'
import { startWritingSimulation } from '../../api/writing-simulation-repository.js'
import { WRITING_SIMULATION_TASKS, WRITING_SIMULATION_TASK_LABELS } from '../writing/writingSimulationRoutes.js'

export const WRITING_SUITE_PARTS = WRITING_SIMULATION_TASKS.map(task => WRITING_SIMULATION_TASK_LABELS[task])
export const writingSuitePart = topic => WRITING_SIMULATION_TASK_LABELS[topic.type]

const DRAW_ATTEMPTS = 3

// One row per page makes the page number match a uniformly drawn row.
async function drawOnce(type) {
  const first = await listWritingTopics({ type }, { page: 1, limit: 1 })
  if (!first.total) throw new Error(t('writing.suite-no-topics', { p0: WRITING_SIMULATION_TASK_LABELS[type] }))
  const page = Math.floor(Math.random() * first.total) + 1
  const match = page === 1 ? first : await listWritingTopics({ type }, { page, limit: 1 })
  const topic = match.data[0]
  return match.total === first.total && topic?.type === type ? topic : null
}

async function drawTopic(type) {
  for (let attempt = 0; attempt < DRAW_ATTEMPTS; attempt += 1) {
    const topic = await drawOnce(type)
    if (topic) return topic
  }
  throw new Error(t('writing.the-question-bank-changed-try-drawing-again'))
}

/** Starts a simulation from the picked Task 1 and Task 2, or draws both. Retries of one pair share a request id. */
export function createWritingSimulationStart() {
  let request
  return async picks => {
    const pair = picks.length ? picks : await Promise.all(WRITING_SIMULATION_TASKS.map(drawTopic))
    const [task1TopicId, task2TopicId] = pair.map(topic => topic.id)
    if (request?.task1TopicId !== task1TopicId || request.task2TopicId !== task2TopicId) {
      request = { requestId: crypto.randomUUID(), task1TopicId, task2TopicId }
    }
    try {
      return await startWritingSimulation(request)
    } catch (failure) {
      throw new Error(formatUiError(failure, 'writing.could-not-start-the-simulation-try-again'))
    }
  }
}
