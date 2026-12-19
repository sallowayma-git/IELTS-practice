import repository, {
  clearHistory, deleteHistoryAttempts, exportHistory, getHistoryDetail,
  getQuestionHistoryStatistics, getWritingHistoryStatistics, historyRepository,
  isTauriRuntime, issueClearHistoryToken, listHistory, listHistoryActivityDays,
  listHistoryAll, mapHistoryDetailToSubmission
} from '../../../apps/writing-vue/src/api/history-repository.js'

// A type-only consumer. No commands are executed by this fixture.
export async function historyContract(version: string) {
  const runtime: boolean = isTauriRuntime()
  const page = await listHistory({ activity: 'reading', canonicalAttempts: true })
  const all = await listHistoryAll({}, { maxItems: 10 })
  const { detail } = await getHistoryDetail(page.items[0].id)
  const submission = mapHistoryDetailToSubmission(detail)
  const attempt: string | undefined = submission?.attemptId
  const scoreInfo: { correct: number; totalQuestions: number; percentage: number } | undefined = submission?.scoreInfo
  const days: number[] = (await listHistoryActivityDays({ startDay: null })).map(day => day.count)
  const labels: string[] = (await getQuestionHistoryStatistics()).map(row => row.label)
  const count: number = (await getWritingHistoryStatistics('monthly')).statistics.count
  const report = (await exportHistory('csv', {}, { persist: true })).result
  const csv: string = report.body
  const snapshot: string | null | undefined = all.snapshotVersion
  const complete: boolean = !all.truncated && !report.truncated && report.total === report.recordCount
  const removed: number = await deleteHistoryAttempts(all.items.map(item => item.id))
  const token: string = (await issueClearHistoryToken(null, version)).token
  const cleared: number = await clearHistory(null, count, version)
  // @ts-expect-error A clear must carry the count and version shown in the dialog.
  await historyRepository.clearHistory('writing')
  return { runtime, attempt, scoreInfo, days, labels, csv, removed, token, cleared, repository, snapshot, complete }
}
