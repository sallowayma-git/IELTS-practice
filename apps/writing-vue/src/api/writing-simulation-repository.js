import { invokeData } from '@/api/tauri-bridge.js'

export const listWritingSimulations = (limit, offset) =>
  invokeData('writing_simulation_list', { limit, offset })

export const startWritingSimulation = (cmd) =>
  invokeData('writing_simulation_start', { cmd })

export const getWritingSimulation = (simulationId) =>
  invokeData('writing_simulation_get', { simulationId })

export const saveWritingSimulationDraft = (cmd) =>
  invokeData('writing_simulation_save', { cmd })

export const submitWritingSimulation = (cmd) =>
  invokeData('writing_simulation_submit', { cmd })
