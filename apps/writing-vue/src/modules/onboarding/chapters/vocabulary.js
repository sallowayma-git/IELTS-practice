export default {
  id: 'vocabulary',
  title: ['生词', 'Vocabulary'],
  steps: [
    {
      id: 'vocabulary-intro',
      route: { name: 'Vocabulary' },
      title: ['你的生词本', 'Your vocabulary book'],
      body: [
        '核心词表和你在阅读里查词收藏的单词，都集中在这里。每天按计划复习，比一次背很多更有效。',
        'The core word list and words you saved while reading live here. A little review every day beats cramming.'
      ],
      placement: 'center'
    },
    {
      id: 'vocabulary-modes',
      route: { name: 'Vocabulary' },
      target: '[data-tour="vocabulary-modes"]',
      title: ['复习与听写', 'Review and dictation'],
      body: [
        '「复习」按记忆曲线安排到期单词，「听写」听发音拼写单词，练拼写和听力。',
        'Review schedules due words; dictation has you spell what you hear, training spelling and listening.'
      ],
      placement: 'bottom'
    },
    {
      id: 'vocabulary-words',
      route: { name: 'Vocabulary' },
      target: '[data-tour="nav-sub-words"]',
      title: ['查看词表', 'Word lists'],
      body: [
        '在「查看词表」里按听力、听写、阅读或其他词表浏览单词，每个词都能看到记忆曲线、下次复习时间和忘记次数。',
        'Open Word lists to browse by listening, dictation, reading or any other list, with each word\'s memory curve, next review and lapses.'
      ],
      placement: 'bottom'
    },
    {
      id: 'vocabulary-settings',
      route: { name: 'Vocabulary' },
      target: '[data-tour="vocabulary-settings"]',
      title: ['词表与学习设置', 'Lists and settings'],
      body: [
        '在设置里可以切换词表、导入词表、导出进度，还能调整每天的新词量和快捷键。',
        'Switch lists, import words, export progress, and tune daily limits and shortcuts here.'
      ],
      placement: 'bottom'
    },
    {
      id: 'vocabulary-sources',
      route: { name: 'Vocabulary' },
      title: ['阅读里存下的词', 'Words from your reading'],
      body: [
        '在阅读时查词并收藏，单词会自动进入这里，还能回看它出现的原文句子。',
        'Words you look up and save while reading land here, with the original sentences to look back on.'
      ],
      placement: 'center'
    }
  ]
}
