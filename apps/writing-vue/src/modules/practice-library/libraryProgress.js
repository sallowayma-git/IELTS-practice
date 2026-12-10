const isNum = value => typeof value === 'number' && Number.isFinite(value)

// Attempt-weighted mean of two optional averages; a side with no value is ignored.
function weightedMean(a, aWeight, b, bWeight) {
  const aOk = isNum(a) && aWeight > 0
  const bOk = isNum(b) && bWeight > 0
  if (aOk && bOk) return (a * aWeight + b * bWeight) / (aWeight + bWeight)
  if (aOk) return a
  if (bOk) return b
  return null
}

// Merge a local progress row with its online (Jiufen) twin; other fields come from local.
export function mergeLibraryProgress(local, online) {
  const localCount = local?.attemptCount ?? 0
  const onlineCount = online?.attemptCount ?? 0
  const timedCount = (local?.timedAttemptCount ?? 0) + (online?.timedAttemptCount ?? 0)
  const totalDurationMs = (local?.totalDurationMs ?? 0) + (online?.totalDurationMs ?? 0)
  return {
    ...local,
    attemptCount: localCount + onlineCount,
    averageDurationMs: timedCount > 0
      ? totalDurationMs / timedCount
      : weightedMean(local?.averageDurationMs, localCount, online?.averageDurationMs, onlineCount),
    averageAccuracy: weightedMean(local?.averageAccuracy, localCount, online?.averageAccuracy, onlineCount)
  }
}
