export interface CommandError {
  message?: string
  rawMessage?: string
  kind?: 'invalid_input' | 'conflict' | 'temporary' | 'outcome_unknown' | 'other'
  code?: string
  retryable?: boolean
  context?: unknown
  causeId?: string
}

export interface CommandResponse<T = unknown> {
  ok: boolean
  data?: T
  error?: CommandError
}

export function isTauriRuntime(): boolean
export function assertTauriRuntime(label?: string): void
export function invokeCommand<T = unknown>(cmd: string, args?: Record<string, unknown>): Promise<T | CommandResponse<T>>
export function invokeData<T = unknown>(cmd: string, args?: Record<string, unknown>, options?: { allowNull?: boolean }): Promise<T>
export function unwrapCommandResponse<T>(response: T | CommandResponse<T>, label?: string): T
