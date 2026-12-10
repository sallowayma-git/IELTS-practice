import { t } from '../../i18n/index.js'
const SESSION_ID_PATTERN = /^[a-z0-9][a-z0-9_-]{0,127}$/i

export const WRITING_SIMULATION_TASKS = ['task1', 'task2']
export const WRITING_SIMULATION_TASK_LABELS = { task1: 'Task 1', task2: 'Task 2' }
export const WRITING_SIMULATION_STATUS = {
  get active() { return t('writing.in-progress') },
  get submitted() { return t('writing.awaiting-assessment') },
  get unanswered() { return t('writing.unanswered') },
  get reviewing() { return t('writing.assessment-in-progress') },
  get completed() { return t('writing.assessed') },
  get failed() { return t('writing.assessment-failed') },
  get interrupted() { return t('writing.assessment-interrupted') },
  get cancelled() { return t('writing.assessment-cancelled') }
}

export function writingSimulationRoute(simulationId) {
  return { name: 'WritingSimulation', params: { simulationId } }
}

export function returnToWritingSimulation(query) {
  const id = query.writingSimulation
  return typeof id === 'string' && SESSION_ID_PATTERN.test(id) ? writingSimulationRoute(id) : null
}
