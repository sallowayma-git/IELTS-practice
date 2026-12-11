export default {
  id: 'notebook',
  title: ['札记', 'Notebook'],
  steps: [
    {
      id: 'notebook-intro',
      route: { name: 'Notebook' },
      title: ['札记：你的学习手账', 'Notebook: your study diary'],
      body: [
        '练完题之后，我会把当天的发现和每周的变化整理在这里。',
        'After you practise, I tidy up what I noticed each day and each week here.'
      ],
      placement: 'center'
    },
    {
      id: 'notebook-tidy',
      route: { name: 'Notebook' },
      target: '[data-tour="notebook-tidy"]',
      title: ['生成今天的札记', "Write today's entry"],
      body: [
        '刚练完想马上看总结？点这里，我现在就帮你整理。',
        'Just finished a session? Tap here and I will write it up right away.'
      ],
      placement: 'bottom'
    },
    {
      id: 'notebook-weekly',
      route: { name: 'Notebook' },
      target: '[data-tour="notebook-weekly"]',
      title: ['每周回顾', 'Weekly review'],
      body: [
        '每张卡片是一周的小结，点开能看到分数走势、每天练了多少、各题型的情况。',
        'Each card is one week. Open it for your band trend, daily activity and question-type breakdown.'
      ],
      placement: 'bottom'
    },
    {
      id: 'notebook-daily',
      route: { name: 'Notebook' },
      target: '[data-tour="notebook-daily"]',
      title: ['每日札记', 'Daily entries'],
      body: [
        '每天一张，记录当天最值得注意的一个发现和明天的练习建议。',
        'One card a day, with the main thing I noticed and what to practise next.'
      ],
      placement: 'top'
    },
    {
      id: 'notebook-memory',
      route: { name: 'Notebook' },
      target: '[data-tour="notebook-memory"]',
      title: ['我记得你的什么', 'What I remember about you'],
      body: [
        '这里是你的学习偏好和教练记住的内容，讲解时会参考它们。记错了可以随时修正或忘掉。',
        'Your preferences and what the coach remembers live here. If something is wrong, correct or forget it any time.'
      ],
      placement: 'top'
    }
  ]
}
