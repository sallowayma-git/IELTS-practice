export default {
  id: 'history',
  title: ['历史与错题本', 'History and mistakes'],
  steps: [
    {
      id: 'history-sections',
      route: { name: 'History' },
      target: '[data-tour="history-sections"]',
      title: ['练习记录与错题本', 'Records and mistake book'],
      body: [
        '这里有两个分页：练习记录保存每一次做题，错题本把做错的题集中起来。',
        'Two tabs live here: records keep every attempt, and the mistake book gathers your wrong answers.'
      ],
      placement: 'bottom'
    },
    {
      id: 'history-widgets',
      target: '[data-tour="history-widgets"]',
      title: ['成绩看板', 'Progress widgets'],
      body: [
        '正确率与分数趋势、练习热力图、能力雷达都在这里，一眼看出最近有没有进步。右上角的齿轮可以选择显示哪些。',
        'Accuracy and band trends, the practice heatmap and the radar show your progress at a glance. Use the gear to choose which ones to show.'
      ],
      placement: 'bottom'
    },
    {
      id: 'history-toolbar',
      target: '[data-tour="history-toolbar"]',
      title: ['筛选、搜索与导出', 'Filter, search and export'],
      body: [
        '按题型切换标签，搜索或筛选日期和分数，还能多选后批量删除或导出。',
        'Switch tabs by practice type, search or filter by date and score, then select records to delete or export in bulk.'
      ],
      placement: 'bottom'
    },
    {
      id: 'history-records',
      title: ['回看某次作答', 'Review a past attempt'],
      body: [
        '做过题后，记录会按日期排列。点开任意一条，就能回到当时的答卷复盘，整套模考也可以整套回看。',
        'Once you have practised, records are grouped by day. Open one to review that attempt, and full suites can be reviewed as a set.'
      ],
      placement: 'center'
    },
    {
      id: 'history-mistake-bar',
      route: { name: 'History', query: { section: 'mistake-book' } },
      target: '[data-tour="history-mistake-bar"]',
      title: ['错题本筛选条', 'Mistake book filters'],
      body: [
        '按日期、科目、题型和错因来缩小范围，这一栏滚动时会一直停在顶部。听力填空错题有单独的视图。',
        'Narrow down by date, subject, question type and reason. The bar stays on top as you scroll, and listening fill-in mistakes have their own view.'
      ],
      placement: 'bottom'
    },
    {
      id: 'history-mistake-detail',
      title: ['错题详情', 'Mistake details'],
      body: [
        '点开一张错题卡片，会看到原题、你的答案和正确答案、来源解析。你还可以标记多个错因并写下笔记。',
        'Open a card to see the original question, your answer versus the correct one, and the source explanation. Select one or more reasons and add a note.'
      ],
      placement: 'center'
    },
    {
      id: 'history-mistake-tools',
      target: '[data-tour="history-manage-reasons"]',
      title: ['管理错因与复制结果', 'Manage reasons, copy results'],
      body: [
        '“管理错因”可以增删自己的错因分类；“复制筛选结果”会把当前这批错题整理成文本，方便发给老师或 AI 复盘。',
        'Manage reasons lets you edit your own categories, and copying filtered results exports the current mistakes as text for a tutor or AI review.'
      ],
      placement: 'bottom'
    }
  ]
}
