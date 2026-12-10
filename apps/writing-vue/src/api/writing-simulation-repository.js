import { invokeCommand, unwrapCommandResponse } from '@/api/tauri-bridge.js'

async function simulationCommand(command, args) {
  return unwrapCommandResponse(await invokeCommand(command, args), command)
}

export const listWritingSimulations = (limit, offset) =>
  simulationCommand('writing_simulation_list', { limit, offset })

export const startWritingSimulation = (cmd) =>
  simulationCommand('writing_simulation_start', { cmd })

export const getWritingSimulation = (simulationId) =>
  simulationCommand('writing_simulation_get', { simulationId })

export const saveWritingSimulationDraft = (cmd) =>
  simulationCommand('writing_simulation_save', { cmd })

export const submitWritingSimulation = (cmd) =>
  simulationCommand('writing_simulation_submit', { cmd })
