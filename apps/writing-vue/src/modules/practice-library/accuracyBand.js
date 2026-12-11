// Maps a learner's average accuracy (0..1) to one of five colour bands.
// 'none' = never practised, 'done' = practised but no accuracy recorded yet.
const BANDS = [[0.85, '5'], [0.7, '4'], [0.5, '3'], [0.3, '2']]

export function accuracyBand(accuracy, attempts) {
  if (!(attempts > 0)) return 'none'
  if (!Number.isFinite(accuracy) || accuracy < 0) return 'done'
  return BANDS.find(([min]) => accuracy >= min)?.[1] ?? '1'
}
