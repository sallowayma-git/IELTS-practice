export default {
  id: 'history',
  title: ['历史', 'History'],
  steps: [
    {
      id: 'history',
      route: { name: 'History' },
      target: '[data-tour="history-sections"]',
      title: ['每次作答都能回看', 'Every attempt is kept'],
      body: ['点开任意一条记录，就能回到当时的答卷复盘。', 'Open any record to review that attempt again.'],
      placement: 'bottom'
    },
    {
      id: 'history-mistakes',
      route: { name: 'History', query: { section: 'mistake-book' } },
      target: '[data-tour="history-mistake-bar"]',
      title: ['按错因找问题', 'Filter by reason'],
      body: ['在错题本里按错因筛选，找出反复出现的问题。', 'Filter mistakes by reason to find a recurring problem.'],
      placement: 'bottom'
    }
  ]
}
