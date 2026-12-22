// The passive observer and the on-demand transport share one field allowlist.
const sourceLists = {
  words:'/api/study/lexicon/v1/list',
  synonymBooks:'/api/study/synonym/v1/book/list',
  synonymChapters:'/api/study/synonym/v1/chapter/list',
  synonymChapter:'/api/study/synonym/v1/chapter/detail',
  readerCatalog:'/api/study/reader/v1/documents/list',
  speakingPart1:'/api/study/kouyu-zhenti/v1/part1/list',
  speakingPart2:'/api/study/kouyu-zhenti/v1/part2/list',
  writingJijingTask1:'/api/study/xiezuo-jijing/v1/xiaozuowen/list',
  writingJijingTask2:'/api/study/xiezuo-jijing/v1/dazuowen/list',
  writingGeneralTask2:'/api/study/xiezuo-g-zhenti/v1/dazuowen/list',
  account:'/api/study/customer/v1/login/msg',
  books:'/api/study/lexicon/v1/group/list',
  chapters:'/api/study/lexicon/v2/chapter/list',
  combined:'/api/study/zhenti/v1/combined/jianya/list',
  listeningJijingCatalog:'/api/study/zhenti/v1/combined/jijing/list'
}
const sourcePapers = {
  speakingTopic:'/api/study/kouyu-zhenti/v1/show/',
  listeningJijingExam:'/api/study/zhenti/v1/jj/test/show/',
  listeningJijingPart:'/api/study/zhenti/v1/jj/part/show/',
  readingExam:'/api/study/yuedu-zhenti/v1/jianya/test/show/',
  listeningExam:'/api/study/zhenti/v1/test/show/',
  writingExam:'/api/study/xiezuo-zhenti/v1/test/show/'
}
const readingSubmitPath = '/api/study/yuedu-zhenti/v1/submit'
const academicCatalogs = ['readingCatalog','listeningCatalog','writingCatalog']
const pick = (row, fields) => Object.fromEntries(fields.filter(k => Object.hasOwn(row, k)).map(k => [k, row[k]]))
const expandPrompt = html => {
  if (typeof html !== 'string' || !html.trim() || html.length > 24000) throw {atlasCode:'request'}
  const template = document.createElement('template')
  template.innerHTML = html
  const fragment = template.content
  fragment.querySelectorAll('script,style,template,iframe,object,embed').forEach(node => node.remove())
  // Keep structural breaks but never send remote HTML to the IELTS EVO editor.
  fragment.querySelectorAll('br').forEach(node => node.replaceWith('\n'))
  fragment.querySelectorAll('p,div,li,tr,blockquote,h1,h2,h3,h4,h5,h6').forEach(node => node.append('\n'))
  const images = [...fragment.querySelectorAll('img')].map(node => node.getAttribute('src'))
  return { text: fragment.textContent.replace(/[ \t\u00a0]+/g, ' ').trim(), images }
}
const object = value => {
  if (typeof value === 'string') {
    try { value = JSON.parse(value) } catch { return {} }
  }
  return value && typeof value === 'object' && !Array.isArray(value) ? value : {}
}
const text = value => typeof value === 'string' && value.trim()
  ? expandPrompt(value.replace(/\\r\\n?|\\n/g, '\n')).text
  : ''
const speakingRows = (value, max = 500) => {
  if (!Array.isArray(value) || value.length > max) throw {atlasCode:'request'}
  return value
}
const topicQuestions = (value, part) => {
  const rows = Array.isArray(value) ? value : value && typeof value === 'object' ? [value] : []
  return speakingRows(rows, 100).map(row => {
    const ideas = object(row.answer_ideas)
    const bilingual = (en, zh) => ({en:text(en),zh:text(zh)})
    return {
      id:row.topic_issues_id ?? row.id, owner:row.oral_materials_id, part,
      title:text(row.mkt_topic_issues_title || row.question_title || row.topic_problem || ideas.question),
      audio:ideas.question_audio_url ?? null,
      cues:[row.problem_prompt,row.problem_guide,row.mkt_topic_issues_example1,row.mkt_topic_issues_example2].map(text).filter(Boolean),
      ideas:speakingRows(ideas.ideas ?? [], 12).map(idea => ({
        title:bilingual(idea.title_en || idea.en, idea.title_zh || idea.zh),
        points:speakingRows(idea.points ?? [], 24).map(point => bilingual(point.en || point.title_en, point.zh || point.title_zh)),
        samples:[idea.band_6_0,idea.band_7_0].map(sample => bilingual(sample?.en,sample?.zh))
      }))
    }
  })
}
const writingContent = row => {
  const raw = object(row.detail_raw_payload || row.raw_payload)
  return {content:row.content || raw.content || '', image:row.img_url || row.image_url || raw.img_url || raw.image_url || ''}
}
const writingRows = value => {
  if (Array.isArray(value.list)) return value.list
  if (!Array.isArray(value.books)) throw {atlasCode:'request'}
  return value.books.flatMap(book => (book.children || []).flatMap(test => (test.children || []).map(paper => ({
    ...paper,test_id:paper.test_id ?? test.test_id
  }))))
}
const writingId = value => {
  if (!/^[1-9]\d{0,14}$/.test(String(value))) return null
  return Number(value)
}

// Keep one model for both transports. Only normalize unambiguous field aliases.
function sourceQuestions(part) {
  const choices = rows => Array.isArray(rows)
    ? rows.map(row => typeof row === 'string' ? row : pick(row, ['title','content'])) : undefined
  return (part.question ?? part.questions).map(group => {
    const bank = group.collect_option
    const list = group.list ?? group.items
    return {
      ...pick(group, ['type','group_id','desc','title','question_title','collect','paragraph_img','image']),
      img_url:group.img_url || group.image_url,
      collect_option:bank && {title:bank.title, list:choices(bank.list ?? bank.options)},
      list:list.map(item => ({
        ...pick(item, ['id','number','title','display_answer','paragraph_img','image']),
        img_url:item.img_url || item.image_url,
        option:choices(item.option ?? item.options)
      }))
    }
  })
}

function readingContent(content) {
  const labels = Array.isArray(content.order_ary) ? content.order_ary : []
  return pick(content, ['title','sub_title','pre-A','paragraph','order_ary','notes',
    'img_url','paragraph_img','image',...labels.filter(key => typeof key === 'string')])
}

function projectIdictationSource(operation, value) {
  const listeningPart = (part, jijing) => ({
    ...pick(part, ['paper_id', 'title', 'question_number', 'full_audio', 'paragraph_img']),
    ...(jijing ? {
      file_url:part.file_url,
      question_number:(part.question ?? part.questions).flatMap(group => (group.list ?? group.items).map(item => item.number))
    } : {}),
    content: part.content.map(row => pick(row, ['en_text', 'cn_text', 'start_time', 'end_time'])),
    question: sourceQuestions(part)
  })
  if (operation === 'writingCatalog') return value.books.flatMap(book => book.children
    .filter(test => test.writing?.test_id)
    .map(test => ({id:test.writing.test_id, bookId:book.book_id, title:[book.name,test.name].join(' '),
      task1:test.writing.xiaozuowen?.paper_id ?? null, task2:test.writing.dazuowen?.paper_id ?? null})))
  if (operation === 'readingCatalog' || operation === 'listeningCatalog') {
    const subject = operation === 'readingCatalog' ? 'reading' : 'listening'
    return value.books.flatMap(book => book.children
      .filter(test => test[subject]?.test_id)
      .map(test => ({ id:test[subject].test_id, title:[book.name,test.name].join(' ') })))
  }
  if (operation === 'listeningJijingCatalog') return value.tests.filter(row => row.listening).map(row => ({
    id:row.listening.test_id, title:row.listening.name || row.name,
    parts:row.listening.parts.map(part => pick(part, ['paper_id','title','question_name']))
  }))
  if (operation === 'listeningJijingPart') return listeningPart(value, true)
  if (operation === 'listeningExam' || operation === 'listeningJijingExam') return {
    ...pick(value, ['test_id', 'jianya_name', 'test_name']),
    parts: value.parts.map(part => listeningPart(part, operation === 'listeningJijingExam'))
  }
  if (operation === 'readingExam') {
    const result = row => row == null ? null : pick(row, [
      'id','user_id','jianya_test_id','jianya_part_id','jijing_test_id','jijing_part_id',
      'g_jianya_test_id','g_jianya_part_id','class_exam_id','action','key','answer','result_blanks',
      'duration','zhengquelv','zhengquegeshu','created_at','updated_at','highlights','notes'
    ])
    return { ...pick(value,['test_id','jianya_name','test_name']),
      practice_result:result(value.practice_result),
      practice_result_shoudong:result(value.practice_result_shoudong),
      parts:value.parts.map(part=>({
        ...pick(part,['paper_id','title','question_number','paragraph_img','img_url','image']),
        content:readingContent(part.content),
        question:sourceQuestions(part)
      }))
    }
  }
  if (operation === 'account') return {
    id: value.id,
    memberStatus: value.member?.status || '',
    enterpriseAllowed: value.enterprise_pro?.can_use === true
  }
  if (operation === 'books') return value.map(row => pick(row,
    ['id', 'g_id', 'name', 'type', 'need_buy', 'already_buy', 'word_total', 'chapter_total']))
  if (operation === 'chapters') return { chapters: value.chapters.map(group => ({
    title: group.title,
    list: group.list.map(row => pick(row, ['id', 'g_id', 'name', 'word_total', 'lexicon_count']))
  })) }
  if (operation === 'speakingPart1' || operation === 'speakingPart2') {
    return ['list','non_mainland_list','practiced_list'].map(key =>
      speakingRows(value[key] ?? []).map(row => ({
        id:row.oral_materials_id, title:text(row.mkt_oral_materials_title),
        part:row.part_type, locked:row.mkt_oral_materials_lock, offline:row.is_offline
      })))
  }
  if (operation === 'speakingTopic') {
    const topic = value.topic
    const part = Number(topic.part_type)
    const detail = object(topic.detail_text)
    const primary = part === 2 ? detail.tIssuesPart2 : detail.mktTopicIssuesList
    const questions = topicQuestions(primary, part)
    const result = {
      id:topic.oral_materials_id, part, locked:topic.mkt_oral_materials_lock, offline:topic.is_offline,
      title:text(topic.mkt_oral_materials_title),
      questions:[...(questions.length ? questions : topicQuestions(topic.topic_issues, part)),
        ...(part === 2 ? topicQuestions(detail.mktTopicIssuesList, 3) : [])]
    }
    if (JSON.stringify(result).length > 512_000) throw {atlasCode:'request'}
    return result
  }
  if (['writingJijingTask1','writingJijingTask2','writingGeneralTask2'].includes(operation)) {
    const rows = writingRows(value)
    if (rows.length > 2000) throw {atlasCode:'request'}
    return rows.map(row => ({
      paperId:writingId(row.paper_id || row.id), testId:writingId(row.test_id),
      title:text(row.name || row.title || row.test_name),
      inline:row.content_is_preview ? null : writingContent(row)
    })).filter(row => row.paperId !== null)
  }
  if (operation === 'synonymBooks') return value.map(row => pick(row, ['id', 'name', 'pair_count']))
  if (operation === 'synonymChapters') return {
    book: pick(value.book, ['id']),
    categories: value.categories.map(category => ({
      ...pick(category, ['id', 'name']),
      chapters: category.chapters.map(row => pick(row, ['id', 'category_id', 'name', 'pair_count']))
    }))
  }
  if (operation === 'synonymChapter') return {
    book: pick(value.book, ['id']),
    category: pick(value.category, ['id']),
    chapter: pick(value.chapter, ['id']),
    groups: value.groups.map(group => ({
      ...pick(group, ['id', 'chapter_id', 'version', 'pair_count']),
      pairs: group.pairs.map(pair => pick(pair, [
        'id', 'group_id', 'is_delete', 'left_text', 'right_text', 'meaning_zh'
      ]))
    }))
  }
  if (operation === 'readerCatalog') return {
    page: value.page, total: value.total, page_size: value.page_size,
    items: value.items.map(row => pick(row, ['id', 'subject', 'track', 'book_number',
      'test_number', 'part_number', 'title', 'word_count', 'version_id']))
  }
  if (operation === 'articleChapters') return {chapters:value.chapters.map(group=>({title:group.title,list:group.list.map(row=>({
    ...pick(row,['id','g_id','name','article_duration','word_total']),short_chapter:row.short_chapter?pick(row.short_chapter,['id','g_id','word_total']):null
  }))}))}
  if (operation === 'words') return { total: value.total, data: value.data.map(row => pick(row,
    ['id', 'g_id', 'c_id', 'word', 'translate', 'phonetic_transcription', 'example'])) }
}

// Business identity is independent of URL version, query order, and page route.
// Never turn a newly seen path into a request target.
const sourceDirectories = new Set([...academicCatalogs, 'combined','listeningJijingCatalog',
  'books','chapters','articleChapters','synonymBooks','synonymChapters','readerCatalog',
  'speakingPart1','speakingPart2','writingJijingTask1','writingJijingTask2','writingGeneralTask2'])
const sourceId = id => (typeof id === 'string' || Number.isSafeInteger(id))
  && /^[1-9]\d{0,14}$/.test(String(id)) ? String(id) : null
function sourceScope(op, input) {
  if (Object.hasOwn(sourcePapers, op)) return sourceId(op === 'speakingTopic' ? input.topicId : input.testId)
  switch (op) {
    case 'books':
      return Number(input.scene_type) === 1 && Number(input.check_data) === 1 ? sourceId(input.s_id) : null
    case 'chapters':
    case 'articleChapters': return sourceId(input.g_id)
    case 'words':
      if (!sourceId(input.c_id) || ![0,1].includes(input.compact) || input.pagesize !== 9999) return null
      return [input.c_id,input.compact].join('/')
    case 'synonymChapters': return sourceId(input.book_id)
    case 'synonymChapter': return sourceId(input.chapter_id)
    case 'readerCatalog':
      if (input.subject !== 'reading' || !['a','g'].includes(input.track)
          || !sourceId(input.book) || !sourceId(input.page)) return null
      return [input.track,input.book,input.page].join('/')
    case 'writingJijingTask1':
    case 'writingJijingTask2': return input.type === 0 && input.content_category === '' ? '' : null
    case 'writingGeneralTask2': return input.content_category === '' ? '' : null
    default: return ''
  }
}

// A URL only selects a candidate decoder. Require matching material structure
// and identifiers before keeping a projection. Rust checks the full grant.
function checkSourceShape(op, value, scope) {
  const list = Array.isArray
  const part = row => sourceId(row?.paper_id) && list(row.question ?? row.questions)
  const transcript = row => list(row.content) && row.content.some(s => typeof s?.en_text === 'string')
  const matches = id => sourceId(id) === scope
  const suite = () => list(value.parts) && value.parts.length && value.parts.every(part)
  const fail = reason => { throw {sourceIssue:reason} }
  if (value == null) fail('envelope')
  switch (op) {
    case 'account':
      if (!sourceId(value.id)) fail('identity')
      break
    case 'combined':
      if (!list(value.books) || !value.books.every(b => list(b.children)
          && b.children.every(t => ['reading','listening','writing'].some(k => sourceId(t[k]?.test_id))))) fail('catalog')
      break
    case 'listeningJijingCatalog':
      if (!list(value.tests) || !value.tests.some(t => list(t.listening?.parts))) fail('catalog')
      break
    case 'readingExam':
    case 'listeningExam':
    case 'listeningJijingExam':
      if (!(op === 'listeningJijingExam' && value.test_id == null) && !matches(value.test_id)) fail('identity')
      if (!suite()) fail('parts')
      if (!value.parts.every(p => op === 'readingExam'
        ? list(p.content?.paragraph) || list(p.content?.order_ary)
        : transcript(p))) fail('content')
      break
    case 'listeningJijingPart':
      if (!matches(value.paper_id)) fail('identity')
      if (!part(value)) fail('parts')
      if (!transcript(value)) fail('content')
      break
    case 'writingExam':
      if (!matches(value.test_id) || !sourceId(value.book_id)) fail('identity')
      if (![value.xiaozuowen, value.dazuowen].some(t => sourceId(t?.paper_id) && typeof t.content === 'string')) fail('content')
      break
    case 'books':
      if (!list(value) || !value.every(row => row.type && sourceId(row.id ?? row.g_id))) fail('catalog')
      break
    case 'chapters':
      if (!list(value.chapters) || !value.chapters.every(g => list(g.list) && g.list.every(r => matches(r.g_id)))) fail('catalog')
      break
    case 'words':
      if (!list(value.data) || value.total !== value.data.length ||
          !value.data.every(row => sourceId(row.c_id) === scope.split('/')[0] && typeof row.word === 'string')) fail('content')
      break
    case 'synonymBooks':
      if (!list(value) || !value.every(row => sourceId(row.id) && row.pair_count != null)) fail('catalog')
      break
    case 'synonymChapters':
      if (!matches(value.book?.id) || !list(value.categories)) fail('catalog')
      break
    case 'synonymChapter':
      if (!matches(value.chapter?.id) || !list(value.groups)) fail('content')
      break
    case 'readerCatalog':
      if (!list(value.items) || !value.items.every(row => row.subject === 'reading'
          && [row.track,row.book_number,value.page].join('/') === scope && sourceId(row.version_id))) fail('catalog')
      break
    case 'speakingPart1':
    case 'speakingPart2':
      if (!list(value.list) || !value.list.every(row => sourceId(row.oral_materials_id)
          && Number(row.part_type) === Number(op.slice(-1)))) fail('catalog')
      break
    case 'speakingTopic':
      if (!matches(value.topic?.oral_materials_id)) fail('identity')
      break
    case 'writingJijingTask1':
    case 'writingJijingTask2':
    case 'writingGeneralTask2':
      if (!writingRows(value).every(row => sourceId(row.paper_id || row.id))) fail('catalog')
      break
    default: fail('unsupported')
  }
}
