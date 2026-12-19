import { invoke as tauriInvoke } from '@tauri-apps/api/core'
import { isLanMode, lanRefusalMessage } from '@/utils/lan-mode.js'
import { t } from '../i18n/index.js'

// idictation runs in a hidden desktop window and plays through the computer's
// speakers: on the tablet every call fails at once, with the usual error shape,
// so saved idictation items open into the existing error states.
function invoke(command, args) {
  if (!isLanMode()) return tauriInvoke(command, args)
  return Promise.reject(Object.assign(new Error(lanRefusalMessage()), { code: 'lan.forbidden', retryable: false }))
}

export const isIdictationMaterial = id => String(id || '').startsWith('idictation-material-')
export const isIdictationArticle = id => String(id || '').startsWith('idictation-article-')
export const isIdictationReading = id => String(id || '').startsWith('idictation-reading-')
export const isIdictationListeningPreview = id => String(id || '').startsWith('idictation-listening-preview-')

export const idictation = {
  readingCatalog: () => invoke('idictation_reading_catalog'),
  openReading: (testId, assetId = null) => invoke('idictation_reading_open', { testId, assetId }),
  readingState: (assetId, attemptId = null) => invoke('idictation_reading_state', { assetId, attemptId }),
  saveReading: cmd => invoke('idictation_reading_save', { cmd }),
  submitReading: async cmd => {
    try {
      return await invoke('idictation_reading_submit', { cmd })
    } catch (failure) {
      if (failure === 'idictation.reading.rejected') throw new Error(t('providers.idictation.reading-rejected'))
      throw failure
    }
  },
  readingReview: (assetId, attemptId) => invoke('idictation_reading_review', { assetId, attemptId }),
  listeningCatalog: (bank = 'academic') => invoke('idictation_listening_catalog', { bank }),
  openListening: (testId, bank = 'academic', paperId = null) => invoke('idictation_listening_open', { testId, bank, paperId }),
  listeningPayload: assetId => invoke('idictation_listening_payload', { assetId }),
  writingCatalog: (bank = 'academic', task = null) => invoke('idictation_writing_catalog', { bank, task }),
  importWriting: (testId, task, bank = 'academic') => invoke('idictation_writing_import', { testId, task, bank }),
  speakingCatalog: selection => invoke('idictation_speaking_catalog', { selection }),
  openSpeaking: topicId => invoke('idictation_speaking_open', { topicId }),
  importMistakes: () => invoke('idictation_import_mistakes'),
  openLogin: () => invoke('idictation_open_login'),
  connect: () => invoke('idictation_connect'),
  disconnect: () => invoke('idictation_disconnect'),
  books: scope => invoke('idictation_books', { scope }),
  chapters: bookId => invoke('idictation_chapters', { bookId }),
  syncChapter: (bookId, chapterId) => invoke('idictation_sync_chapter', { bookId, chapterId }),
  synonymBooks: () => invoke('idictation_synonym_books'),
  synonymChapters: bookId => invoke('idictation_synonym_chapters', { bookId }),
  synonymChapter: chapterId => invoke('idictation_synonym_chapter', { chapterId }),
  readerCatalog: (track, book, page) => invoke('idictation_reader_catalog', { track, book, page }),
  openReader: documentId => invoke('idictation_open_reader', { documentId }),
  readerPayload: assetId => invoke('idictation_reader_payload', { assetId }),
  readerBookmark: (assetId, sentenceId, collected) => invoke('idictation_reader_bookmark', { assetId, sentenceId, collected }),
  readerProgress: (assetId, action) => invoke('idictation_reader_progress', { assetId, action }),
  readerAnnotation: (assetId, sentenceId, action) => invoke('idictation_reader_annotation', { assetId, sentenceId, action }),
  readerCollections: (kind, page) => invoke('idictation_reader_collections', { kind, page }),
  openReaderCollection: key => invoke('idictation_open_reader_collection', { key }),
  trainingStart: (bookId,unitId,mode,resume) => invoke('idictation_training_start',{bookId,unitId,mode,resume}),
  trainingAnswer: (sessionId,promptId,typed,choice=null,skipMissing=false) => invoke('idictation_training_answer',{sessionId,promptId,typed,choice,skipMissing}),
  trainingAudio: (sessionId,promptId,sentence=false) => invoke('idictation_training_audio',{sessionId,promptId,sentence}),
  trainingFinish: (sessionId,promptId) => invoke('idictation_training_finish',{sessionId,promptId}),
  trainingClose: sessionId => invoke('idictation_training_close',{sessionId}),
  articleBooks:()=>invoke('idictation_article_books'),
  articleChapters:bookId=>invoke('idictation_article_chapters',{bookId}),
  openArticle:(chapterId,mode)=>invoke('idictation_open_article',{chapterId,mode}),
  articlePayload:assetId=>invoke('idictation_article_payload',{assetId}),
  articleCollections: page => invoke('idictation_article_collections', { page }),
  articleAudio:(sessionId,action,mediaId=null,value=null)=>invoke('idictation_article_audio',{sessionId,action,mediaId,value}),
  articleDictation: (sessionId, sentenceId, action) => invoke('idictation_article_dictation', { sessionId, sentenceId, action }),
  articleMark: (sessionId, sentenceId, choice) => invoke('idictation_article_mark', { sessionId, sentenceId, choice }),
  walkmanOpen: (bookId, unitId) => invoke('idictation_walkman_open', { bookId, unitId }),
}
