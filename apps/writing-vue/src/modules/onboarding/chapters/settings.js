export default {
  id: 'settings',
  title: ['设置', 'Settings'],
  steps: [
    {
      id: 'settings-ai-config',
      route: { name: 'Settings' },
      target: '[data-tour="settings-ai-config"]',
      title: ['先配置 AI', 'Set up AI first'],
      body: [
        '阅读教练、AI 复盘和写作评分都要先配置 AI。在这里填入服务商和 API Key，就能用起来。',
        'The reading coach, AI review and writing evaluation all need AI configured first. Enter your provider and API key here.'
      ],
      placement: 'bottom'
    },
    {
      id: 'settings-subscription',
      route: { name: 'Settings' },
      target: '[data-tour="settings-subscription"]',
      title: ['也可以订阅登录', 'Or sign in with a subscription'],
      body: [
        '有订阅账号的话，可以直接登录，不用自己准备 API Key。',
        'If you have a subscription account, sign in here instead of using an API key.'
      ],
      placement: 'bottom'
    },
    {
      id: 'settings-prompts',
      route: { name: 'Settings' },
      target: '[data-tour="settings-prompts"]',
      title: ['提示词管理', 'Prompt manager'],
      body: [
        '想让评分或教练更符合你的习惯，可以在这里调整提示词。',
        'Tune the prompts here if you want evaluations or coaching to fit your style.'
      ],
      placement: 'bottom'
    },
    {
      id: 'settings-appearance',
      route: { name: 'Settings' },
      target: '[data-tour="settings-appearance"]',
      title: ['外观与语言', 'Appearance and language'],
      body: [
        '在这里切换主题、界面语言，还能调整导航栏的顺序。',
        'Switch theme and interface language, and reorder the navigation bar.'
      ],
      placement: 'top'
    },
    {
      id: 'settings-data',
      route: { name: 'Settings' },
      target: '[data-tour="settings-data"]',
      title: ['数据与备份', 'Data and backups'],
      body: [
        '练习记录都存在本机。建议定期备份，也可以用时光机回到之前的状态。',
        'Your records live on this device. Back up regularly, or use the time machine to roll back.'
      ],
      placement: 'top'
    }
  ]
}
