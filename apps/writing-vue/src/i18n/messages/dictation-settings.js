// Dictation settings, shortcuts and sounds. Keys use the "dictation-settings." prefix.
const P = 'dictation-settings.'

// [name, zhLabel, zhHint, enLabel, enHint]
const rows = [
  ['wrongWordLoop', '错词循环', '开启后错词会循环出现，连续正确两次才算通过', 'Loop wrong words', 'Wrong words come back until you get them right twice in a row'],
  ['retypeOnWrong', '错后重打', '答错时显示答案，照着写对才进入下一个', 'Retype after a mistake', 'Show the answer on a mistake and move on only after you type it correctly'],
  ['keepAnswerUntilEnter', '答案停留到回车', '错后重打时答案一直显示，按回车才清空重写', 'Keep answer until Enter', 'The answer stays visible until you press Enter, instead of resetting after a moment'],
  ['playbackRate', '播放速度', '调慢更容易听清，调快用来挑战', 'Playback speed', 'Slower is easier to catch, faster is a challenge'],
  ['repetitions', '每词朗读次数', '每个单词自动朗读的遍数，可选无限循环', 'Repetitions', 'How many times each word is read aloud, or loop forever'],
  ['continuous', '连续听写', '按播放间隔自动切到下一个单词（播放遍数为“无限”时不会自动切词）', 'Continuous dictation', 'Automatically move to the next word after the playback interval (not when repetitions is unlimited)'],
  ['intervalSeconds', '播放间隔', '两次朗读之间、以及自动切词前的等待秒数', 'Interval', 'Seconds between repeats and before auto-advancing'],
  ['shuffle', '乱序', '每轮随机打乱单词顺序', 'Shuffle', 'Randomize the word order every round'],
  ['autoSubmitWhenCorrect', '写对即提交', '输入的内容一旦正确就立刻提交，无需回车', 'Submit when correct', 'Submit as soon as what you typed is already right, no Enter needed'],
  ['batchSize', '每轮单词数', '一轮练习包含的单词数量', 'Words per round', 'How many words one round contains'],
  ['accent', '发音口音', '朗读使用美式或英式发音', 'Accent', 'Use American or British pronunciation'],
  ['speakAfterCorrectRecall', '默写正确后朗读', '默写答对后自动再读一遍单词，加深印象', 'Read aloud after correct recall', 'Read the word once more after a correct recall to reinforce it'],
  ['keySound', '按键音', '每次敲击键盘时播放轻微的点击声', 'Key sound', 'Play a soft click on every key press'],
  ['feedbackSound', '对错提示音', '答对和答错时播放不同的提示音', 'Feedback sound', 'Play different sounds for right and wrong answers'],
  ['feedbackVolume', '提示音量', '按键音与提示音的音量大小', 'Sound volume', 'Volume of the key and feedback sounds'],
  ['completionSound', '完成音效', '完成一轮练习时播放庆祝音效', 'Completion sound', 'Play a short fanfare when a round is complete'],
  ['showAnswer', '显示正确单词', '边听边照着打，适合先学后测', 'Show the correct word', 'Type along while listening, good for learning before testing'],
  ['showExample', '显示例句', '在题目下方显示例句，帮助理解词义', 'Show example sentence', 'Show an example sentence under the prompt'],
  ['showPhonetic', '显示音标', '在题目中显示单词的音标', 'Show phonetics', 'Show the phonetic transcription with the prompt'],
  ['showMeaning', '显示释义', '在题目中显示中文释义作为提示', 'Show meaning', 'Show the translation as a hint'],
  ['largeFont', '大字号', '放大题目和输入框的字体', 'Large font', 'Enlarge the prompt and the input text'],
  ['speakWord', '朗读单词', '随身听播放时朗读单词', 'Read the word', 'Read each word aloud in walkman mode'],
  ['speakMeaning', '朗读释义', '朗读单词之后再读一遍中文释义', 'Read the meaning', 'Read the translation after the word'],
  ['spellLetters', '拼读字母', '逐个字母读出单词的拼写', 'Spell the letters', 'Read the spelling letter by letter'],
  ['hideWord', '隐藏单词', '随身听里先隐藏单词，点击或朗读后再显示', 'Hide the word', 'Hide the word until it is revealed, to test yourself'],
  ['hideMeaning', '隐藏释义', '随身听里先隐藏中文释义', 'Hide the meaning', 'Hide the translation until it is revealed']
]

const labels = [
  ['title', '听写设置', 'Dictation settings'],
  ['close', '关闭', 'Close'],
  ['tab-answer', '答题', 'Answering'],
  ['tab-sound', '声音', 'Sound'],
  ['tab-display', '显示', 'Display'],
  ['tab-walkman', '随身听', 'Walkman'],
  ['tab-shortcuts', '快捷键', 'Shortcuts'],
  ['unlimited', '无限', 'Unlimited'],
  ['all-words', '全部', 'All'],
  ['accent-us', '美式', 'US'],
  ['accent-uk', '英式', 'UK'],
  ['times', '{count} 遍', '{count}x'],
  ['seconds', '{count} 秒', '{count}s'],
  ['words', '{count} 个', '{count} words'],
  ['group-dictation', '听写', 'Dictation'],
  ['group-walkman', '随身听', 'Walkman'],
  ['press-key', '按下新按键…', 'Press a key…'],
  ['record-hint', '点击按键后按下新的组合键，Esc 取消', 'Click a key, then press the new combo. Esc cancels'],
  ['conflict', '与「{other}」冲突', 'Conflicts with "{other}"'],
  ['shortcut-taken', '{combo} 已被「{other}」使用，请换一个按键', '{combo} is already used by "{other}"; pick another key'],
  ['save-failed', '设置保存失败，改动可能不会保留', 'Could not save settings; the change may not persist'],
  ['confirm-reset', '确定恢复默认吗？', 'Restore defaults?'],
  ['confirm', '确定', 'Confirm'],
  ['cancel', '取消', 'Cancel'],
  ['reset-shortcuts', '恢复全部默认', 'Restore all defaults'],
  ['reset-all', '恢复默认设置', 'Reset settings'],
  ['shortcut-previous', '上一个', 'Previous word'],
  ['shortcut-markKnown', '标记已掌握', 'Mark as known'],
  ['shortcut-toggleWordList', '显示/隐藏单词列表', 'Toggle word list'],
  ['shortcut-replay', '重播发音', 'Replay'],
  ['shortcut-toggleExample', '显示/隐藏例句', 'Toggle example'],
  ['shortcut-retryWrong', '错后重试', 'Retry after wrong'],
  ['shortcut-skipWrong', '跳过错词', 'Skip wrong word'],
  ['shortcut-choice1', '选择选项 1', 'Choice 1'],
  ['shortcut-choice2', '选择选项 2', 'Choice 2'],
  ['shortcut-choice3', '选择选项 3', 'Choice 3'],
  ['shortcut-choice4', '选择选项 4', 'Choice 4'],
  ['shortcut-choice5', '选择选项 5', 'Choice 5'],
  ['shortcut-favorite', '收藏单词', 'Favorite word'],
  ['shortcut-revealPhonetic', '显示音标', 'Reveal phonetic'],
  ['shortcut-walkmanNext', '下一个', 'Next'],
  ['shortcut-walkmanPrevious', '上一个', 'Previous'],
  ['shortcut-walkmanPause', '暂停/继续', 'Pause / resume']
]

export const dictationSettingsMessages = {
  ...Object.fromEntries(rows.flatMap(([name, zh, zhHint, en, enHint]) => [
    [`${P}${name}.label`, [zh, en]],
    [`${P}${name}.hint`, [zhHint, enHint]]
  ])),
  ...Object.fromEntries(labels.map(([name, zh, en]) => [`${P}${name}`, [zh, en]]))
}
