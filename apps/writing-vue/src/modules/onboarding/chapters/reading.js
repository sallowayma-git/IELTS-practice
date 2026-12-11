export default {
  id: 'reading',
  title: ['阅读练习', 'Reading practice'],
  steps: [
    {
      id: 'reading-layout',
      title: ['左边读文章，右边做题', 'Passage left, questions right'],
      body: ['文章和题目并排显示，中间的分隔条可以左右拖动，调到你顺手的比例。', 'Passage and questions sit side by side. Drag the divider in the middle to resize them.'],
      placement: 'center'
    },
    {
      id: 'reading-select',
      title: ['选中文字，工具条就出现', 'Select text for the toolbar'],
      body: ['在文章里选中一段文字，会弹出 Note、Highlight 等按钮；选中单词时有「查词」，选中整句时有「句子解析」。', 'Select text in the passage to get Note and Highlight; single words add Look up, whole sentences add Sentence analysis.'],
      placement: 'center'
    },
    {
      id: 'reading-notes',
      title: ['笔记都收在 Notes 里', 'Your notes live in Notes'],
      body: ['顶部的 Notes 按钮打开笔记抽屉，点任意一条就能跳回原文位置。', 'The Notes button at the top opens a drawer; click any entry to jump back to its spot.'],
      placement: 'center'
    },
    {
      id: 'reading-timer-nav',
      title: ['计时器与题号导航', 'Timer and question navigator'],
      body: ['顶部计时器点一下可开始或暂停。底部题号栏能快速跳题，把拿不准的题标上小旗子，回头再检查。', 'Click the top timer to start or pause. The bottom navigator jumps between questions; flag the unsure ones to revisit.'],
      placement: 'center'
    },
    {
      id: 'reading-review',
      title: ['交卷后看复盘', 'Review after submitting'],
      body: ['交卷后能对照每题的答案和官方解析，还有 AI 复盘帮你找错因。', 'After submitting you get answers, official explanations, and an AI review of why you slipped.'],
      placement: 'center'
    },
    {
      id: 'reading-coach',
      title: ['AI 阅读教练', 'AI reading coach'],
      body: ['打开 AI 教练，选中的原文或题目会自动带进来；没选内容时是「给我提示 / 复盘错题 / 推荐同类题」，选中后换成「解释选中 / 定位证据 / 同义替换」。', 'Open the coach and your selection is captured automatically. Chips switch between hint/review/similar and explain/evidence/paraphrase; you can also type freely.'],
      placement: 'center'
    },
    {
      id: 'reading-sentence-analysis',
      title: ['句子解析：看清长难句', 'Sentence analysis for long sentences'],
      body: ['选中一整句点「句子解析」，会画出句子的结构图，主干和修饰一目了然。', 'Select a full sentence and choose Sentence analysis to see its structure diagram.'],
      placement: 'center'
    },
    {
      id: 'reading-suite',
      title: ['套题：切换文章与整套复盘', 'Suites: switch passages, review all'],
      body: ['做整套题时，右下角的箭头可以切换上一篇、下一篇文章。全部完成后还能做整套 AI 复盘。', 'In a suite, arrows at bottom-right switch passages. When done, run an AI review for the whole suite.'],
      placement: 'center'
    }
  ]
}
