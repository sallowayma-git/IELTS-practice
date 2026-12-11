export default {
  id: 'listening',
  title: ['听力', 'Listening'],
  steps: [
    {
      id: 'listening-audio',
      title: ['顶部的音频条', 'The audio bar'],
      body: [
        '打开一套听力后，顶部是播放、进度和音量。真考只播一遍，建议你也别来回拖。',
        'Playback, progress and volume live at the top. The real exam plays once, so try not to scrub back and forth.'
      ],
      placement: 'center'
    },
    {
      id: 'listening-answer',
      title: ['边听边答', 'Answer as you listen'],
      body: [
        '题目在下方，听的时候直接填写，答案会自动保存草稿。中途退出也能接着来。',
        'Fill in answers while you listen. Drafts save automatically, so you can leave and resume later.'
      ],
      placement: 'center'
    },
    {
      id: 'listening-submit-review',
      title: ['交卷后进入复盘', 'Review after submitting'],
      body: [
        '交卷后可以打开复盘，看到得分、你的答案和正确答案。',
        'After you submit, open the review to see your score, your answers and the correct ones.'
      ],
      placement: 'center'
    },
    {
      id: 'listening-blind-review',
      title: ['先盲听，再看原文', 'Blind review first'],
      body: [
        '复盘里先在「题目」视图重听出错的题，不看原文再试一次；还是听不懂，再展开对应片段的原文。',
        'In the Questions view, replay the ones you missed without the script. Reveal that part of the transcript only if you are still stuck.'
      ],
      placement: 'center'
    },
    {
      id: 'listening-transcript',
      title: ['原文与解析', 'Transcript and explanations'],
      body: [
        '切到「解析」视图可以逐句点播原文、查生词，还能请教练讲解。',
        'Switch to the Answers view to replay sentence by sentence, look up words, and ask the coach.'
      ],
      placement: 'center'
    },
    {
      id: 'listening-mistakes',
      title: ['错题进入错题本', 'Mistakes feed your notebook'],
      body: [
        '做错的听力填空会记入错题本，之后可以集中回顾。',
        'Listening fill-in mistakes are saved to the mistake book so you can revisit them together.'
      ],
      placement: 'center'
    }
  ]
}
