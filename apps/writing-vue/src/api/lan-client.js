import { invokeCommand, unwrapCommandResponse } from '@/api/tauri-bridge.js'

// Desktop-only commands of the tablet (LAN) server. No arguments; each answers
// with the full LanStatus: { running, port, pairingCode, addresses, device }.
const call = async (command) => unwrapCommandResponse(await invokeCommand(command), command)

export const getLanStatus = () => call('lan_status')
export const startLan = () => call('lan_start')
export const stopLan = () => call('lan_stop')
/** Take back control: revoke the tablet session, rotate the code, keep serving. */
export const disconnectLan = () => call('lan_disconnect')
