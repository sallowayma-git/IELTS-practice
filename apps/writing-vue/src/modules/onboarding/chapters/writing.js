export default {
  id: 'writing',
  title: ['写作', 'Writing'],
  steps: [
    {
      id: 'writing',
      route: { name: 'Compose' },
      target: '[data-tour="writing-submit"]',
      title: ['提交 AI 评分', 'Submit for AI scoring'],
      body: ['AI 按四项标准打分，并在你的句子上批注。', 'AI scores the four criteria and annotates your sentences.'],
      placement: 'top'
    },
    {
      id: 'writing-coach',
      title: ['追问写作教练', 'Ask the writing coach'],
      body: ['在结果页向写作教练提问，弄清该怎么改。', 'On the result page, ask the coach how to improve your essay.']
    }
  ]
}
