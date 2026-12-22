import type { ImportBackupReport } from '@/types/generated/domain'

export type AiWireProtocol = 'chat' | 'responses' | 'anthropic' | 'gemini'
export type AiCredentialSource =
  | { kind: 'api_key' }
  | { kind: 'subscription'; pluginId: string; accountId: string }

export interface AiProviderConfig {
  id: string
  configName: string
  provider: string
  protocol: AiWireProtocol
  credential: AiCredentialSource
  baseUrl: string
  defaultModel: string
  isDefault: boolean
  isEnabled: boolean
  hasSecret: boolean
}

export interface UpsertAiProviderConfigCommand {
  id?: string
  configName: string
  provider: string
  protocol?: AiWireProtocol
  credential?: AiCredentialSource
  baseUrl?: string
  defaultModel: string
  isEnabled?: boolean
  apiKey?: string
}

export interface AiProviderTestResult {
  provider: string
  model: string
  reachable: boolean
  authenticated: boolean
  latencyMs: number
}

export function listSettings(namespace?: string | null, keys?: string[]): Promise<{ source: 'tauri'; items: unknown[] }>
export function upsertSetting(namespace: string, key: string, value: unknown): Promise<unknown>
export function saveModelTemperatures(cmd: {
  temperature_mode?: 'precise' | 'balanced' | 'creative' | 'custom' | null
  temperature_task1?: number | null
  temperature_task2?: number | null
}): Promise<boolean>
export function setSecret(name: string, secret: string): Promise<unknown>
export function listSecretRefs(): Promise<unknown[]>
export function listAiConfigs(): Promise<AiProviderConfig[]>
export function upsertAiConfig(cmd: UpsertAiProviderConfigCommand): Promise<AiProviderConfig>
export function deleteAiConfig(id: string): Promise<unknown>
export function setDefaultAiConfig(id: string): Promise<unknown>
export function testAiProvider(configId: string): Promise<AiProviderTestResult>
export function createRestorePoint(): Promise<void>
export function createBackup(appVersion?: string | null): Promise<{ source: 'tauri'; manifest: unknown; path?: string | null }>
export function listBackups(): Promise<{ source: 'tauri'; items: Array<{ name: string; source: string; grantId: string; displayPath: string; createdAt?: string | null; modifiedAt?: string | null; sizeBytes?: number; exceedsRestoreLimit?: boolean }> }>
export interface BackupImportGrant {
  grantId: string
  displayPath: string
  expiresAt: string
}

export function pickBackupImportPath(): Promise<BackupImportGrant | null>
type RestoreReport = ImportBackupReport & { restorePlanId?: string }
type AtlasCounts = { duplicate: number; conflict: number; skipped: number }
type AtlasPreview = { atlasPlanId: string; format: string; counts: AtlasCounts & { ready: number; historyOnly: number } }
type AtlasCommit = { appended: AtlasCounts & { imported: number } }
type ImportResult<T> = Promise<{ source: 'tauri'; report: T }>
export function importBackupPath(grantId: string, dryRun?: true): ImportResult<RestoreReport | AtlasPreview>
export function importBackupPath(grantId: string, dryRun: false, atlasPlanId: string): ImportResult<AtlasCommit>
export function importBackupPath(grantId: string, dryRun: false, atlasPlanId: null, restorePlanId: string): ImportResult<RestoreReport>

export interface BackupSnapshotRef {
  path: string
  createdAt: string
}

export interface BackupStatus {
  integrity: 'ok' | 'corrupt'
  integrityDetail: string | null
  readOnly: boolean
  backupsDir: string
  mirrorDir: string | null
  /** null when no mirror is configured; false when its folder is unreadable now. */
  mirrorReachable: boolean | null
  mirrorLatest: BackupSnapshotRef | null
  latestAuto: BackupSnapshotRef | null
}

export interface StorageUsage {
  database: number
  wal: number
  attachments: number
  snapshots: number
  syncBackups: { pairings: number; decisions: number; bytes: number }
  operational: number
  free: number
  attempts: number
  history: Record<'reading' | 'writing' | 'listening' | 'vocabulary' | 'all', number>
  historyVersions: Record<keyof StorageUsage['history'], string>
  maintained: string | null
  canCompact: boolean
}

export function getStorageUsage(): Promise<StorageUsage>
export function compactStorage(): Promise<boolean>
export function cleanStorage(scope: 'wal' | 'attachments' | 'snapshots' | 'operational'): Promise<boolean>

export function getBackupStatus(): Promise<BackupStatus>
export function pickBackupMirrorDir(): Promise<BackupStatus>
export function setBackupMirrorDir(path: string | null): Promise<BackupStatus>

declare const settingsRepository: Record<string, unknown>
export default settingsRepository
