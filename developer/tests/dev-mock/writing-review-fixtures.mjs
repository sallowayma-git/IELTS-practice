// Original Writing fixtures from the T10/T10b regression suite.
const FIXTURES = {
  "writing-review-task2": {
    "essay": "In the modern society, people have different attitudes toward new experiences. Some people enjoy to try new places and foods, while others prefer to stick to what they already know. This essay will discuss about both views, and I believe that trying new things is more beneficial for most people.\n\nOn the one hand, there are some reasons why people choose familiar things. Firstly, it is more safety and comfortable. When people stay in a hotel they have used before or eat at a restaurant they know, they do not need to worry about the accomodation or the price.Secondly, familiar routines save time. Because they do not need to search for useful informations or compare different options. For example, my father has eaten at the same noodle shop for ten years, he says it gives him a sense of security.\n\nOn the contrary, I think trying new things bring more advantages. To begin with, travelling to unfamiliar places can broaden people's eyes and help them learn knowledge about other cultures. Last year, I visit Yunnan with my classmates and we tried many local dishes that I had never heard before. This experience made me more open-minded, and I also learned how to adapt to a new enviroment. In addition, trying new stuff helps people to step out of their comfort zone, which is important for personal growth. Everyone who travels become more independent and creative.\n\nIn conclusion, although keeping familiar habits can make people feel relaxed and secure, I believe that both attitudes have their own benefits and it depends on the person. People should try new things when they have chance.",
    "prompt": "Some people like to try new things, for example, places to visit and types of food. Other people prefer to keep doing things they are familiar with. Discuss both these attitudes and give your own opinion. Give reasons for your answer and include any relevant examples from your own knowledge or experience."
  },
  "writing-review-task1-facts": {
    "essay": "The grouped bar chart gives the percentage of journeys to work made by car, bus, bicycle and train in the town of Brookmere in 2010 and 2020. The figures for both years are expressed as shares of all commuting trips, and each year covers the same four modes of transport.\n\nIn 2010, cars accounted for 52% of all journeys to work. Buses were used for 24% of journeys, putting them in second place. The bicycle figure was lower than the bus figure, at 16%. Train travel accounted for 7% of trips. At that point, the gap between bus and bicycle travel was a modest margin, based on their respective shares.\n\nTurning to 2020, car travel accounted for 41% of commuting trips. The bus figure was 21%, down from the value shown for 2010. Bicycles accounted for 25% of journeys. Train travel was the second most common means of getting to work in 2020. It accounted for 10% of all journeys in that year, an increase of three percentage points from 2010. The bars report percentages without giving the actual number of journeys.",
    "prompt": "The grouped bar chart shows the percentage of journeys to work made by car, bus, bicycle and train in Brookmere in 2010 and 2020. Summarise the information by selecting and reporting the main features, and make comparisons where relevant.",
    "chart_facts": "Grouped bar chart: Commuting journeys by mode in Brookmere, share of all journeys to work (%)\nMode | 2010 | 2020\nCar | 52 | 44\nBus | 24 | 21\nBicycle | 17 | 25\nTrain | 7 | 10"
  },
  "writing-review-task1-no-facts": {
    "essay": "The grouped bar chart gives the percentage of journeys to work made by car, bus, bicycle and train in the town of Brookmere in 2010 and 2020. The figures for both years are expressed as shares of all commuting trips, and each year covers the same four modes of transport.\n\nIn 2010, cars accounted for 52% of all journeys to work. Buses were used for 24% of journeys, putting them in second place. The bicycle figure was lower than the bus figure, at 16%. Train travel accounted for 7% of trips. At that point, the gap between bus and bicycle travel was a modest margin, based on their respective shares.\n\nTurning to 2020, car travel accounted for 41% of commuting trips. The bus figure was 21%, down from the value shown for 2010. Bicycles accounted for 25% of journeys. Train travel was the second most common means of getting to work in 2020. It accounted for 10% of all journeys in that year, an increase of three percentage points from 2010. The bars report percentages without giving the actual number of journeys.",
    "prompt": "The grouped bar chart shows the percentage of journeys to work made by car, bus, bicycle and train in Brookmere in 2010 and 2020. Summarise the information by selecting and reporting the main features, and make comparisons where relevant."
  }
}

const TASK2_TITLE = 'Trying new things and keeping familiar routines'
const TASK1_TITLE = 'Commuting in Brookmere'
const AT = '2026-12-04T16:00:00.000Z'

function span(essay, quote, occurrence = 1) {
  let start = -quote.length
  for (let index = 0; index < occurrence; index += 1) {
    start = essay.indexOf(quote, start + quote.length)
    if (start < 0) throw new Error('Mock annotation or lexical anchor is missing: ' + quote)
  }
  return { start, end: start + quote.length }
}

function issues(essay, rows) {
  return rows.map(([quote, kind, note, fix, severity = 'error'], index) => ({
    id: index + 1,
    quote,
    ...span(essay, quote),
    polarity: fix ? 'issue' : 'good',
    kind,
    note,
    ...(fix ? { fix, severity } : {}),
  }))
}

function synonym(essay, term, pos, gloss, alternatives, origin = 'ai') {
  return { term, ...span(essay, term), pos, gloss, alternatives, origin }
}

function upgrade(essay, source, target, sentence, example, reason, collocations) {
  const sentenceStart = span(essay, sentence).start
  const relative = span(sentence, source)
  return {
    source, target, sentence, sentenceStart, example, reason, collocations,
    start: sentenceStart + relative.start,
    end: sentenceStart + relative.end,
  }
}

function chunk(essay, text, gloss, example, exampleZh, origin = 'bank', quote) {
  const used = quote === undefined ? null : span(essay, quote)
  return {
    text, gloss, example, exampleZh, origin,
    ...(used ? { used: [used.start, used.end] } : {}),
  }
}

function task2Feedback(essay) {
  return {
    strengths: '分别讨论了两种态度，父亲常去面馆的例子把熟悉感写得具体。',
    priority: '结尾要维持引言中更支持尝试新事物的立场。',
    plan: ['写出一句肯定尝试新事物的结论。', '在省时的理由后补一个具体场景。', '重读带连接词的句子并检查句界。'],
    practice: '用两句话改写懒得改变常去餐馆的例子，第一句解释原因，第二句写出影响。',
    criteria: {
      task: ['两种态度都有回应。说明何时值得尝试新事物，并在结尾坚持同一立场。'],
      coherence: ['把表示两方对比的连接词改成 On the other hand。'],
      lexical: ['用 broaden people’s horizons 表达拓宽视野。'],
      grammar: ['检查 enjoy 后的动名词，以及表示上一年经历的过去时。'],
    },
    paragraphs: [
      { paragraphIndex: 0, summary: '引言交代争议和作者观点。', issues: ['改用 discuss both views。'] },
      { paragraphIndex: 1, summary: '用熟悉的店铺和日常选择解释安全感和省时。', issues: ['将碎片句并入上一句。'] },
      { paragraphIndex: 2, summary: '用云南旅行解释尝试新事物的作用。', issues: ['补充主动尝试和独立性之间的联系。'] },
      { paragraphIndex: 3, summary: '总结两种态度的益处。', issues: ['结论把立场改成因人而异，较引言更含糊。'] },
    ],
    annotations: issues(essay, [
      ['In the modern society', 'article', '泛指现代社会时无需定冠词。', 'In modern society'],
      ['enjoy to try', 'sentence_structure', 'Enjoy 后接动名词。', 'enjoy trying'],
      ['stick to what they already know', 'collocation', '自然地说明坚持熟悉选择的态度。'],
      ['accomodation', 'spelling', 'Accommodation 有两个 c 和两个 m。', 'accommodation'],
      ['price.Secondly', 'punctuation', '句号后加空格。', 'price. Secondly'],
      ['a sense of security', 'collocation', '自然搭配，准确点出了熟悉事物带来的感受。'],
      ['On the contrary,', 'linking', '这里在对比两种态度，未否定上一段。', 'On the other hand,'],
      ["broaden people's eyes", 'collocation', '用 broaden horizons 表达开阔视野。', "broaden people's horizons"],
      ['I visit Yunnan', 'tense', 'Last year 指过去的时间，应使用一般过去时。', 'I visited Yunnan'],
      ['I believe that both attitudes have their own benefits and it depends on the person.', 'position_clarity', '引言更支持尝试新事物，结论要保留这个立场。', 'I believe that trying something new is usually more beneficial.', 'better'],
    ]),
  }
}

function task2Lexical(essay) {
  return {
    source: 'ai',
    synonyms: [
      synonym(essay, 'beneficial', 'adj.', '有益的', ['helpful', 'advantageous', 'valuable']),
      synonym(essay, 'unfamiliar', 'adj.', '不熟悉的', ['unexplored', 'less familiar']),
    ],
    upgrades: [
      upgrade(essay, 'new places', 'unfamiliar destinations', 'Some people enjoy to try new places and foods, while others prefer to stick to what they already know.', 'A rail pass lets travellers explore unfamiliar destinations.', '指旅行目的地时更具体。', ['visit unfamiliar destinations', 'explore unfamiliar destinations']),
      upgrade(essay, 'save time', 'cut down on decision-making time', 'Secondly, familiar routines save time.', 'A regular commute can cut down on decision-making time.', '说明例行选择究竟节省了什么时间。', ['cut down on waiting time', 'cut down on travel time']),
    ],
    topics: [
      { key: 'travel_exploration', labelZh: '旅行与探索', labelEn: 'Travel & Exploration', chunks: [
        chunk(essay, 'local dishes', '当地菜肴', 'Visitors tried local dishes at a busy night market.', '游客在热闹的夜市品尝了当地菜肴。', 'bank', 'local dishes'),
        chunk(essay, 'step out of their comfort zone', '走出舒适区', 'A short solo trip can help travellers step out of their comfort zone.', '短途独自旅行能帮助游客走出舒适区。', 'bank', 'step out of their comfort zone'),
        chunk(essay, 'gain firsthand experience', '获得亲身体验', 'Staying with local families allows visitors to gain firsthand experience of daily life.', '入住当地家庭能让游客亲身体验日常生活。', 'ai'),
      ] },
      { key: 'habits_routines', labelZh: '习惯与日常', labelEn: 'Habits & Routines', chunks: [
        chunk(essay, 'familiar routines', '熟悉的日常惯例', 'Familiar routines make the first week at a new job less stressful.', '熟悉的日常惯例能减轻刚入职第一周的压力。', 'bank', 'familiar routines'),
        chunk(essay, 'a sense of security', '安全感', 'A predictable weekly schedule gives children a sense of security.', '可预期的每周日程能给孩子安全感。', 'bank', 'a sense of security'),
      ] },
    ],
  }
}

function task1Feedback(essay, hasFacts) {
  const taskNote = hasFacts
    ? '补写概述，并核对两个百分比和一处排名。2020 年自行车占比第二。'
    : '补写概述并比较两年最主要的变化。未提供图表数据，暂时无法核对准确性。'
  const annotations = [
    ['The figures for both years are expressed as shares of all commuting trips', 'overview', '这句说明单位。请另用一两句概括主要特征。', 'Add an overview of the main patterns.', 'better'],
    ['down from the value shown for 2010', 'linking', '这个短语把同一出行方式的两个年份连接起来。'],
    ['an increase of three percentage points from 2010', 'word_choice', '比较两个占比的差值时，percentage points 用得准确。'],
  ]
  if (hasFacts) annotations.push(
    ['cars accounted for 52% of all journeys to work', 'data_accuracy', '准确给出了 2010 年汽车通勤所占份额。'],
    ['at 16%', 'data_accuracy', '图表中 2010 年的自行车占比是 17%。', 'at 17%'],
    ['car travel accounted for 41%', 'data_accuracy', '2020 年的汽车通勤占比是 44%。', 'car travel accounted for 44%'],
    ['Train travel was the second most common means of getting to work in 2020.', 'data_accuracy', '2020 年自行车出行排名第二，火车在四种方式中最少。', 'Cycling was the second most common means of getting to work in 2020.'],
  )
  return {
    strengths: '用独立段落呈现两个年份，使用了 percentage points 表达占比差值。',
    priority: taskNote,
    plan: ['在引言后加概述。', '按主要变化组织细节。', '修改重复出现的 accounted for。'],
    practice: '用一句话概括两年都占主导地位的方式，再用一句话概括最显著的变化。',
    criteria: {
      task: [taskNote],
      coherence: ['保留清楚的时间线，并在概述和细节之间分段。'],
      lexical: ['可以用 represented 或 made up 变化占比表达。'],
      grammar: ['用过去时描述 2010 年和 2020 年的通勤分布。'],
    },
    paragraphs: [
      { paragraphIndex: 0, summary: '介绍表格范围与单位。', issues: ['需要单独概括主要特征。'] },
      { paragraphIndex: 1, summary: '报告 2010 年各通勤方式的占比。', issues: [] },
      { paragraphIndex: 2, summary: '报告 2020 年的主要数据。', issues: ['同一出行方式的跨年差异可以放在同一句比较。'] },
    ],
    annotations: issues(essay, annotations),
  }
}

function task1Lexical(essay) {
  return {
    source: 'ai',
    synonyms: [
      synonym(essay, 'accounted for', 'phr.', '占', ['made up', 'represented', 'constituted'], 'bank'),
      synonym(essay, 'the gap between', 'phr.', '两者之间的差距', ['the difference between', 'the disparity between']),
    ],
    upgrades: [
      upgrade(essay, 'were used for', 'accounted for', 'Buses were used for 24% of journeys, putting them in second place.', 'Shared taxis accounted for one in ten journeys.', '直接描述公交占通勤的份额，句式更紧凑。', ['account for a quarter', 'account for the largest share']),
    ],
    topics: [
      { key: 'data_description', labelZh: '数据描述语言', labelEn: 'Data description language', chunks: [
        chunk(essay, 'accounted for', '占……的比例', 'Heating accounted for 38% of household energy use.', '供暖占家庭能源用量的 38%。', 'bank', 'accounted for'),
        chunk(essay, 'percentage points', '百分点', 'The figure rose by six percentage points.', '该数据上升了六个百分点。', 'bank', 'percentage points'),
        chunk(essay, 'had the smallest share', '占比最低', 'Coach travel had the smallest share in both years.', '长途客车的占比在两年中均最低。'),
      ] },
      { key: 'chart_subject', labelZh: '城市通勤', labelEn: 'Urban Commuting', chunks: [
        chunk(essay, 'journeys to work', '通勤出行', 'In May, journeys to work were shorter on average.', '5 月的通勤出行平均用时更短。', 'ai', 'journeys to work'),
        chunk(essay, 'public transport use', '公共交通使用量', 'Public transport use increased after the new route opened.', '新线路开通后，公共交通使用量有所上升。', 'ai'),
      ] },
    ],
  }
}

// chartImage may be the optional data:image/png;base64 URI for the staged chart.
export function buildWritingReviewFixture(id, { chartImage = null } = {}) {
  const fixture = FIXTURES[id]
  if (!Object.hasOwn(FIXTURES, id)) throw new Error('Unknown writing mock fixture: ' + id)
  const isTask1 = id !== 'writing-review-task2'
  const hasFacts = Boolean(fixture.chart_facts)
  const taskType = isTask1 ? 'task1' : 'task2'
  const title = isTask1 ? TASK1_TITLE : TASK2_TITLE
  const essay = fixture.essay
  const score = { overall: 6, taskResponse: isTask1 ? (hasFacts ? 5 : 5.5) : 6, coherence: 6, lexical: 6, grammar: 6 }
  const summary = { id, activity: 'writing', taskType, title, mode: 'freeform', status: 'completed', submittedAt: AT, durationMs: 1800000, scoreValue: score.overall, scoreScale: 'band9' }
  return {
    summary,
    attempt: {
      schemaVersion: 1,
      id, activity: 'writing', taskType, mode: 'freeform', status: 'completed',
      startedAt: '2026-12-04T15:30:00.000Z', submittedAt: AT, completedAt: AT,
      durationMs: summary.durationMs, scoreValue: score.overall, scoreScale: 'band9',
      titleSnapshot: title, promptSnapshot: fixture.prompt, contentText: essay,
      answers: [], annotations: [],
    },
    chartFacts: fixture.chart_facts ?? null,
    chartImage: isTask1 ? chartImage : null,
    evaluationProvider: 'openai-compatible',
    evaluation: {
      schemaVersion: 5, id: 'evaluation-' + id, status: 'completed', stage: 'finalizing', taskType, score,
      diagnosis: isTask1 ? {
        task: { task_fulfillment: '各年份的细节清楚，缺少总览。' },
        rationale: { task_achievement: hasFacts ? '关键数值和排名存在错误，且缺少概述。' : '未提供图表数据，无法核对数据准确性。全文缺少概述。' },
      } : {
        task: { position_clarity: '引言支持尝试，而结论转为两者都可，立场减弱。' },
        rationale: { task_achievement: '回应了两方，部分论点需要展开。' },
      },
      feedback: isTask1 ? task1Feedback(essay, hasFacts) : task2Feedback(essay),
      lexical: isTask1 ? task1Lexical(essay) : task2Lexical(essay),
    },
  }
}

export function writingReviewDetails(chartImage) {
  const details = Object.fromEntries(Object.keys(FIXTURES).map(id => [
    id, buildWritingReviewFixture(id, { chartImage })
  ]))
  function variant(id, source) {
    const result = buildWritingReviewFixture(source, { chartImage })
    result.summary.id = id
    result.attempt.id = id
    result.evaluation.id = 'evaluation-' + id
    details[id] = result
    return result
  }

  const legacy = variant('writing-review-legacy', 'writing-review-task2')
  delete legacy.evaluation.lexical
  legacy.evaluation.schemaVersion = 4
  legacy.evaluation.feedback = {
    overall: '结论需要保留引言中的立场。',
    sentences: [{ sentence: 'In the modern society, people have different attitudes toward new experiences.',
      correction: 'In modern society, people have different attitudes toward new experiences.',
      kind: 'grammar' }]
  }

  const missing = variant('writing-review-lexical-failed', 'writing-review-task2')
  delete missing.evaluation.lexical
  missing.evaluation.degradation = {
    stage: 'finalizing', reason: '词汇请求超时。', missing: ['lexical']
  }

  const overlap = variant('writing-review-overlap', 'writing-review-task2')
  overlap.evaluation.feedback.annotations.push({
    id: 11, quote: 'modern society', ...span(overlap.attempt.contentText, 'modern society'),
    polarity: 'good', kind: 'collocation', note: '自然地指称现代社会。'
  })

  const offline = variant('writing-review-bank-only', 'writing-review-task1-facts')
  offline.evaluationProvider = 'deterministic'
  offline.evaluation.feedback.annotations = []
  offline.evaluation.diagnosis = null
  offline.evaluation.lexical = {
    ...offline.evaluation.lexical,
    source: 'bank_only',
    synonyms: offline.evaluation.lexical.synonyms.filter(item => item.origin === 'bank'),
    upgrades: [],
    topics: offline.evaluation.lexical.topics.filter(item => item.key === 'data_description')
  }
  return details
}
