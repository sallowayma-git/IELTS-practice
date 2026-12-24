import { APP_NAME } from '../../../config/branding.js'

export default {
  id: 'start',
  title: ['入门', 'Basics'],
  steps: [
    {
      id: 'start-welcome',
      title: [`欢迎来到 ${APP_NAME}`, `Welcome to ${APP_NAME}`],
      body: [
        '约两分钟，逐个界面认识一遍。任一章节都能跳过，可在 设置 → 通用 重新打开。',
        'About two minutes, one screen at a time. Skip any chapter, and reopen this from Settings → General.'
      ]
    }
  ]
}
