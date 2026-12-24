const route = { name: 'PracticeLibrary', query: { view: 'browse' } }

export default {
  id: 'library',
  title: ['题库', 'Question bank'],
  steps: [
    {
      id: 'library',
      route,
      target: '.nav-sub',
      title: ['三个题库', 'Three banks'],
      body: ['在阅读、写作、听力之间切换，挑一篇就能开始。', 'Switch between reading, writing and listening, pick one item and start.'],
      placement: 'bottom'
    },
    {
      id: 'library-suite',
      route,
      target: '[data-tour="library-suite"]',
      title: ['组卷练整套', 'Practise a whole paper'],
      body: ['整套连做，可选限时考试或逐篇推进的模式。', 'Build a set, then choose a timed or a passage-by-passage mode.'],
      placement: 'bottom'
    },
    {
      id: 'library-accuracy',
      route,
      target: '[data-tour="library-accuracy"]',
      title: ['圆点看正确率', 'The accuracy dot'],
      body: ['颜色代表你的平均正确率；点空心圆点可标为已做。', 'Its colour is your average accuracy. Click an empty one to mark it as done.'],
      placement: 'right'
    }
  ]
}
