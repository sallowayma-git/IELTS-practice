export default {
  id: 'library',
  title: ['题库', 'Question bank'],
  steps: [
    {
      id: 'library-tabs',
      route: { name: 'PracticeLibrary', query: { view: 'browse' } },
      target: '.nav-sub',
      title: ['阅读、写作、听力，一键切换', 'Reading, writing, listening'],
      body: [
        '点「题库」后，下面这一行小标签可以在阅读、写作、听力三个题库间切换。',
        'The row under “Question bank” switches between the reading, writing and listening banks.'
      ],
      placement: 'bottom'
    },
    {
      id: 'library-search',
      route: { name: 'PracticeLibrary', query: { view: 'browse' } },
      target: '[data-tour="library-search"]',
      title: ['搜索和筛选', 'Search and filter'],
      body: [
        '可以搜标题、题干，甚至原文里的句子，再按频次、热门、排序缩小范围。',
        'Search titles, question prompts or passage text, then narrow down by frequency, trending or sort order.'
      ],
      placement: 'bottom'
    },
    {
      id: 'library-accuracy',
      route: { name: 'PracticeLibrary', query: { view: 'browse' } },
      target: '[data-tour="library-accuracy"]',
      title: ['卡片上的小圆点', 'The dot on each card'],
      body: [
        '点击空心圆点即可标为已做，圆点会变绿。交卷后，圆点颜色会显示你的平均正确率。',
        'Click a hollow dot to mark it as done and turn it green. After submission, the colour shows your average accuracy.'
      ],
      placement: 'right'
    },
    {
      id: 'library-favorite',
      route: { name: 'PracticeLibrary', query: { view: 'browse' } },
      target: '[data-tour="library-favorite"]',
      title: ['收藏喜欢的题', 'Favourite a passage'],
      body: [
        '点星星就能收藏，之后用「只看收藏」快速找回来。',
        'Tap the star to favourite a passage, then use “Favourites only” to find it again fast.'
      ],
      placement: 'left'
    },
    {
      id: 'library-suite',
      route: { name: 'PracticeLibrary', query: { view: 'browse' } },
      target: '[data-tour="library-suite"]',
      title: ['单篇练习，或者组一套卷', 'One passage, or a full set'],
      body: [
        '卡片上的「开始练习」做单篇；想练整套就点「组卷」，三篇一起做。',
        '“Start practice” on a card opens one passage. “Build a set” puts three passages together as a full test.'
      ],
      placement: 'bottom'
    },
    {
      id: 'library-modes',
      route: { name: 'PracticeLibrary', query: { view: 'browse' } },
      title: ['组卷时的三种模式', 'Three set modes'],
      body: [
        '模拟模式 60 分钟、可自由切篇、整套交卷；经典模式正计时、逐篇提交并自动继续；驻足模式提交后先回顾，再手动继续。',
        'Exam mode: 60 minutes, switch freely, submit once. Classic: count-up timer, submit each passage, auto-continue. Review: look back after each submission, then continue manually.'
      ],
      placement: 'center'
    },
    {
      id: 'library-writing',
      route: { name: 'TopicManage' },
      target: '[data-tour="library-topic-actions"]',
      title: ['写作题库', 'Writing bank'],
      body: [
        '这里可以新建题目、批量导入，也能用上方搜索和类型筛选找题，再点「开始写作」。',
        'Create a question, bulk-import many, or search and filter, then hit “Start writing”.'
      ],
      placement: 'bottom'
    },
    {
      id: 'library-listening',
      route: { name: 'ListeningLibrary' },
      target: '[data-tour="library-listening-header"]',
      title: ['听力题库', 'Listening library'],
      body: [
        '听力套题按来源、Part、场景和频次筛选，同样支持收藏和手动标记已完成。',
        'Filter listening sets by source, part, scenario and frequency. Favourites and “done” marks work here too.'
      ],
      placement: 'bottom'
    }
  ]
}
