const route = { name: 'Settings' }

export default {
  id: 'settings',
  title: ['设置', 'Settings'],
  steps: [
    {
      id: 'settings',
      route,
      target: '[data-tour="settings-ai-config"]',
      title: ['先配置 AI', 'Set up AI first'],
      body: ['AI 评分和教练功能，需要先在这里配置 AI 服务。', 'AI scoring and coaching need an AI service configured here.'],
      placement: 'bottom'
    },
    {
      id: 'settings-data',
      route,
      target: '[data-tour="settings-data"]',
      title: ['记得备份', 'Keep a backup'],
      body: ['练习记录保存在这台电脑上，请定期备份。', 'Your records stay on this computer. Back them up regularly.'],
      placement: 'top'
    }
  ]
}
