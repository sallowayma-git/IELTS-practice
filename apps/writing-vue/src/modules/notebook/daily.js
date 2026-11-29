import { formatSkillKey } from '../learner/labels.js'
import { listeningKindLabel } from '../practice-listening/listeningTags.js'

const subjects = { reading: '阅读', listening: '听力', writing: '写作' }
const unit = { reading: '次阅读练习', listening: '次听力练习', writing: '篇作文' }
const number = new Intl.NumberFormat('zh-CN', { maximumFractionDigits: 2 })
const criteria = {
  taskResponse: '下次动笔前，先写一句直接回答题目的主张。',
  coherence: '回看一个正文段，试着让主题句和例子都指向同一个论点。',
  lexical: '回看一个正文段，把重复又笼统的词换成更具体的表达。',
  grammar: '挑一个最长的句子，先看看主语和谓语是否清楚。'
}

export function dailyReviewOf(facts) {
  const review = facts?.dailyReview
  return review?.version === 1 && Array.isArray(review.findings) ? review : null
}

export function dailySubject(finding) {
  return subjects[finding.activity]
}

export function dailyCount(finding) {
  return `${finding.count} ${unit[finding.activity]}`
}

export function dailyTitle(finding) {
  if (!finding) return '当天还没有练习记录'
  if (finding.route === 'repeat') return finding.recovered ? '这次答对了上次错的题' : '又练了一次，看看这次的结果'
  if (finding.route === 'today') return `看看当天的两次${dailySubject(finding)}练习`
  if (finding.route === 'previous') return `和上一次${dailySubject(finding)}对照`
  if (finding.route === 'structure') return `看看这一天的${dailySubject(finding)}分布`
  return `这一天完成了 ${dailyCount(finding)}`
}

function shortDate(day) {
  const [month, date] = day.split('-').slice(1).map(Number)
  return `${month} 月 ${date} 日`
}

export function dailyResultText(result) {
  if (result.kind === 'band') return `Band ${number.format(result.value)}`
  if (result.kind === 'volume') return `${result.value} 次`
  const score = result.total > 0 ? `${number.format(result.correct)} / ${number.format(result.total)}` : '无已判分作答'
  return result.unanswered > 0 ? `${score} · ${result.unanswered} 题未答` : score
}

export function dailyFindingText(finding) {
  if (finding.recovered > 0) return `上次答错的题，这次答对了 ${finding.recovered} 道。`
  const [first, second] = finding.points
  if (finding.route === 'structure') {
    if (first?.result.kind === 'volume') return '这一天换了几种阅读材料，看看练习落在哪些部分。'
    return finding.focusLabel ? `把这次${finding.focusLabel}分开看，回顾每一部分。` : `这一天完成了 ${dailyCount(finding)}。`
  }
  if (second) {
    const sameDay = first.day === second.day
    const when = sameDay ? '同一天里' : `和 ${shortDate(first.day)} 相比`
    const subject = finding.focusLabel || dailySubject(finding)
    if (first.result.kind === 'band' && Math.abs(first.result.value - second.result.value) < 0.5) {
      return `${when}，两篇 ${subject} 的评分接近。`
    }
    return `${when}，两次${subject}的结果放在这里，方便你回看。`
  }
  if (!first && finding.activity === 'writing') return '这篇作文已经提交，暂时没有可以回看的评分。'
  const focus = finding.focusLabel ? `（${finding.focusLabel}）` : ''
  const result = first ? `，${dailyResultText(first.result)}` : ''
  return `这一天完成了 ${dailyCount(finding)}${focus}${result}。`
}

export function dailyChart(finding) {
  if (finding.points.length < 2 || finding.route === 'record') return null
  const kind = finding.points[0].result.kind
  const structure = finding.route === 'structure'
  const maximum = kind === 'volume' ? Math.max(1, ...finding.points.map(point => point.result.value)) : 9
  const sameDay = finding.points.every(point => point.day === finding.points[0].day)
  return {
    kind,
    label: kind === 'questions' ? '已判分作答中的得分与未答题数' : kind === 'band' ? '两篇作文的评分' : '各部分练习次数',
    rows: finding.points.map((point, index) => ({
      label: structure ? point.label : sameDay ? (index === 0 ? '较早一次' : '较晚一次') : shortDate(point.day),
      title: structure ? '' : point.label,
      text: dailyResultText(point.result),
      share: kind === 'questions'
        ? (point.result.total > 0 ? point.result.correct / point.result.total : 0)
        : point.result.value / maximum
    }))
  }
}

export function dailyNextStep(finding) {
  if (finding.nextStep?.kind === 'writingCriterion') return criteria[finding.nextStep.value] || ''
  if (finding.nextStep?.kind === 'questionType') {
    const kind = finding.nextStep.value
    const label = finding.activity === 'listening'
      ? listeningKindLabel(kind)
      : formatSkillKey(`reading.${kind}`).split('·').at(-1)?.trim()
    return label ? `下次可以先回看「${label}」，找出两道题各自的判断依据。` : ''
  }
  return ''
}
