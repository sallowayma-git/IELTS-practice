// Runs only inside the separate, same-origin product window. No cookies,
// credentials, signing implementation or generic local IPC cross this boundary.
function startIdictationRead(slot, operation, input) {
  const origin = 'https://www.idictation.cn'
  const allowed = {
    readingCatalog: sourceLists.combined,
    listeningCatalog: sourceLists.combined,
    listeningJijingCatalog: sourceLists.listeningJijingCatalog,
    writingCatalog: sourceLists.combined,
    writingJijingTask1: sourceLists.writingJijingTask1,
    writingJijingTask2: sourceLists.writingJijingTask2,
    writingGeneralTask2: sourceLists.writingGeneralTask2,
    writingExtraPrompt: null,
    speakingPart1: sourceLists.speakingPart1,
    speakingPart2: sourceLists.speakingPart2,
    speakingTopic: null,
    readingExam: null,
    listeningExam: null,
    listeningJijingExam: null,
    listeningJijingPart: null,
    writingExam: null,
    readingSubmit: readingSubmitPath,
    account: sourceLists.account,
    books: sourceLists.books,
    chapters: sourceLists.chapters,
    words: sourceLists.words,
    mistakeWords: '/api/study/lexicon/v1/error/list',
    synonymBooks: sourceLists.synonymBooks,
    synonymChapters: sourceLists.synonymChapters,
    synonymChapter: sourceLists.synonymChapter,
    readerCatalog: sourceLists.readerCatalog,
    readerDocument: '/api/study/reader/v1/documents/show',
    readerCollections: '/api/study/reader/v1/sentences/collections/list',
    readerBookmark: '/api/study/reader/v1/sentences/bookmarks/set',
    readerProgress: '/api/study/reader/v1/progress/save',
    readerCompletion: '/api/study/reader/v1/progress/completion/set',
    readerAnnotationSave: '/api/study/reader/v1/annotations/save',
    readerAnnotationDelete: '/api/study/reader/v1/annotations/delete',
    articleChapters: sourceLists.chapters,
    articleDocument: '/api/study/article/v1/list',
    articleCollections: '/api/study/article/v2/collect/list',
    articleMark: 'api/study/article/v1/practice/biaoji/result',
    articleCollect: null,
    articleAudio: null,
    articleCloze: null,
    articleSentenceScore: null,
    articleDictationSave: '/api/study/article/v1/practice/result',
    trainingWords: '/api/study/lexicon/v1/list',
    trainingDictionary: '/api/notice/diy-string/2',
    trainingPreferences: sourceLists.account,
    trainingAnswer: '/api/study/lexicon/v1/practice/result',
    trainingAudio: null,
    trainingFinish: '/api/study/lexicon/v1/chapter/list',
    trainingMastery: '/api/study/lexicon/v1/mastery/short-term/count'
  }
  if (window.top !== window || location.origin !== origin || !Object.hasOwn(allowed, operation)) return false
  if (document.readyState === 'loading') return 'loading'
  const loadChart = async raw => {
    const limit = 3 * 1024 * 1024
    const validTypes = ['image/png', 'image/jpeg', 'image/webp']
    const invalid = () => { throw {atlasCode:'writingImage'} }
    const asDataUrl = (type, bytes) => {
      const starts = pattern => bytes.length >= pattern.length && pattern.every((value, index) => bytes[index] === value)
      const isPng = starts([137,80,78,71,13,10,26,10])
      const isJpeg = starts([255,216,255])
      const isWebp = starts([82,73,70,70]) && [87,69,66,80].every((value,index)=>bytes[index+8]===value)
      if (!(type === 'image/png' && isPng || type === 'image/jpeg' && isJpeg || type === 'image/webp' && isWebp)) invalid()
      let binary = ''
      for (let i=0;i<bytes.length;i+=8192) binary += String.fromCharCode(...bytes.subarray(i,i+8192))
      return 'data:'+type+';base64,'+btoa(binary)
    }
    const direct = /^data:(image\/(?:png|jpeg|webp));base64,([A-Za-z0-9+/=]+)$/.exec(raw)
    if (direct) {
      if (direct[2].length > Math.ceil(limit / 3) * 4) invalid()
      return asDataUrl(direct[1], Uint8Array.from(atob(direct[2]), ch => ch.charCodeAt(0)))
    }
    if (!raw.startsWith('https://') && !(raw.startsWith('/') && !raw.startsWith('//'))) invalid()
    const target = new URL(raw, origin)
    const pathname = decodeURIComponent(target.pathname)
    // A media URL comes only from the official paper reply. Do not follow
    // redirects or interpret API paths and other hosts as chart locations.
    if (target.origin !== origin || target.username || target.password || target.hash ||
        /[\\%]/.test(pathname) || pathname.split('/').some(part => part === '..') ||
        /^\/api(?:\/|$)/i.test(pathname) || !/\.(?:png|jpe?g|webp)$/i.test(pathname)) invalid()
    const response = await fetch(target.href, { credentials:'same-origin', redirect:'error', signal:controller.signal })
    ensureActive()
    const type = response.headers.get('content-type')?.split(';')[0]?.trim().toLowerCase()
    if (!response.ok || !validTypes.includes(type) || !response.body ||
        Number(response.headers.get('content-length')) > limit) invalid()
    const chunks = []
    const reader = response.body.getReader()
    let size = 0
    try {
      for (;;) {
        const {done,value} = await reader.read()
        if (done) break
        size += value.byteLength
        if (size > limit) invalid()
        chunks.push(value)
      }
    } finally {
      if (size > limit) await reader.cancel().catch(()=>{})
      reader.releaseLock()
    }
    const bytes = new Uint8Array(size)
    let offset = 0
    for (const chunk of chunks) { bytes.set(chunk, offset); offset += chunk.byteLength }
    return asDataUrl(type, bytes)
  }
  const project = value => {
    const source = projectIdictationSource(operation, value)
    if (source !== undefined) return source
    if (operation === 'readerAnnotationSave') return {
      ...pick(value,['id','client_key','kind','note','lock_version']),
      anchor_segments:Array.isArray(value.anchor_segments)
        ? value.anchor_segments.map(segment => pick(segment,['block_key','start','end','quote'])) : []
    }
    if (operation === 'readerAnnotationDelete') return true
    if (operation === 'readerProgress') return pick(value, ['lock_version'])
    if (operation === 'readerCompletion') return pick(value, ['document_id','completed','completed_at'])
    if (operation === 'readerBookmark') {
      if (value?.collected !== input.collected ||
          (value.collected && (!value.annotation?.id || value.annotation.kind !== 'bookmark'))) throw {atlasCode:'request'}
      return value.collected
    }
    if (operation === 'articleMark' || operation === 'articleCollect') return true
    if (operation === 'articleCloze' || operation === 'articleSentenceScore' || operation === 'articleDictationSave') return value
    if (operation === 'writingExam' || operation === 'writingExtraPrompt') return value
    if (operation === 'readingSubmit') return null
    if (operation === 'mistakeWords') return {
      ...pick(value, ['current_page', 'per_page', 'last_page', 'total']),
      data: value.data.map(row => ({
        ...pick(row, ['id', 'user_id', 'is_delete']),
        lexicon: row.lexicon == null ? null : pick(row.lexicon, ['id', 'word', 'translate', 'phonetic_transcription', 'example'])
      }))
    }
    if (operation === 'trainingPreferences') return { id:value.id, config:pick(value.config,
      ['is_check_size','word_wrong_word_cycle','wrong_wrong_word_cycle','phonetic_type','play_speed']) }
    if (operation === 'trainingDictionary') return { string:value.string }
    if (operation === 'trainingFinish') {
      const chapter=value[0]
      if (!chapter || !Object.hasOwn(chapter,'accuracy')) throw {atlasCode:'request'}
      return pick(chapter,['accuracy','generate_stories_number'])
    }
    if (operation === 'trainingMastery') return pick(value,['short_term_count'])
    if (operation === 'trainingAnswer' || operation === 'trainingAudio' || operation === 'articleAudio') return value
    if (operation === 'articleDocument') {
      const completed = new Set(Array.isArray(value.existing_id) ? value.existing_id.map(String) : [])
      return {
        ...pick(value,['total','sentence_mode','canonical_g_id','canonical_c_id','last_key_jingting','existing_id_jingting','last_key','resume_article_id']),
        data:value.data.map(row => {
          const saved = row.practice_state ? row.practice_state.status === 'completed' : completed.has(String(row.id))
          return {
            ...pick(row,['id','g_id','c_id','ac_id','content','translate','grammar_analysis','start_time','end_time','end_time_new',
              'subtitle_alignment_details','long_article_id','short_article_ids','is_answer_sentence','cloze_details','split_audio_url_new','split_audio_url','phonetic']),
            markChoice:row.jingting_state?.choice ?? row.choice,
            markCompleted:row.jingting_state == null ? null : row.jingting_state.status === 'completed',
            collected:Boolean(row.article_content_collect) || Number(row.is_collection) === 1,
            dictation:saved ? {answer:row.error_article ?? '', accuracy:row.practice_state?.accuracy ?? null} : undefined
          }
        })
      }
    }
    if (operation === 'articleCollections') return {
      ...pick(value,['current_page','per_page','last_page','total']),
      data:value.data.map(row=>({
        ...pick(row,['id','user_id']),
        article_content:row.article_content == null ? null : pick(row.article_content,[
          'id','content','translate','start_time','end_time','split_audio_url_new','split_audio_url','phonetic'
        ])
      }))
    }
    if (operation === 'readerCollections') return {
      ...pick(value, ['page','total','page_size']),
      items: value.items.map(row => ({
        available:row.available,
        document:pick(row.document,['id','title','subject']),
        sentence:pick(row.sentence,['id','document_version_id','text','translation'])
      }))
    }
    if (operation === 'readerDocument') {
      const anchor = (block, start, end, quote) => JSON.stringify([block,start,end,quote])
      const annotations = (Array.isArray(value.annotations) ? value.annotations : [])
        .filter(item => item && item.available !== false)
      const bookmarks = new Set(annotations.filter(item => item.kind === 'bookmark')
        .flatMap(item => (Array.isArray(item.anchor_segments) ? item.anchor_segments : []).map(segment =>
          anchor(segment.block_key,segment.start,segment.end,segment.quote))))
      const bookmarked = bookmarks.size ? value.blocks.flatMap(block => block.sentences.filter(sentence =>
        bookmarks.has(anchor(block.block_key,sentence.start_offset,sentence.end_offset,
          block.text.slice(sentence.start_offset,sentence.end_offset)))).map(sentence => sentence.id)) : []
      return {
      document: pick(value.document, ['id', 'provider', 'subject', 'source_type', 'source_id',
        'book_number', 'test_number', 'part_number', 'track']),
      version: pick(value.version, ['id', 'document_id', 'version_no', 'title', 'language',
        'word_count', 'reading_seconds', 'sentence_count', 'content_hash', 'formatter_version']),
      blocks: value.blocks.map(block => ({
        ...pick(block, ['id', 'document_version_id', 'block_key', 'type', 'sort', 'label', 'text']),
        sentences: block.sentences.map(row => pick(row, ['id', 'document_version_id', 'block_id',
          'sentence_key', 'sort', 'start_offset', 'end_offset', 'translation', 'grammar_analysis', 'cues']))
      })),
      media: value.media.map(row => pick(row, ['id', 'kind', 'url'])),
      bookmarked,
      sentenceAnnotations: annotations.filter(item => ['highlight','note'].includes(item.kind)
        && item.anchor_segments?.length === 1).map(item => ({
          ...pick(item,['id','client_key','kind','note','lock_version']),
          anchor:item.anchor_segments[0] ? pick(item.anchor_segments[0],['block_key','start','end','quote']) : null
        })),
      progress: value.progress ? pick(value.progress,['block_key','text_offset','lock_version']) : null,
      completedAt: value.completed_at ?? null
      }
    }
    if (operation === 'trainingWords') return { total:value.total, existing_id:value.existing_id,last_key:value.last_key,
      data:value.data.map(row=>pick(row,['id','g_id','c_id','word','translate','phonetic_transcription',
        'various_words','spelling_combinations','error_options','is_proficient','phonetic-m','phonetic-y',
        'word_audio_url','answer_sentence_audio_url'])) }
    throw {atlasCode:'format'}
  }
  const controller = new AbortController()
  const stream = window.__atlasSource
  const generation = stream?.generation()
  let fromStream = false
  stream?.exclude(controller.signal)
  const state = { ready: false, cancel: () => controller.abort() }
  Object.defineProperty(window, slot, { value: state, configurable: true })
  if (operation === 'articleAudio') {
    window.__atlasArticleAudioRequest?.cancel()
    window.__atlasArticleAudioRequest={sessionId:input.sessionId,cancel:state.cancel}
    if(window.__atlasArticleStoppedSession===input.sessionId||window.__atlasArticlePausedSession===input.sessionId)controller.abort()
  }
  if (operation === 'trainingAudio') {
    window.__atlasVocabularyAudioRequest?.cancel()
    window.__atlasVocabularyAudioRequest = {sessionId:input.sessionId,cancel:state.cancel}
    if (window.__atlasVocabularyStoppedSession === input.sessionId) controller.abort()
  }
  const ensureActive = () => {
    if (controller.signal.aborted || window[slot] !== state || location.origin !== origin) throw { atlasCode: 'cancelled' }
    if (operation !== 'account' && stream?.generation() !== generation) throw {atlasCode:'account'}
  }
  // The HMAC key ships in the product entry; read it once per page load and
  // fall back to the last known key if the signer shape is not found.
  const signingKey = async () => {
    const entry = [...document.querySelectorAll('script[type="module"][src]')]
      .map(script => script.src).find(src => src.startsWith(origin + '/assets/'))
    const cached = window.__atlasIdictationSigning
    if (cached && cached.entry === entry) return cached.key
    let key = null
    if (entry) {
      try {
        const response = await fetch(entry, { credentials: 'same-origin', cache: 'force-cache' })
        if (response.ok) key = idictationSigningKey(await response.text())
      } catch {}
      ensureActive()
    }
    key ??= IDICTATION_FALLBACK_KEY
    window.__atlasIdictationSigning = { entry, key }
    return key
  }
  // Same wire format as the product's own POST helper: nulls dropped,
  // api_key/timestamp/nonce/sign added, session cookie + XSRF header.
  const post = async ({ url, data }) => {
    const body = Object.fromEntries(Object.entries(data ?? {}).filter(([, value]) => value != null))
    Object.assign(body, { api_key: encodeURIComponent(url), timestamp: Math.floor(Date.now() / 1000),
      nonce: Math.random().toString(36).slice(2, 12) })
    body.sign = await idictationSign(body, await signingKey())
    ensureActive()
    const headers = { 'Content-Type': 'application/json', Accept: 'application/json' }
    const xsrf = /(?:^|;\s*)XSRF-TOKEN=([^;]*)/.exec(document.cookie || '')
    if (xsrf) headers['X-XSRF-TOKEN'] = decodeURIComponent(xsrf[1])
    if (operation === 'readingSubmit' && url === allowed.readingSubmit && input.awaitDispatch === true) {
      // Rust records that the outcome is now uncertain before granting this
      // one-shot permit. Closing the window during account checks sends nothing.
      await new Promise((resolve, reject) => {
        controller.signal.addEventListener('abort', () => reject({ atlasCode: 'cancelled' }), { once: true })
        state.dispatch = () => {
          delete state.dispatch
          resolve()
        }
      })
      ensureActive()
      state.dispatched = true
    }
    if (operation === 'readingSubmit' && url === allowed.readingSubmit) stream?.invalidateReading()
    const response = await fetch(new URL(url, origin + '/').href, {
      method: 'POST', credentials: 'same-origin', redirect: 'error', cache: 'no-store',
      headers, body: JSON.stringify(body), signal: controller.signal
    }).catch(() => { throw {atlasCode:'network'} })
    ensureActive()
    const payload = await response.json().catch(() => null)
    ensureActive()
    if (response.status === 401 || payload?.status === 401) stream?.reset()
    if (!response.ok) throw { status: response.status, values: payload?.values }
    if (!payload || typeof payload.status !== 'number') throw {atlasCode:'format'}
    if (payload?.status !== 0) throw { status: Number(payload?.status) || 502, values: payload?.values }
    if (url === allowed.account) {
      stream?.requireLiveAccount()
      stream?.confirm(payload.values?.id)
    }
    return payload.values
  }
  async function writingPrompt(content, rawImage, requireChart) {
    const prompt = expandPrompt(content)
    let image = null
    if (prompt.images.some(src => !src)) throw {atlasCode:'writingImage'}
    const media = [...new Set([String(rawImage || '').trim(), ...prompt.images].filter(Boolean))]
    if (media.length !== 0 || requireChart) {
      if (media.length !== 1) throw {atlasCode:'writingImage'}
      // The host fetches only the observed public PNG bucket, without site credentials.
      if (requireChart &&
          media[0].startsWith('https://xxf-audio.oss-cn-beijing.aliyuncs.com/')) {
        return {prompt:prompt.text, chartUrl:media[0]}
      }
      try { image = await loadChart(media[0]) } catch { throw {atlasCode:'writingImage'} }
    }
    return {prompt:prompt.text,image}
  }
  async function read(observed) {
    if (operation === 'account') return post({url:allowed.account, data:{}})
    if (academicCatalogs.includes(operation)) {
      const value = await post({url:allowed[operation], data:{with_practice_summary:1}})
      stream?.catalog(value, operation)
      return value
    }
    if (['synonymChapters', 'synonymChapter'].includes(operation)) {
      const field = operation === 'synonymChapters' ? 'book_id' : 'chapter_id'
      if (!Number.isSafeInteger(input[field]) || input[field] <= 0) throw { atlasCode: 'request' }
      return post({ url: allowed[operation], data: { [field]: input[field] } })
    }
    if (operation === 'synonymBooks') return post({ url: allowed[operation], data: {} })
    if (operation === 'articleAudio') return startArticleAudio(input,controller.signal,state)
    const sentenceScore = () => {
      const value = idictationSentenceScore(input.reference, input.answer)
      if (typeof value !== 'string' || !/^(?:0\.\d{2}|1\.00)$/.test(value)) throw {atlasCode:'request'}
      return value
    }
    if (operation === 'articleSentenceScore') return sentenceScore()
    if (operation === 'articleCloze') {
      const segments = idictationCloze(input.sentence, input.categories)
      if (!Array.isArray(segments) || segments.length > 600) throw {atlasCode:'request'}
      return segments.map(segment => pick(segment, ['text','blank','id']))
    }
    if (operation === 'trainingAnswer' || operation === 'trainingFinish' || operation === 'readingSubmit' ||
        operation === 'articleMark' || operation === 'articleCollect' || operation === 'articleDictationSave' ||
        operation === 'readerBookmark' || operation === 'readerProgress' || operation === 'readerCompletion' ||
        operation === 'readerAnnotationSave' || operation === 'readerAnnotationDelete') {
      const account = await post({url:allowed.account,data:{}})
      ensureActive()
      if (!input.expectedOwner || String(account.id)!==input.expectedOwner) throw {atlasCode:'account'}
    }
    if (operation === 'readerBookmark') {
      const {document_id,version_id,sentence_id,collected} = input
      return post({url:allowed.readerBookmark,data:{document_id,version_id,sentence_id,collected}})
    }
    if (operation === 'readerProgress') {
      const {document_id,block_key,text_offset,lock_version} = input
      return post({url:allowed.readerProgress,data:{document_id,block_key,text_offset,lock_version}})
    }
    if (operation === 'readerCompletion') {
      return post({url:allowed.readerCompletion,data:{document_id:input.document_id,completed:true}})
    }
    if (operation === 'readerAnnotationSave' || operation === 'readerAnnotationDelete') {
      return post({url:allowed[operation],data:input.request})
    }
    if (operation === 'articleDictationSave') {
      const score = sentenceScore()
      await post({url:allowed.articleDictationSave,data:{
        key:input.key,article_id:input.articleId,type:score==='1.00'?'success':'fail',error_word:input.answer
      }})
      return score
    }
    if (operation === 'articleMark') {
      return post({url:allowed.articleMark,data:{article_id:input.articleId,choice:input.choice,key:input.key}})
    }
    if (operation === 'articleCollect') {
      if (!/^[1-9]\d{0,14}$/.test(String(input.articleId))) throw {atlasCode:'request'}
      // The no-notes product action supplies no body.
      return post({url:'/api/study/article/v1/collect/add/'+input.articleId})
    }
    if (['readingExam','listeningExam','listeningJijingExam','listeningJijingPart'].includes(operation)) {
      if (!/^[1-9]\d{0,14}$/.test(input.testId)) throw {atlasCode:'request'}
      return post({url:sourcePapers[operation]+input.testId,data:{}})
    }
    if (operation === 'speakingTopic') {
      if (!/^[1-9]\d{0,14}$/.test(input.topicId)) throw {atlasCode:'request'}
      return post({url:sourcePapers.speakingTopic+input.topicId,data:{}})
    }
    if (operation === 'writingExam') {
      if (!/^[1-9]\d{0,14}$/.test(input.testId) || !['task1','task2'].includes(input.task)) throw {atlasCode:'request'}
      const result = observed ?? await post({url:sourcePapers.writingExam+input.testId,data:{}})
      ensureActive()
      const part = input.task === 'task1' ? result.xiaozuowen : result.dazuowen
      if (!part || String(result.test_id) !== input.testId ||
          result.book_id !== input.bookId || part.paper_id !== input.paperId) throw {atlasCode:'request'}
      return {testId:result.test_id,bookId:result.book_id,paperId:part.paper_id,
        ...await writingPrompt(part.content,part.img_url || part.image_url,input.task === 'task1')}
    }
    if (operation === 'writingExtraPrompt') {
      const prefix = {general:'xiezuo-g-zhenti',jijing:'xiezuo-jijing'}[input.bank]
      if (!prefix || !['task1','task2'].includes(input.task)) throw {atlasCode:'request'}
      let material = input.inline
      if (!material?.content) {
        if (!/^[1-9]\d{0,14}$/.test(String(input.testId))) throw {atlasCode:'request'}
        const response = await post({url:'/api/study/'+prefix+'/v1/test/show/'+input.testId,data:{}})
        ensureActive()
        const result = response.values ?? response
        const part = input.task === 'task1' ? result.xiaozuowen : result.dazuowen
        if (!part || Number(part.paper_id || part.id) !== input.paperId ||
            (result.test_id != null && Number(result.test_id) !== input.testId)) throw {atlasCode:'request'}
        material = writingContent(part)
      }
      return writingPrompt(material.content,material.image,input.task === 'task1')
    }
    if (operation === 'readingSubmit') {
      const response = await post({url:allowed.readingSubmit,data:input.request})
      if (response?.submissionState === 'rejected_before_write') throw { values: response }
      return response
    }
    if (operation === 'trainingFinish') return post({url:allowed.trainingFinish,data:input.request})
    if (operation === 'trainingAudio') {
      window.__atlasVocabularyAudio?.pause()
      const audio = new Audio()
      window.__atlasVocabularyAudio = audio
      audio.atlasSessionId = input.sessionId
      controller.signal.addEventListener('abort',()=>{
        if (!state.keepAudio && window.__atlasVocabularyAudio===audio) {audio.pause();audio.src=''}
      },{once:true})
      audio.src = input.url
      audio.playbackRate = input.speed
      return new Promise((resolve,reject)=>{
        controller.signal.addEventListener('abort',()=>reject({atlasCode:'cancelled'}),{once:true})
        audio.play().then(()=>resolve({playing:true}),reject)
      })
    }
    if (operation === 'trainingAnswer') {
      const foldSpelling = idictationFoldSpelling
      const normalizeNumbers = idictationNormalizeNumbers
      const list = value => {
        if (Array.isArray(value)) return value
        if (typeof value !== 'string' || !value.trim()) return []
        try { const parsed=JSON.parse(value);return Array.isArray(parsed)?parsed:[] } catch { return [value] }
      }
      const reverse=Object.fromEntries(Object.entries(input.dictionary).map(([key,value])=>[value.toLowerCase(),key]))
      const normalize=value=>foldSpelling(normalizeNumbers(String(value||'').replace(/,/g,''),input.dictionary,reverse),input.word.word.includes(' '))
      const spellings=list(input.word.spelling_combinations)
      const variants=list(spellings.length>1?spellings:input.word.various_words).filter(v=>v!=null&&v!=='')
      const fold=value=>input.ignoreCase?value.toLowerCase():value
      const typed=fold(normalize(input.typed)), expected=fold(normalize(input.word.word))
      const correct=input.choiceCorrect == null
        ? Boolean(typed===expected || typed && variants.map(v=>fold(normalize(v))).includes(typed))
        : input.choiceCorrect === true
      const body={...input.request,type:correct?'success':'fail'}
      if (!correct) body.error_word=input.choiceCorrect == null?input.typed:''
      if (input.cycle) body.if_learned=correct&&!input.hasFuture?1:0
      return post({url:allowed.trainingAnswer,data:body}).then(()=>({correct}))
    }
    return post({ url: allowed[operation], data: input })
  }
  async function resolveSource() {
    // Only the initial reading open may use observed practice state. Saving and
    // reconciling a round always fetch the latest record. Writing validates its
    // paper grant and resolves the chart inside read() on either path.
    const canObserve = sourceDirectories.has(operation) || Object.hasOwn(sourcePapers, operation)
      || Object.hasOwn(sourceLists, operation)
    const fresh = (operation === 'account' || operation === 'readingExam') && input.fromPage !== true
    let observed
    if (stream && canObserve && !fresh) {
      await stream.wait(operation, input)
      ensureActive()
      observed = stream.take(operation, input)
      fromStream = observed !== undefined
      if (fromStream && operation !== 'writingExam') return observed
      if (!fromStream) stream.requireLiveAccount()
    }
    const value = await read(observed)
    ensureActive()
    try { return project(value) }
    catch (error) {
      if (canObserve && !error?.atlasCode) throw {atlasCode:'format'}
      throw error
    }
  }
  resolveSource().then(projected => {
    ensureActive()
    if (operation === 'account' && projected.id == null) throw { status: 401 }
    if (operation === 'account' && stream?.consumeReset()) projected.sessionChanged = true
    state.result = { ok: true, value: projected }
  }).catch(error => {
    const status = Number(error?.status)
    state.result = { ok: false, error: state.dispatched && error?.values?.submissionState === 'rejected_before_write' ? 'readingRejected'
      : [403, 429, 468].includes(status) ? 'restricted'
      : status >= 500 && status <= 599 ? 'service'
      : error?.atlasCode === 'network' ? 'network'
      : error?.atlasCode === 'format' ? 'format'
      : status === 401 || /^\/login(?:\/|$)/.test(location.pathname || '') ? 'expired'
      : error?.atlasCode === 'account' ? 'account'
      : ['readerProgress','readerAnnotationSave','readerAnnotationDelete'].includes(operation) &&
        error?.values?.code === 'CONFLICT' ? 'readerConflict'
      : error?.atlasCode === 'cloze' ? 'cloze'
      : error?.atlasCode === 'writingImage' ? 'writingImage' : 'request' }
  }).finally(() => {
    if (stream && state.result) {
      state.result.fromStream = fromStream
      state.result.sourceIssues = stream.diagnostic()
    }
    state.ready = true
    if (window.__atlasVocabularyAudioRequest?.cancel===state.cancel) delete window.__atlasVocabularyAudioRequest
    if (window.__atlasArticleAudioRequest?.cancel===state.cancel) delete window.__atlasArticleAudioRequest
  })
  return true
}
