import { invokeCommand, unwrapCommandResponse } from '@/api/tauri-bridge.js'

// Desktop-only commands of the tablet (LAN) server. Each returns the full LanStatus.
const call = async (command, args) => unwrapCommandResponse(await invokeCommand(command, args), command)

export const getLanStatus = () => call('lan_status')
export const startLan = () => call('lan_start')
export const stopLan = () => call('lan_stop')
export const resolveLanPair = (requestId, approved) => call('lan_resolve_pair', { requestId, approved })
/** Take back control: revoke the tablet session, rotate the code, keep serving. */
export const disconnectLan = () => call('lan_disconnect')
