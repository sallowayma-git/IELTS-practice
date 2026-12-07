import { invokeCommand } from './tauri-bridge.js'

export const listBooks = () => invokeCommand('vocab_books')
export const listBookUnits = (bookId) => invokeCommand('vocab_book_units', { bookId })
export const listBookWords = (bookId, unitId, limit, offset) =>
  invokeCommand('vocab_book_words', { bookId, unitId: unitId || null, limit, offset })

export const initializeCoreVocabulary = () => invokeCommand('vocab_initialize_core')

/** Every list's review state: `[{ listId, itemId, review }]`. */
export const listVocabularyReviews = () => invokeCommand('vocab_list_reviews')

/** Imported source details per list and word: `[{ listId, itemId, metadata }]`. */
export const listVocabularyMetadata = () => invokeCommand('vocab_list_metadata')

export const restoreVocabularyProgress = progress => invokeCommand('vocab_restore_progress', { progress })
export const mergeVocabularyWordList = (listId, entries) => invokeCommand('vocab_merge_wordlist', { listId, entries })

export const recordListeningSpelling = (attemptId, entries) =>
  invokeCommand('vocab_record_listening_spelling', { attemptId, entries })

export const removeCapturedVocabItems = (listId, itemId = null) =>
  invokeCommand('vocab_remove_list_items', { listId, itemId })
