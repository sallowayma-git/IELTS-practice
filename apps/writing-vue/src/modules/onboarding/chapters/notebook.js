const route = { name: 'Notebook' }

export default {
  id: 'notebook',
  title: ['札记', 'Notebook'],
  steps: [
    {
      id: 'notebook',
      route,
      target: '[data-tour="notebook-daily"]',
      title: ['练完有札记', 'Written up after practice'],
      body: ['每天记下当天的发现，每周做一次回顾。', 'A daily finding and a weekly review of your practice.'],
      placement: 'top'
    },
    {
      id: 'notebook-memory',
      route,
      target: '[data-tour="notebook-memory"]',
      title: ['教练记得什么', 'What the coach remembers'],
      body: ['这里是教练记住的你，记错了可以修正或忘掉。', 'See what it remembers about you, and correct or forget it.'],
      placement: 'top'
    }
  ]
}
