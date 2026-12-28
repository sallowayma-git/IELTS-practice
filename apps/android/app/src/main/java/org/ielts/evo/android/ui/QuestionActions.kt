package org.ielts.evo.android.ui

import org.ielts.evo.android.domain.QuestionGroup

/** The same answer controls serve reading and independent mistake retries. */
interface QuestionActions {
    fun answer(questionId: String, value: String)
    fun focusQuestion(questionId: String)
    fun selectMany(group: QuestionGroup, value: String)
    fun mark(questionId: String)
}
