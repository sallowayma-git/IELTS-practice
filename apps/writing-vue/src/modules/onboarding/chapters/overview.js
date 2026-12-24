// Targets on this screen are data-tour attributes in NavBar.vue.
const route = { name: 'PracticeLibrary' }

export default {
  id: 'overview',
  title: ['总览', 'Overview'],
  steps: [
    {
      id: 'overview',
      route,
      target: '[data-tour="start-nav-overview"]',
      title: ['今天练到哪了', 'Where you stand today'],
      body: ['练习进度和今天要做的事，都汇总在这里。', 'Your progress and today’s to-dos, in one place.'],
      placement: 'bottom'
    },
    {
      id: 'overview-checklist',
      route,
      target: '[data-tour="start-nav-checklist"]',
      title: ['清单自动打勾', 'The checklist ticks itself'],
      body: ['做完一次练习，清单里对应的任务会自动完成。', 'Finish a practice and its task is ticked for you.'],
      placement: 'bottom'
    }
  ]
}
