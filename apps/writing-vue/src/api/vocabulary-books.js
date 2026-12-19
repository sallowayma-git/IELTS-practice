import { invokeData } from './tauri-bridge.js'

export const listBooks = () => invokeData('vocab_books')
export const listBookUnits = (bookId) => invokeData('vocab_book_units', { bookId })
export const listBookMemberIds = (bookId, unitId) =>
  invokeData('vocab_book_member_ids', { bookId, unitId: unitId || null })
export const listBookWords = (bookId, unitId, limit, offset) =>
  invokeData('vocab_book_words', { bookId, unitId: unitId || null, limit, offset })

export const initializeCoreVocabulary = () => invokeData('vocab_initialize_core', {}, { allowNull: true })
export const generateVocabularyStory = terms => invokeData('vocab_generate_story', { terms })
export async function loadWordbookAnswerSummary(listId) {
  return await invokeData('vocab_wordbook_answer_summary', { listId }) || []
}

/** Imported source details per list and word: `[{ listId, itemId, metadata }]`. */
export const listVocabularyMetadata = () => invokeData('vocab_list_metadata')

export const restoreVocabularyProgress = progress => invokeData('vocab_restore_progress', { progress })
export const mergeVocabularyWordList = (listId, entries, newListTitle) =>
  invokeData('vocab_merge_wordlist', { listId, entries, newListTitle })

export const recordListeningSpelling = (attemptId, entries) =>
  invokeData('vocab_record_listening_spelling', { attemptId, entries })

export const removeCapturedVocabItems = (listId, itemId = null) =>
  invokeData('vocab_remove_list_items', { listId, itemId })
