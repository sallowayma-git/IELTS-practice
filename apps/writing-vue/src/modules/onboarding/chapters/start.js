// Chapter 1: the app shell. Targets are data-tour attributes in NavBar.vue.
import { APP_NAME } from '../../../config/branding.js'

const route = { name: 'PracticeLibrary' }

export default {
  id: 'start',
  title: ['入门', 'Basics'],
  steps: [
    {
      id: 'start-welcome',
      mood: 'excited',
      placement: 'center',
      title: [`欢迎来到 ${APP_NAME}`, `Welcome to ${APP_NAME}`],
      body: [
        '这是一本会陪你练、陪你复盘的雅思练习本。接下来用几分钟带你逛一遍所有功能；随时可以按 Esc 跳过，之后在 设置 → 通用 里重新打开。',
        'A practice notebook that coaches you and helps you review. This short tour covers every feature. Press Esc to skip any time, and reopen it later from Settings → General.'
      ]
    },
    {
      id: 'start-nav',
      route,
      target: '[data-tour="start-nav"]',
      title: ['顶部导航', 'The top bar'],
      body: [
        '所有功能都从这里进入。在 设置 里可以调整顺序，或隐藏用不到的入口，所以你的导航栏可能和接下来看到的略有不同。',
        'Every feature starts here. Settings lets you reorder or hide entries, so your bar may differ slightly from what follows.'
      ],
      placement: 'bottom'
    },
    {
      id: 'start-nav-overview',
      route,
      target: '[data-tour="start-nav-overview"]',
      title: ['总览', 'Overview'],
      body: ['你的练习仪表盘：练习量、正确率、成绩走势，还有今天的状态。', 'Your dashboard: practice volume, accuracy, score trends and how you are doing today.'],
      placement: 'bottom'
    },
    {
      id: 'start-nav-checklist',
      route,
      target: '[data-tour="start-nav-checklist"]',
      title: ['清单', 'Checklist'],
      body: [
        '把要做的事放进清单，每天也会有几条针对性建议。完成对应练习会自动打勾；右键任务可以改日期、优先级，或开始专注计时。',
        'Keep what you plan to do here; a few focused suggestions arrive each day. Finishing the matching practice ticks a task off. Right-click one to change its date or priority, or to start a focus timer.'
      ],
      placement: 'bottom'
    },
    {
      id: 'start-nav-browse',
      route,
      target: '[data-tour="start-nav-browse"]',
      title: ['题库', 'Question bank'],
      body: ['阅读、写作、听力三个题库都在这里，选一篇开始练习，或组一套完整的阅读套题。', 'The reading, writing and listening banks live here. Pick a passage, or build a full reading set.'],
      placement: 'bottom'
    },
    {
      id: 'start-nav-notebook',
      route,
      target: '[data-tour="start-nav-notebook"]',
      title: ['札记', 'Notebook'],
      body: ['练习之后，每天的发现和每周的复盘会写在这里。', 'After practice, daily findings and weekly reviews are written up here.'],
      placement: 'bottom'
    },
    {
      id: 'start-nav-vocabulary',
      route,
      target: '[data-tour="start-nav-vocabulary"]',
      title: ['生词', 'Vocabulary'],
      body: ['复习生词、听写拼写、管理词表。', 'Review words, practise dictation and manage word lists.'],
      placement: 'bottom'
    },
    {
      id: 'start-nav-history',
      route,
      target: '[data-tour="start-nav-history"]',
      title: ['历史', 'History'],
      body: ['所有练习记录、成绩走势和错题本。', 'Every practice record, score trends and the mistake book.'],
      placement: 'bottom'
    },
    {
      id: 'start-nav-more',
      route,
      target: '[data-tour="start-nav-more"]',
      title: ['更多', 'More'],
      body: ['全屏时钟、倒计时、阅读背诵、口语题库等辅助工具。', 'Helpers such as a full-screen clock, a countdown, reading memorisation and the speaking library.'],
      placement: 'bottom'
    },
    {
      id: 'start-nav-settings',
      route,
      target: '[data-tour="start-nav-settings"]',
      title: ['设置', 'Settings'],
      body: ['配置 AI、外观、数据备份和更新。评测与教练功能需要先在这里配置 AI。', 'Set up AI, appearance, backups and updates. Evaluation and coaching need AI configured here first.'],
      placement: 'bottom'
    }
  ]
}
