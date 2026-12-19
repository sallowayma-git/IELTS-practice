import type {
  Activity, AttemptMode, AttemptStatus, ExportHistoryResult, HistoryDetailResponse,
  HistoryExportFormat, ScoreScale, WritingScoreV4, WritingTaskType
} from '@/types/generated/domain'

export interface HistoryQuery {
  canonicalAttempts?: boolean
  activity?: Activity | null
  limit?: number
  offset?: number
  search?: string | null
  startDate?: string | null
  endDate?: string | null
  minScore?: number | null
  maxScore?: number | null
  scoreScale?: ScoreScale | null
  score_scale?: ScoreScale | null
  taskType?: WritingTaskType | null
  task_type?: WritingTaskType | null
}

/** The only history shape exposed to Vue consumers: camelCase and display-ready. */
export interface HistoryViewModel {
  id: string
  activity: Activity
  title: string
  status: AttemptStatus | string
  mode: AttemptMode | string
  submittedAt: string | null
  durationMs: number
  duration: number
  scoreValue: number | null
  scoreEstimate?: boolean
  scoreScale: ScoreScale | string | null
  scoreLabel: string
  scoreDisplay: string
  assetId: string | null
  sessionId: string | null
  suiteId: string | null
  suiteProgress?: number
  questionCount?: number
  correctCount?: number | null
  metadata: {
    activity: Activity
    assetId?: string
    sessionId?: string
    suiteSessionId?: string
  }
  source: 'tauri'
  examId?: string | null
  accuracy?: number
  taskType: 'reading' | WritingTaskType | null
}

export interface HistoryPage {
  source: 'tauri'
  items: HistoryViewModel[]
  total: number
  limit: number
  offset: number
  nextCursor: string | null
  snapshotVersion?: string | null
}

type CriterionScores = Omit<WritingScoreV4, 'overall'>
export interface WritingHistoryStatistics {
  count: number
  latest?: { taskType: WritingTaskType; submittedAt: string; score: CriterionScores }
  average?: CriterionScores
}

export interface ReadingHistorySubmission {
  sessionId: string
  attemptId: string
  assetId: string | null
  examId: string | null
  activity: 'reading'
  status: AttemptStatus
  answers: Record<string, unknown>
  answerComparison: Record<string, {
    questionId: string
    userAnswer: unknown
    correctAnswer: null
    isCorrect: boolean | null
    weight: number
    matchMode: 'single'
    questionKind: string | null
  }>
  markedQuestions: string[]
  score: number | null
  correctCount: number
  questionCount: number
  percentage: number
  scoreInfo: { correct: number; total: number; accuracy: number | null; percentage: number }
  durationMs: number
  duration: number
  submittedAt: string | null
  title: string | null
  highlights: Array<{
    id: string
    scope: string
    text: string
    kind: string
    questionId: string | null
    startOffset: number | null
    endOffset: number | null
    before: string
    after: string
    occurrence: number
    createdAt: string | null
    noteText: string | null
  }>
  analysisSignals: HistoryDetailResponse['analysisSignals']
  singleAttemptAnalysis: HistoryDetailResponse['singleAttemptAnalysis']
  source: 'tauri-history'
}

export function listHistory(query?: HistoryQuery): Promise<HistoryPage>
export function listHistoryAll(query?: HistoryQuery, options?: { maxItems?: number }): Promise<HistoryPage & { truncated: boolean }>
export function listHistoryActivityDays(bounds?: { startDay?: string | null; endDay?: string | null }): Promise<Array<{ day: string; activity: Activity; count: number }>>
export function getHistoryDetail(attemptId: string): Promise<{ source: 'tauri'; detail: HistoryDetailResponse }>
export function getQuestionHistoryStatistics(): Promise<Array<{ activity: 'reading' | 'listening'; kind: string; label: string; correct: number; wrong: number }>>
export function getWritingHistoryStatistics(range?: 'all' | 'monthly' | 'task1' | 'task2'): Promise<{ source: 'tauri'; statistics: WritingHistoryStatistics }>
export function exportHistory(format?: HistoryExportFormat, query?: HistoryQuery, options?: { persist?: boolean }): Promise<{ source: 'tauri'; result: ExportHistoryResult }>
export function deleteHistoryAttempts(attemptIds: string[]): Promise<number>
export function issueClearHistoryToken(activity: Activity | null, expectedVersion: string): Promise<{ token: string; expiresAt: string; clearableCount: number }>
export function clearHistory(activity: Activity | null, expectedCount: number, expectedVersion: string): Promise<number>
export function mapHistoryDetailToSubmission(detail: HistoryDetailResponse | null | undefined): ReadingHistorySubmission | null
export function isTauriRuntime(): boolean

export const historyRepository: {
  listHistory: typeof listHistory
  listHistoryAll: typeof listHistoryAll
  getHistoryDetail: typeof getHistoryDetail
  getWritingHistoryStatistics: typeof getWritingHistoryStatistics
  exportHistory: typeof exportHistory
  deleteHistoryAttempts: typeof deleteHistoryAttempts
  clearHistory: typeof clearHistory
  mapHistoryDetailToSubmission: typeof mapHistoryDetailToSubmission
  isTauriRuntime: typeof isTauriRuntime
}
export default historyRepository
