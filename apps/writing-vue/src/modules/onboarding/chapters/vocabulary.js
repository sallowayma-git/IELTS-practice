const route = { name: 'Vocabulary' }

export default {
  id: 'vocabulary',
  title: ['生词', 'Vocabulary'],
  steps: [
    {
      id: 'vocabulary',
      route,
      target: '[data-tour="start-nav-vocabulary"]',
      title: ['存下的词会回来', 'Saved words come back'],
      body: ['阅读时加入生词本的词收在这里，到期再复习。', 'Words you save while reading land here and return when due.'],
      placement: 'bottom'
    },
    {
      id: 'vocabulary-training',
      route,
      target: '.nav-sub',
      title: ['复习和听写不一样', 'Review is not dictation'],
      body: ['复习练认词义，听写练听音拼写，是两种训练。', 'Review trains meaning; dictation trains spelling by ear.'],
      placement: 'bottom'
    }
  ]
}
