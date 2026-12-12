<template>
  <section class="vocab-management" aria-labelledby="vocab-management-title" @keydown.esc="handleEscape">
    <header class="management-head">
      <h2 id="vocab-management-title" ref="managementTitle" tabindex="-1">{{ modeTitle }}</h2>
      <button class="btn btn-secondary" type="button" :disabled="Boolean(mutating)" @click="exit">{{ t('vocabulary.back-to-settings') }}</button>
    </header>

    <CoreVocabularyCatalog v-if="tool === 'core'" :personal="allItems" @close="closeCore" />
    <VocabularyTraining v-else-if="tool === 'training'" :book-id="bookId" :unit-id="unitId"
      :mode="onlineMode" :resume="onlineResume" :title="unitTitle" @close="tool = ''" />
    <VocabularyWalkman v-else-if="tool === 'walkman'" :book-id="bookId" :unit-id="unitId"
      :title="unitTitle" @close="tool = ''" />
    <SynonymStudy v-else-if="tool === 'synonym'" @close="tool = ''" />
    <WordbookCards v-else-if="cardRound" :key="cardRound.id" v-bind="cardRound"
      ref="cardsPanel" :marking="Boolean(mutating)" @mark-pronunciation="markPronunciation"
      @changed="cardsChanged = true" @close="closeCards" />
    <WordbookStory v-else-if="storyTerms" :terms="storyTerms" @close="storyTerms = null" />
    <WordbookMistakes v-else-if="mistakeBookOpen" :title="scopeTitle" :list-id="studyListId" :words="scopedItems"
      @retry="practiceMistakes" @close="mistakeBookOpen = false" />
    <SynonymMatch v-else-if="matchRound" :pairs="matchRound" @close="matchRound = null" />
    <ReadingVocabularySources v-else-if="tool === 'reading-sources' && !loading && !loadError"
      :items="allItems" @close="tool = ''" @changed="refreshSourceItems" />
    <p v-else-if="tool === 'reading-sources' && loading" class="section-meta" role="status">{{ t('vocabulary.loading-reading-vocabulary') }}</p>
    <p v-else-if="tool === 'reading-sources'" class="inline-message inline-message-error" role="alert">{{ loadError }}</p>

    <template v-else>
      <section v-if="mode !== 'browse'" class="card management-tools" :aria-label="modeTitle">
        <button v-if="mode === 'import'" class="btn btn-secondary" type="button" :disabled="mutating" @click="importMistakes">
          {{ mutating === 'mistakes' ? t('vocabulary.importing-missed-words') : t('vocabulary.import-idictation-mistakes') }}
        </button>
        <label v-if="mode === 'import'" class="btn btn-secondary file-import" :class="{ 'is-disabled': !canPickImport }">
          <input class="sr-only" type="file" accept=".json,.csv,.txt,.tsv,.xlsx,application/json,text/plain,text/csv"
            :aria-label="t('vocabulary.import-vocabulary-file')" :disabled="!canPickImport" @change="importFile">
          {{ t('vocabulary.import-vocabulary-file') }}
        </label>
        <label v-if="mode === 'import'" class="btn btn-secondary file-import" :class="{ 'is-disabled': Boolean(mutating || loading) }">
          <input class="sr-only" type="file" accept=".json,application/json" :aria-label="t('vocabulary.restore-learning-progress')"
            :disabled="Boolean(mutating || loading)" @change="prepareProgressRestore">
          {{ t('vocabulary.restore-learning-progress') }}
        </label>
        <button v-if="mode === 'export'" class="btn btn-secondary" type="button" :disabled="loading || Boolean(loadError || mutating) || !canExportProgress"
          :title="canExportProgress ? undefined : t('vocabulary.choose-a-local-list-with-words')" @click="exportProgress">{{ t('vocabulary.export-learning-progress') }}</button>
        <button v-if="mode === 'export'" class="btn btn-secondary" type="button" :disabled="loading || Boolean(loadError || mutating) || !scopedItems.length" @click="exportWordList">{{ t('vocabulary.share-this-list') }}</button>
        <button v-if="mode === 'export'" class="btn btn-secondary" type="button" :disabled="loading || Boolean(loadError || mutating) || !rows.length" @click="exportWords">{{ t('vocabulary.export-filtered-results') }}</button>
      </section>

      <p v-if="actionError" class="inline-message inline-message-error" role="alert">{{ actionError }}</p>
      <p v-if="notice" class="inline-message inline-message-success" role="status">{{ notice }}</p>

      <details v-if="mode === 'import'" class="card manual-card">
        <summary>{{ t('vocabulary.create-a-custom-word-list') }}</summary>
        <form class="manual-form" @submit.prevent="createList">
          <label>{{ t('vocabulary.word-list-name') }}<input v-model.trim="listName" class="input" required maxlength="40" autocomplete="off"></label>
          <button class="btn btn-primary" type="submit" :disabled="Boolean(mutating || loading)">{{ t('vocabulary.create-list') }}</button>
        </form>
      </details>

      <details v-if="mode === 'import'" class="card manual-card">
        <summary>{{ t('vocabulary.add-a-word-manually') }}</summary>
        <form class="manual-form" @submit.prevent="addWord">
          <label>{{ t('vocabulary.word') }}<input v-model.trim="manualTerm" class="input" required maxlength="120" autocomplete="off"></label>
          <label>{{ t('vocabulary.definition') }}<input v-model.trim="manualMeaning" class="input" maxlength="800" autocomplete="off"></label>
          <button class="btn btn-primary" type="submit" :disabled="Boolean(mutating || loading)">{{ mutating === 'manual' ? t('vocabulary.saving') : t('vocabulary.add') }}</button>
        </form>
      </details>

      <details v-if="mode === 'import'" class="card manual-card">
        <summary>{{ t('vocabulary.paste-wordlist') }}</summary>
        <form class="manual-form" @submit.prevent="stagePastedWords">
          <label>{{ t('vocabulary.paste-wordlist-help') }}
            <textarea v-model="pastedWords" class="input" rows="5" required />
          </label>
          <button class="btn btn-secondary" type="submit" :disabled="!canPickImport">{{ t('vocabulary.preview-pasted-words') }}</button>
        </form>
      </details>

      <section class="card word-browser" :aria-label="t('vocabulary.word-lists')">
        <p v-if="mode !== 'browse'" class="section-meta">{{ mode === 'export' ? t('vocabulary.choose-a-list-to-export-progress-from') : t('vocabulary.choose-the-destination-list-for-imports-and') }}</p>
        <header class="list-head">
          <div>
            <h3>{{ scopeTitle }} <span class="section-meta">{{ rows.length }} {{ t('vocabulary.words-2') }}</span></h3>
            <p class="section-meta">{{ t('vocabulary.studied') }} {{ listStats.learned }} {{ t('vocabulary.mastered') }} {{ listStats.mastered }} {{ t('vocabulary.due') }} {{ listStats.due }}</p>
          </div>
          <div v-if="mode === 'browse'" class="management-controls">
            <button class="btn btn-secondary btn-sm" type="button" :disabled="loading" @click="tool = 'core'">{{ t('vocabulary.view-core-vocabulary') }}</button>
            <button class="btn btn-secondary btn-sm" type="button" @click="tool = 'synonym'">{{ t('vocabulary.synonyms') }}</button>
            <button class="btn btn-secondary btn-sm" type="button" :disabled="loading" @click="tool = 'reading-sources'">{{ t('vocabulary.reading-vocabulary-sources') }}</button>
            <button v-if="canEditScope && scopedItems.length" class="btn btn-ghost btn-sm" type="button"
              :disabled="Boolean(mutating)" @click="askClearList">{{ t('vocabulary.clear-this-list') }}</button>
            <button class="btn btn-primary" type="button" :disabled="loading || Boolean(loadError || mutating) || !canStudy" @click="emit('study', scopedItems, scopeTitle, studyListId)">{{ t('vocabulary.study-this-list') }}</button>
            <button class="btn btn-secondary" type="button" :disabled="loading || Boolean(loadError || mutating) || !scopedItems.length"
              @click="emit('dictate', { id: studyListId, title: scopeTitle })">{{ t('vocabulary.dictate-this-list') }}</button>
          </div>
        </header>
        <div class="management-controls">
          <select v-model="scope" class="input" :aria-label="t('vocabulary.choose-a-vocabulary-book-2')" :disabled="Boolean(mutating)" @change="changeScope">
            <optgroup :label="t('vocabulary.local-categories')">
              <option v-for="entry in scopes" :key="entry.id" :value="entry.id">{{ entry.title }}（{{ listCounts[entry.id] }}）</option>
            </optgroup>
            <optgroup v-if="namedLists.length" :label="t('vocabulary.my-word-lists')">
              <option v-for="list in namedLists" :key="list.id" :value="list.id">{{ dictationListTitle(list) }}（{{ listCounts[list.id] || 0 }}）</option>
            </optgroup>
            <optgroup v-if="books.length" :label="t('vocabulary.synced-vocabulary-books')">
              <option v-for="book in books" :key="book.id" :value="'book:' + book.id">{{ book.title }}（{{ book.wordCount }}）</option>
            </optgroup>
          </select>
          <select v-if="bookId" v-model="unitId" class="input" :aria-label="t('vocabulary.choose-chapters')" :disabled="Boolean(mutating)" @change="changeUnit">
            <option value="">{{ t('vocabulary.all-chapters') }}</option>
            <option v-for="unit in units" :key="unit.id" :value="unit.id">{{ unit.title }}（{{ unit.wordCount }}）</option>
          </select>
          <select v-if="mode !== 'import'" v-model="status" class="input" :aria-label="t('vocabulary.review-status')" @change="page = 0">
            <option value="all">{{ t('vocabulary.all-statuses') }}</option>
            <option value="due">{{ t('vocabulary.due-2') }}</option>
            <option value="fresh">{{ t('vocabulary.new') }}</option>
            <option value="scheduled">{{ t('vocabulary.learning') }}</option>
            <option value="mastered">{{ t('vocabulary.mastered-2') }}</option>
          </select>
          <label v-if="mode !== 'import'" class="learned-toggle"><input v-model="learnedOnly" type="checkbox" @change="page = 0"> {{ t('vocabulary.studied-only') }}</label>
          <input v-if="mode !== 'import'" v-model.trim="keyword" class="input management-search" type="search" :aria-label="t('vocabulary.search-for-a-word-or-definition')"
            :placeholder="t('vocabulary.search-for-a-word-or-definition')" @input="page = 0">
        </div>
        <details v-if="mode === 'browse' && !loading && !loadError" class="wordbook-controls">
          <summary>{{ t('vocabulary.book-practice') }}</summary>
          <div class="management-controls">
            <select v-model="importance" class="input" :aria-label="t('vocabulary.importance')">
              <option value="all">{{ t('vocabulary.all-importance') }}</option>
              <option v-for="level in [3, 2, 1, 0]" :key="level" :value="level">{{ level }}</option>
            </select>
            <select v-model="risk" class="input" :aria-label="t('vocabulary.risk-filter')">
              <option value="">{{ t('vocabulary.all-risk') }}</option>
              <option value="pronunciationRisk">{{ t('vocabulary.pronunciation-risk') }}</option>
              <option value="spellingRisk">{{ t('vocabulary.spelling-risk') }}</option>
              <option value="mistakes">{{ t('vocabulary.only-dictation-mistakes') }}</option>
            </select>
            <input v-if="risk === 'mistakes'" v-model.number="minimumMisses" class="input word-importance" type="number"
              min="1" :aria-label="t('vocabulary.minimum-mistakes')">
            <select v-model="sortBy" class="input" :aria-label="t('vocabulary.book-sort')">
              <option value="">{{ t('vocabulary.default-order') }}</option>
              <option value="term">{{ t('vocabulary.alphabetical') }}</option>
              <option value="importance">{{ t('vocabulary.importance') }}</option>
              <option value="mistakes">{{ t('vocabulary.order-by-dictation-mistakes') }}</option>
            </select>
            <select v-if="topics.length" v-model="topic" class="input" :aria-label="t('vocabulary.word-topic')">
              <option value="">{{ t('vocabulary.all-topics') }}</option>
              <option v-for="name in topics" :key="name">{{ name }}</option>
            </select>
            <select v-model="practiceScope" class="input" :aria-label="t('vocabulary.practice-scope')">
              <option value="filtered">{{ t('vocabulary.filtered-words') }}</option>
              <option value="from-page">{{ t('vocabulary.from-current-page') }}</option>
              <option value="page">{{ t('vocabulary.current-page') }}</option>
              <option value="picked">{{ t('vocabulary.picked-words', { count: picked.size }) }}</option>
            </select>
            <label class="learned-toggle"><input v-model="shuffle" type="checkbox"> {{ t('vocabulary.shuffle-words') }}</label>
          </div>
          <div class="management-controls">
            <button class="btn btn-secondary btn-sm" type="button" :disabled="!practiceRows.length || Boolean(mutating)" @click="startCards('browse')">{{ t('vocabulary.browse-cards') }}</button>
            <button class="btn btn-secondary btn-sm" type="button" :disabled="!practiceRows.length || Boolean(mutating)" @click="startCards('recognition')">{{ t('vocabulary.recognition-cards') }}</button>
            <button class="btn btn-secondary btn-sm" type="button" :disabled="!practiceRows.length || Boolean(mutating)" @click="startCards('copy')">{{ t('vocabulary.copy-spelling') }}</button>
            <button class="btn btn-secondary btn-sm" type="button" :disabled="!practiceRows.length || Boolean(mutating)" @click="startCards('pronunciation')">{{ t('vocabulary.pronunciation-practice') }}</button>
            <button class="btn btn-secondary btn-sm" type="button" :disabled="!practiceRows.length || Boolean(mutating)" @click="startScopedDictation">{{ t('vocabulary.dictate-selection') }}</button>
            <button class="btn btn-secondary btn-sm" type="button" :disabled="practiceRows.length < 2 || Boolean(mutating)" @click="startStory">{{ t('vocabulary.word-story') }}</button>
            <button class="btn btn-secondary btn-sm" type="button" :disabled="!matchPairs.length"
              :title="matchPairs.length ? undefined : t('vocabulary.synonym-group-hint')"
              @click="matchRound = matchPairs">{{ t('vocabulary.synonym-match') }}</button>
            <button class="btn btn-secondary btn-sm" type="button" :disabled="!importancePatches.size || Boolean(mutating)"
              @click="applyFrequencyImportance">{{ t('vocabulary.grade-by-frequency') }}</button>
            <button class="btn btn-secondary btn-sm" type="button" @click="mistakeBookOpen = true">{{ t('vocabulary.wordbook-mistakes') }}</button>
            <button class="btn btn-secondary btn-sm" type="button" :aria-pressed="mapView" @click="mapView = !mapView">{{ t('vocabulary.word-map') }}</button>
            <button class="btn btn-secondary btn-sm" type="button" :aria-pressed="picking" @click="picking = !picking">{{ t('vocabulary.pick-words') }}</button>
          </div>
          <form v-if="picking" class="management-controls" @submit.prevent="copyPicked">
            <select v-model="copyTo" class="input" :aria-label="t('vocabulary.add-to-list')" :disabled="Boolean(mutating)">
              <option value="">{{ t('vocabulary.create-a-custom-word-list') }}</option>
              <option v-for="list in namedLists.filter(list => list.id !== studyListId)" :key="list.id" :value="list.id">{{ dictationListTitle(list) }}</option>
            </select>
            <input v-if="!copyTo" v-model.trim="copyTitle" class="input" :placeholder="t('vocabulary.word-list-name')" :aria-label="t('vocabulary.word-list-name')" maxlength="40" required>
            <button class="btn btn-primary btn-sm" :disabled="!picked.size || Boolean(mutating)">{{ t('vocabulary.copy-picked', { count: picked.size }) }}</button>
            <button class="btn btn-ghost btn-sm" type="button" :disabled="!picked.size" @click="picked = new Set()">{{ t('vocabulary.clear-picked') }}</button>
          </form>
        </details>
        <div v-if="mode === 'browse' && selectedBook?.provider === 'idictation'" class="management-controls online-tools" :aria-label="t('vocabulary.idictation-online-practice')">
          <label>{{ t('vocabulary.practice-mode') }}
            <select v-model.number="onlineMode" class="input">
              <option :value="1">{{ t('vocabulary.dictation') }}</option><option :value="2">{{ t('vocabulary.listen-and-choose-the-meaning') }}</option>
              <option :value="3">{{ t('vocabulary.spell-from-memory') }}</option><option :value="4">{{ t('vocabulary.read-and-choose-the-meaning') }}</option>
            </select>
          </label>
          <label><input v-model="onlineResume" type="checkbox"> {{ t('vocabulary.resume-online-progress') }}</label>
          <button class="btn btn-secondary btn-sm" type="button" :disabled="loading || !unitId" @click="tool = 'training'">{{ t('vocabulary.idictation-practice') }}</button>
          <button class="btn btn-secondary btn-sm" type="button" :disabled="loading || !unitId" @click="tool = 'walkman'">{{ t('vocabulary.audio-player') }}</button>
        </div>

        <p v-if="loading" class="section-meta" role="status">{{ t('vocabulary.loading-word-list') }}</p>
        <div v-else-if="loadError" role="alert">
          <p class="inline-message inline-message-error">{{ loadError }}</p>
          <button class="btn btn-secondary" type="button" @click="load">{{ t('vocabulary.retry') }}</button>
        </div>
        <p v-else-if="mode !== 'browse'" class="section-meta">{{ t('vocabulary.this-list-has') }} {{ scopedItems.length }} {{ t('vocabulary.words-3') }}</p>
        <p v-else-if="!rows.length" role="status">{{ keyword ? t('vocabulary.no-matching-words') : t('vocabulary.this-list-has-no-saved-words-yet') }}</p>
        <div v-else-if="mapView" class="word-map">
          <section v-for="[group, words] in mappedWords" :key="group">
            <h4>{{ group }} <span class="section-meta">{{ words.length }}</span></h4>
            <ul>
              <li v-for="item in words" :key="item.id">
                <input v-if="picking" type="checkbox" :checked="picked.has(item.id)" :aria-label="t('vocabulary.pick-term', { term: item.term })"
                  @change="togglePicked(item.id, $event.target.checked)">
                <strong>{{ item.term }}</strong> <span>{{ item.definition }}</span>
                <WordPronunciation :term="item.term" />
              </li>
            </ul>
          </section>
        </div>
        <div v-else class="list management-list">
          <article v-for="item in visibleRows" :key="item.id" class="list-row management-row" data-vocab-row>
            <div class="list-row-main">
              <label v-if="picking" class="learned-toggle">
                <input type="checkbox" :checked="picked.has(item.id)" @change="togglePicked(item.id, $event.target.checked)">
                {{ t('vocabulary.pick-term', { term: item.term }) }}
              </label>
              <strong class="management-term" data-vocab-term>{{ item.term }}</strong>
              <div class="list-row-meta">
                <span v-if="item.phonetic">{{ item.phonetic }}</span>
                <span v-if="item.partOfSpeech">{{ item.partOfSpeech }}</span>
                <span v-if="item.review?.lapses">{{ t('vocabulary.forgotten') }} {{ item.review.lapses }} {{ t('vocabulary.times') }}</span>
                <span v-if="spellingCount(item)">{{ t('vocabulary.misspellings') }} {{ spellingCount(item) }} {{ t('vocabulary.times') }}</span>
              </div>
              <p v-if="item.definition">{{ item.definition }}</p>
              <div v-if="item.review" class="list-row-meta">
                <span>{{ t('vocabulary.correct-2') }} {{ item.review.correctCount || 0 }} {{ t('vocabulary.times') }}</span>
                <span v-if="reviewDate(item.review.lastReviewedAt)">{{ t('vocabulary.last-review') }} {{ reviewDate(item.review.lastReviewedAt) }}</span>
                <span v-if="reviewDate(item.review.dueAt)">{{ t('vocabulary.next-review') }} {{ reviewDate(item.review.dueAt) }}</span>
              </div>
              <p v-if="vocabNoteFor(notes, studyListId, item.id)" class="section-meta">{{ vocabNoteFor(notes, studyListId, item.id) }}</p>
              <p v-else-if="wordSource(item)" class="section-meta">{{ t('vocabulary.source') }} {{ wordSource(item) }}</p>
            </div>
            <div class="list-row-trail">
              <WordPronunciation :term="item.term" />
              <select class="input word-importance" :value="bookImportance(item)" :disabled="Boolean(mutating)"
                :aria-label="t('vocabulary.term-importance', { term: item.term })"
                @change="saveLearningValue(item, 'importance', Number($event.target.value), $event.target)">
                <option v-for="level in [0, 1, 2, 3]" :key="level" :value="level">{{ level }}</option>
              </select>
              <button v-for="flag in ['pronunciationRisk', 'spellingRisk']" :key="flag" class="btn btn-ghost btn-sm" type="button"
                :disabled="Boolean(mutating)" :aria-pressed="Boolean(item[flag])"
                @click="saveLearningValue(item, flag, !item[flag])">{{ t(flag === 'pronunciationRisk' ? 'vocabulary.pronunciation-risk' : 'vocabulary.spelling-risk') }}</button>
              <button class="btn btn-ghost btn-sm" type="button" :disabled="Boolean(mutating)"
                :aria-pressed="dictationFavorites.has(item.id)" :aria-label="t('vocabulary.save-for-dictation') + item.term"
                @click="toggleDictationFavorite(item)">{{ dictationFavorites.has(item.id) ? t('vocabulary.saved-for-dictation') : t('vocabulary.save-for-dictation-2') }}</button>
              <button v-if="canEditWordDetails" class="btn btn-ghost btn-sm" type="button" :disabled="Boolean(mutating)"
                :aria-label="t('vocabulary.edit') + item.term" @click="openWordEditor(item)">{{ t('vocabulary.edit-2') }}</button>
              <span class="tag" :class="studyWordStatus(item, masteryTarget, now) === 'due' ? 'tag-warning' : 'tag-neutral'">{{ statusLabel(item) }}</span>
              <select v-if="namedLists.some(list => !list.members.includes(item.id))" class="input list-assignment"
                :aria-label="t('vocabulary.add-2') + item.term + t('vocabulary.to-word-list')" :disabled="Boolean(mutating)"
                @change="assignWord(item, $event)">
                <option value="">{{ t('vocabulary.add-to-list') }}</option>
                <option v-for="list in namedLists.filter(list => !list.members.includes(item.id))" :key="list.id" :value="list.id">{{ dictationListTitle(list) }}</option>
              </select>
              <button v-if="canEditScope || scope === 'all'" class="btn btn-ghost btn-sm" type="button" :disabled="Boolean(mutating)"
                :aria-label="t('vocabulary.remove') + item.term" @click="askRemove(item)">{{ t('vocabulary.remove-2') }}</button>
            </div>
          </article>
        </div>
        <nav v-if="mode === 'browse' && !mapView && pageCount > 1" class="list-head" :aria-label="t('vocabulary.word-list-pagination')">
          <button class="btn btn-secondary btn-sm" type="button" :disabled="page === 0" @click="page--">{{ t('vocabulary.previous') }}</button>
          <span><input class="input word-page" type="number" min="1" :max="pageCount" :value="page + 1"
            :aria-label="t('vocabulary.jump-to-page')" @change="jumpToPage"> / {{ pageCount }}</span>
          <button class="btn btn-secondary btn-sm" type="button" :disabled="page + 1 >= pageCount" @click="page++">{{ t('vocabulary.next') }}</button>
        </nav>
      </section>
    </template>

    <dialog ref="importDialog" class="card remove-dialog" aria-labelledby="vocab-import-title" @close="pendingImport = null"
      @cancel="mutating === 'apply-file' && $event.preventDefault()">
      <h3 id="vocab-import-title">{{ t('vocabulary.import-word-list') }}</h3>
      <p>{{ t('vocabulary.import-to') }}{{ pendingImport?.title }}」</p>
      <p>{{ t('vocabulary.new-2') }} {{ importCounts.added }} {{ t('vocabulary.updated') }} {{ importCounts.updated }} {{ t('vocabulary.unchanged') }} {{ importCounts.unchanged }} {{ t('vocabulary.entries') }}</p>
      <p v-if="importError" class="inline-message inline-message-error" role="alert">{{ importError }}</p>
      <div class="management-controls">
        <button class="btn btn-secondary" type="button" :disabled="Boolean(mutating)" @click="importDialog?.close()">{{ t('vocabulary.cancel') }}</button>
        <button class="btn btn-primary" type="button" :disabled="Boolean(mutating)" @click="applyVocabularyImport">{{ t('vocabulary.confirm-import') }}</button>
      </div>
    </dialog>

    <dialog ref="editDialog" class="card remove-dialog" aria-labelledby="vocab-edit-title" @close="wordEdit = null">
      <form v-if="wordEdit" class="word-edit-form" @submit.prevent="saveWordEditor">
        <h3 id="vocab-edit-title">{{ t('vocabulary.edit-2') }} {{ wordEdit.term }}</h3>
        <p>{{ t('vocabulary.word-list') }}{{ wordEdit.title }}」</p>
        <label>{{ t('vocabulary.definition') }}<textarea v-model.trim="wordEdit.definition" class="input" rows="3" maxlength="800"></textarea></label>
        <label>{{ t('vocabulary.example') }}<textarea v-model.trim="wordEdit.example" class="input" rows="2" maxlength="1200"></textarea></label>
        <label>{{ t('vocabulary.pronunciation') }}<input v-model.trim="wordEdit.phonetic" class="input" maxlength="120"></label>
        <label>{{ t('vocabulary.word-topic') }}<input v-model.trim="wordEdit.topic" class="input" maxlength="80"></label>
        <label>{{ t('vocabulary.synonym-group') }}<input v-model.trim="wordEdit.synonymGroup" class="input" maxlength="80"
          aria-describedby="vocab-synonym-group-hint"></label>
        <p id="vocab-synonym-group-hint" class="section-meta">{{ t('vocabulary.synonym-group-hint') }}</p>
        <label>{{ t('vocabulary.notes') }}<textarea v-model.trim="wordEdit.note" class="input" rows="3" maxlength="2000"></textarea></label>
        <p v-if="editError" class="inline-message inline-message-error" role="alert">{{ editError }}</p>
        <div class="management-controls">
          <button class="btn btn-secondary" type="button" :disabled="Boolean(mutating)" @click="editDialog?.close()">{{ t('vocabulary.cancel') }}</button>
          <button class="btn btn-primary" type="submit" :disabled="Boolean(mutating)">{{ t('vocabulary.save') }}</button>
        </div>
      </form>
    </dialog>

    <dialog ref="progressDialog" class="card remove-dialog" aria-labelledby="vocab-restore-title" @cancel="cancelProgressRestore">
      <h3 id="vocab-restore-title">{{ t('vocabulary.restore-learning-progress') }}</h3>
      <p>{{ t('vocabulary.restore') }}{{ progressTitle }}{{ t('vocabulary.from-backup-including') }} {{ progressWordCount }} {{ t('vocabulary.words-and-the-study-plan') }}</p>
      <p>{{ t('vocabulary.words-included-in-the-backup-will-use') }}</p>
      <div class="management-controls">
        <button class="btn btn-secondary" type="button" @click="cancelProgressRestore">{{ t('vocabulary.cancel') }}</button>
        <button class="btn btn-primary" type="button" @click="applyProgressRestore">{{ t('vocabulary.confirm-restore') }}</button>
      </div>
    </dialog>

    <dialog ref="removeDialog" class="card remove-dialog" aria-labelledby="vocab-remove-title">
      <h3 id="vocab-remove-title">{{ removing?.clear ? t('vocabulary.clear') + removing.title + '」？' : t('vocabulary.remove') + (removing?.term || '') + '？' }}</h3>
      <p v-if="removing?.listId?.startsWith('list:')">{{ t('vocabulary.this-removes-review-progress-for-the-affected') }}</p>
      <p v-else-if="removing?.listId">{{ t('vocabulary.this-removes-review-progress-notes-and-custom') }}</p>
      <p v-else>{{ t('vocabulary.this-removes-the-word-and-its-review') }}</p>
      <div class="management-controls">
        <button class="btn btn-secondary" type="button" @click="removeDialog?.close()">{{ t('vocabulary.cancel') }}</button>
        <button class="btn btn-danger" type="button" @click="removeWord">{{ removing?.clear ? t('vocabulary.confirm-clearing') : t('vocabulary.confirm-removal') }}</button>
      </div>
    </dialog>
  </section>
</template>

<script setup>
import { t, formatUiDate, formatUiError } from '../../../i18n/index.js'
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { idictation } from '@/api/idictation.js'
import { listSettings, upsertSetting } from '@/api/settings-repository.js'
import { deleteVocab, listVocab, upsertVocab } from '@/api/enrichment-repository.js'
import { listBooks, listVocabularyMetadata, listVocabularyReviews, listBookUnits, listBookWords, loadWordbookAnswerSummary, mergeVocabularyWordList, removeCapturedVocabItems, restoreVocabularyProgress } from '@/api/vocabulary-books.js'
import { downloadTextFile } from '@/modules/history/export.js'
import { APP_SLUG } from '@/config/branding.js'
import { readPreferenceStrict, reloadTauriPreferences, useTauriPreferences } from '@/composables/useTauriPreferences.js'
import { loadVocabulary } from '../loadVocabulary.js'
import { accumulatedSpellingCount } from '../listeningSpelling.js'
import { buildShareableWordList, buildVocabularyProgress, readVocabularyImport, parseVocabularyFile, parseVocabularyProgress, stageVocabularyImport, vocabularyKey } from '../vocabFileIO.js'
import { readVocabNotes, saveVocabNote, vocabNoteFor } from '../vocabNotes.js'
import { vocabStudyPlanForList } from '../vocabStudyPlan.js'
import { changeDictationFavorite, dictationListTitle, DICTATION_FAVORITES_ID } from '../vocabDictationCore.js'
import { VOCAB_CUSTOM_LISTS_KEY, VOCAB_STUDY_LISTS, bookStudyListId, builtInVocabulary, decodeBookStudyListId, loadCoreVocabularyIndex, loadCustomVocabLists, namedVocabulary, orderCoreVocabulary, orderRestoredVocabulary, scopedVocabularyMetadata, spellingEvidenceForList, studyListCounts, withStudyReviews, studyWordStatus, wordIsLearned, wordIsMastered } from '../vocabStudyLists.js'
import { sortVocabRows, vocabStatus } from '../vocabListView.js'
import { posOf, shuffled } from '../dictation/choiceOptions.js'
import CoreVocabularyCatalog from './CoreVocabularyCatalog.vue'
import WordPronunciation from './WordPronunciation.vue'
import WordbookCards from './WordbookCards.vue'
import WordbookStory from './WordbookStory.vue'
import WordbookMistakes from './WordbookMistakes.vue'
import SynonymMatch from './SynonymMatch.vue'
import ReadingVocabularySources from './ReadingVocabularySources.vue'
import VocabularyTraining from '../../../../../../plug/idictation/VocabularyTraining.vue'
import SynonymStudy from '../../../../../../plug/idictation/SynonymStudy.vue'
import VocabularyWalkman from '../../../../../../plug/idictation/VocabularyWalkman.vue'

const props = defineProps({
  mode: { type: String, default: 'browse' },
  initialListId: { type: String, default: 'default' },
  masteryCount: { type: Number, default: 4 },
  initialTool: { type: String, default: '' },
  initialImportFile: { type: File, default: null }
})
const modeTitle = computed(() => ({ browse: t('vocabulary.view-word-lists'), import: t('vocabulary.import-word-list'), export: t('vocabulary.export-progress') })[props.mode])
const emit = defineEmits(['close', 'changed', 'study', 'dictate', 'restored'])
const preferences = useTauriPreferences()
const managementTitle = ref(null)
const scopes = VOCAB_STUDY_LISTS
const PAGE_SIZE = 40
const allItems = ref([])
const coreOrder = ref(new Map())
const namedLists = ref([])
const listName = ref('')
const bookItems = ref([])
const books = ref([])
const units = ref([])
const initialBook = decodeBookStudyListId(props.initialListId)
const scope = ref(initialBook ? `book:${initialBook.bookId}` : props.initialListId)
const unitId = ref(initialBook?.unitId || '')
const tool = ref(props.initialTool === 'reading-sources' ? props.initialTool : '')
const onlineMode = ref(1)
const onlineResume = ref(true)
const status = defineModel('status', { type: String, default: 'all' })
const learnedOnly = defineModel('learnedOnly', { type: Boolean, default: false })
const keyword = defineModel('keyword', { type: String, default: '' })
const page = ref(0)
const importance = ref('all')
const risk = ref('')
const minimumMisses = ref(1)
const sortBy = ref('')
const topic = ref('')
const practiceScope = ref('filtered')
const shuffle = ref(false)
const mapView = ref(false)
const picking = ref(false)
const picked = ref(new Set())
const copyTo = ref('')
const copyTitle = ref('')
const cardRound = ref(null)
const cardsPanel = ref(null)
const cardsChanged = ref(false)
const storyTerms = ref(null)
const mistakeBookOpen = ref(false)
const matchRound = ref(null)
const dictationMisses = ref(new Map())
const now = ref(Date.now())
const notes = ref({})
const reviewStates = ref([])
const listContent = ref([])
const restoredOrder = ref([])
const spellingEvidence = ref(new Map())
const progressMetadata = ref([])
const plan = ref({})
const loading = ref(true)
const loadError = ref('')
const actionError = ref('')
const notice = ref('')
const mutating = ref('')
const manualTerm = ref('')
const manualMeaning = ref('')
const pastedWords = ref('')
const importDialog = ref(null)
const pendingImport = ref(null)
const importError = ref('')
const importCounts = computed(() => (pendingImport.value?.batch || []).reduce((counts, row) => {
  counts[row.status]++
  return counts
}, { added: 0, updated: 0, unchanged: 0 }))
const editDialog = ref(null)
const wordEdit = ref(null)
const editError = ref('')
const progressDialog = ref(null)
const pendingProgress = ref(null)
const progressWordCount = computed(() => pendingProgress.value?.words?.length ?? 0)
const progressTitle = computed(() => {
  const progress = pendingProgress.value
  if (!progress) return ''
  return progress.name || scopes.find(entry => entry.id === progress.listId)?.title || progress.listId
})
const removeDialog = ref(null)
const removing = ref(null)
let loadGeneration = 0
let mounted = true

const bookId = computed(() => scope.value.startsWith('book:') ? scope.value.slice(5) : '')
const selectedBook = computed(() => books.value.find(book => book.id === bookId.value))
const unitTitle = computed(() => units.value.find(unit => unit.id === unitId.value)?.title || '')
const studyListId = computed(() => bookId.value ? bookStudyListId(bookId.value, unitId.value) : scope.value)
const builtInList = computed(() => scopes.find(entry => entry.id === scope.value))
const namedList = computed(() => namedLists.value.find(list => list.id === scope.value))
const dictationFavorites = computed(() => new Set(namedLists.value.find(list => list.id === DICTATION_FAVORITES_ID)?.members))
const canEditScope = computed(() => Boolean(namedList.value || builtInList.value?.editable))
const canEditWordDetails = computed(() => Boolean(builtInList.value?.tag || namedList.value))
const canPickImport = computed(() => !mutating.value && !loading.value && !loadError.value)
const masteryTarget = computed(() => vocabStudyPlanForList({ ...plan.value, masteryCount: props.masteryCount }, studyListId.value).masteryCount)
const scopeTitle = computed(() => unitTitle.value || selectedBook.value?.title || dictationListTitle(namedList.value) || scopes.find(entry => entry.id === scope.value)?.title || t('vocabulary.all-saved-words'))
const listCounts = computed(() => studyListCounts(allItems.value, namedLists.value))
const listItems = computed(() => {
  if (bookId.value) return bookItems.value
  if (scope.value === 'all') return allItems.value
  if (namedList.value) return namedVocabulary(namedList.value, allItems.value)
  return builtInList.value ? builtInVocabulary(builtInList.value, allItems.value) : []
})
const scopedItems = computed(() => {
  const listId = studyListId.value
  const items = listId === 'default' ? orderCoreVocabulary(listItems.value, coreOrder.value) : listItems.value
  return orderRestoredVocabulary(withStudyReviews(items, listId, reviewStates.value, listContent.value, notes.value), restoredOrder.value, listId)
})
const scopedMetadata = computed(() => scopedVocabularyMetadata(progressMetadata.value, studyListId.value))
const topics = computed(() => [...new Set(scopedItems.value.map(item => item.topic).filter(Boolean))].sort())
function bookImportance(item) {
  if (Number.isInteger(item.importance) && item.importance >= 0 && item.importance <= 3) return item.importance
  return Math.min(3, Math.floor((item.freq || 0) * 4))
}

function seedImportance(item) {
  const frequency = item.freq ?? coreOrder.value.get(vocabularyKey(item.term))?.freq
  return Number.isFinite(frequency) ? bookImportance({ freq: frequency }) : undefined
}

function practiceMisses(item) {
  return dictationMisses.value.get(item.id) ?? 0
}

function matchesRisk(item) {
  if (risk.value === 'mistakes') return practiceMisses(item) >= Math.max(1, minimumMisses.value)
  return !risk.value || item[risk.value]
}

const rowOrder = {
  term: (left, right) => left.term.localeCompare(right.term, 'en'),
  importance: (left, right) => bookImportance(right) - bookImportance(left),
  mistakes: (left, right) => practiceMisses(right) - practiceMisses(left)
}

const rows = computed(() => {
  const ordered = scope.value === 'all' || bookId.value
    ? sortVocabRows(scopedItems.value, now.value)
    : scopedItems.value
  const filtered = ordered.filter(item => (importance.value === 'all' || bookImportance(item) === importance.value)
    && (!topic.value || item.topic === topic.value)
    && matchesRisk(item)
    && (!learnedOnly.value || wordIsLearned(item))
    && (status.value === 'all' || studyWordStatus(item, masteryTarget.value, now.value) === status.value))
  const query = keyword.value.toLowerCase()
  const matches = query ? filtered.filter(item =>
    [item.term, item.definition, item.example, item.topic, item.synonymGroup, wordSource(item),
      vocabNoteFor(notes.value, studyListId.value, item.id)]
      .some(value => String(value || '').toLowerCase().includes(query))) : filtered
  return sortBy.value ? matches.sort(rowOrder[sortBy.value]) : matches
})
const listStats = computed(() => scopedItems.value.reduce((stats, item) => {
  if (wordIsLearned(item)) stats.learned++
  if (wordIsMastered(item, masteryTarget.value)) stats.mastered++
  if (studyWordStatus(item, masteryTarget.value, now.value) === 'due') stats.due++
  return stats
}, { learned: 0, mastered: 0, due: 0 }))

function statusLabel(item) {
  const labels = { due: t('vocabulary.due-2'), mastered: t('vocabulary.mastered-2'), scheduled: t('vocabulary.learning'), fresh: t('vocabulary.not-studied') }
  return labels[studyWordStatus(item, masteryTarget.value, now.value)]
}

function wordSource(item) {
  const metadata = scopedMetadata.value.get(item.id)
  return metadata?.sourceAssetId || metadata?.source || item.sourceAssetId
}

const reviewDateFormat = (value) => formatUiDate(value, { dateStyle: 'medium', timeStyle: 'short' })
function reviewDate(value) {
  const timestamp = Date.parse(value)
  return Number.isFinite(timestamp) ? reviewDateFormat(timestamp) : ''
}

function spellingCount(item) {
  const field = builtInList.value?.spellingField
  if (!field) return 0
  return accumulatedSpellingCount(spellingEvidence.value.get(item.id)?.[field], scopedMetadata.value.get(item.id)?.errorCount)
}
const canExportProgress = computed(() => scope.value !== 'all' && !bookId.value && scopedItems.value.length > 0)
const canStudy = computed(() => scopedItems.value.some(item => vocabStatus(item, now.value) !== 'scheduled'))
const pageCount = computed(() => Math.max(1, Math.ceil(rows.value.length / PAGE_SIZE)))
const visibleRows = computed(() => rows.value.slice(page.value * PAGE_SIZE, (page.value + 1) * PAGE_SIZE))
const practiceRows = computed(() => {
  if (practiceScope.value === 'page') return visibleRows.value
  if (practiceScope.value === 'from-page') return rows.value.slice(page.value * PAGE_SIZE)
  if (practiceScope.value === 'picked') return scopedItems.value.filter(item => picked.value.has(item.id))
  return rows.value
})
const importancePatches = computed(() => {
  const patches = new Map()
  for (const item of practiceRows.value) {
    if (Number.isInteger(item.importance)) continue
    const level = seedImportance(item)
    if (level !== undefined) patches.set(item.id, { importance: level })
  }
  return patches
})
const mappedWords = computed(() => {
  const groups = new Map()
  for (const item of rows.value) {
    const group = item.topic || item.partOfSpeech || posOf(item.definition) || t('vocabulary.uncategorized')
    if (!groups.has(group)) groups.set(group, [])
    groups.get(group).push(item)
  }
  return groups
})
const matchPairs = computed(() => {
  const anchors = new Map()
  const pairs = []
  for (const item of practiceRows.value) {
    const group = typeof item.synonymGroup === 'string' && item.synonymGroup.trim().toLowerCase()
    if (!group) continue
    const first = anchors.get(group)
    if (first) pairs.push({ left: first.term, right: item.term, meaning: first.definition || item.definition })
    else anchors.set(group, item)
  }
  return pairs
})
watch([importance, risk, sortBy, minimumMisses, topic], () => { page.value = 0 })
watch(topics, names => { if (topic.value && !names.includes(topic.value)) topic.value = '' })
watch(pageCount, count => { if (page.value >= count) page.value = count - 1 })

function jumpToPage(event) {
  const requested = event.target.valueAsNumber
  if (Number.isFinite(requested)) page.value = Math.min(pageCount.value, Math.max(1, Math.trunc(requested))) - 1
  event.target.value = page.value + 1
}

function selectedPracticeRows() {
  return shuffle.value ? shuffled(practiceRows.value) : [...practiceRows.value]
}

function startCards(mode, words = selectedPracticeRows()) {
  cardRound.value = { id: crypto.randomUUID(), mode, title: scopeTitle.value,
    words, listId: studyListId.value === 'all' ? null : studyListId.value }
}

async function closeCards() {
  cardRound.value = null
  if (!cardsChanged.value) return
  cardsChanged.value = false
  await notifyChanged()
}

function startScopedDictation() {
  emit('dictate', { id: studyListId.value, title: scopeTitle.value, words: selectedPracticeRows() })
}

function practiceMistakes(mode, words) {
  if (mode === 'dictation') emit('dictate', { id: studyListId.value, title: scopeTitle.value, words, includeKnown: true })
  else startCards('recognition', words)
}

function startStory() {
  const terms = selectedPracticeRows().map(item => item.term).filter(term => [...term].length <= 120)
  if (terms.length < 2) {
    actionError.value = t('vocabulary.story-too-few-words')
    return
  }
  storyTerms.value = terms.slice(0, 20)
}

function togglePicked(id, checked) {
  if (checked) picked.value.add(id)
  else picked.value.delete(id)
}

async function copyPicked() {
  const target = copyTo.value
  const title = copyTitle.value
  if (!target && (!title || namedLists.value.some(list => list.title.toLowerCase() === title.toLowerCase()))) {
    actionError.value = t('vocabulary.a-word-list-with-this-name-already')
    return
  }
  if (!startMutation('copy-picked')) return
  try {
    const content = listContent.value.find(row => row.key === studyListId.value)?.value
    const words = scopedItems.value.filter(item => picked.value.has(item.id)).map(item => {
      const { id, term, definition, example, phonetic, freq, importance, pronunciationRisk, spellingRisk, topic, synonymGroup } = item
      const clearFields = ['definition', 'example', 'phonetic', 'topic', 'synonymGroup']
        .filter(field => content?.[id]?.[field] === null)
      return { term, definition, example, phonetic, freq, importance, pronunciationRisk, spellingRisk, topic, synonymGroup, clearFields }
    })
    if (!words.length) return
    const id = target || `list:${crypto.randomUUID()}`
    const counts = await mergeVocabularyWordList(id, words, target ? undefined : title)
    picked.value.clear()
    copyTitle.value = ''
    notice.value = t('vocabulary.copied-count', { count: counts.added })
    await notifyChanged()
  } catch (failure) {
    actionError.value = formatUiError(failure, 'vocabulary.could-not-add-the-word-to-the')
  } finally {
    mutating.value = ''
  }
}

async function saveLearningValue(item, field, value, input) {
  if (!startMutation('learning-value')) return
  try {
    await saveListContent(studyListId.value, { [item.id]: { [field]: value } })
    emit('changed')
    return true
  } catch (failure) {
    if (input) input.value = bookImportance(item)
    actionError.value = formatUiError(failure, 'vocabulary.could-not-save-the-entry-try-again')
  } finally {
    mutating.value = ''
  }
}

async function markPronunciation(item) {
  const value = !item.pronunciationRisk
  if (await saveLearningValue(item, 'pronunciationRisk', value)) item.pronunciationRisk = value
}

async function applyFrequencyImportance() {
  if (!importancePatches.value.size || !startMutation('grade-by-frequency')) return
  const patches = Object.fromEntries(importancePatches.value)
  try {
    await saveListContent(studyListId.value, patches)
    emit('changed')
    notice.value = t('vocabulary.graded-by-frequency', { count: Object.keys(patches).length })
  } catch (failure) {
    actionError.value = formatUiError(failure, 'vocabulary.could-not-save-the-entry-try-again')
  } finally {
    mutating.value = ''
  }
}

onMounted(async () => {
  managementTitle.value?.focus()
  await load()
  if (mounted && props.initialImportFile) await stagePickedFile(props.initialImportFile)
})
onBeforeUnmount(() => { mounted = false; loadGeneration++ })

async function load() {
  const generation = ++loadGeneration
  const book = bookId.value
  const unit = unitId.value
  const listId = studyListId.value
  loading.value = true
  loadError.value = ''
  try {
    const [catalogue, personal, sections, scoped, savedLists, savedNotes, reviewRows, contentSettings, orderSettings, spellingSettings, savedMetadata, savedPlan, lexiconOrder, mistakes] = await Promise.all([
      listBooks(),
      loadVocabulary(async (limit, offset) => (await listVocab(limit, offset)).items),
      book ? listBookUnits(book) : [],
      book ? loadVocabulary((limit, offset) => listBookWords(book, unit, limit, offset)) : [],
      loadCustomVocabLists(),
      readVocabNotes(),
      listVocabularyReviews(),
      listSettings('vocabulary-list-content'),
      listSettings('vocabulary-list-order'),
      listSettings('vocabulary-spelling'),
      listVocabularyMetadata(),
      readPreferenceStrict('vocabulary-study-plan', {}),
      loadCoreVocabularyIndex(),
      props.mode === 'browse' ? loadWordbookAnswerSummary(listId === 'all' ? null : listId).catch(() => []) : []
    ])
    if (generation !== loadGeneration) return
    namedLists.value = savedLists
    if (!book && !scopes.some(entry => entry.id === scope.value) && !savedLists.some(entry => entry.id === scope.value)) {
      scope.value = 'default'
    }
    notes.value = savedNotes
    reviewStates.value = reviewRows
    listContent.value = contentSettings.items
    restoredOrder.value = orderSettings.items
    spellingEvidence.value = new Map(spellingSettings.items.map(entry => [entry.key, entry.value]))
    progressMetadata.value = savedMetadata
    plan.value = savedPlan || {}
    books.value = catalogue || []
    units.value = sections || []
    allItems.value = personal
    coreOrder.value = lexiconOrder
    bookItems.value = scoped
    dictationMisses.value = new Map(mistakes.filter(row => row.mode === 'dictation')
      .map(row => [row.itemId, row.attempts - row.correct]))
    now.value = Date.now()
  } catch {
    if (generation === loadGeneration) loadError.value = t('vocabulary.could-not-load-the-word-list-try')
  } finally {
    if (generation === loadGeneration) loading.value = false
  }
}

function resetFilters() {
  keyword.value = ''
  status.value = 'all'
  learnedOnly.value = false
  page.value = 0
  importance.value = 'all'
  risk.value = ''
  topic.value = ''
  picked.value.clear()
  copyTo.value = ''
}

function changeScope() {
  unitId.value = ''
  resetFilters()
  load()
}

function changeUnit() {
  resetFilters()
  load()
}

function closeCore() {
  tool.value = ''
  emit('changed')
  load()
}

function exit() {
  if (cardRound.value) {
    if (!cardsPanel.value?.saving) void closeCards()
    return
  }
  if (storyTerms.value) {
    storyTerms.value = null
    return
  }
  if (mistakeBookOpen.value) {
    mistakeBookOpen.value = false
    return
  }
  if (matchRound.value) {
    matchRound.value = null
    return
  }
  if (tool.value === 'core') emit('changed')
  emit('close')
}

function handleEscape(event) {
  if (event.defaultPrevented || event.target.closest('dialog[open]') || mutating.value) return
  event.preventDefault()
  exit()
}

function startMutation(action) {
  if (mutating.value) return false
  mutating.value = action
  actionError.value = ''
  notice.value = ''
  return true
}

async function notifyChanged() {
  if (!mounted) return
  emit('changed')
  await load()
}

async function refreshSourceItems() {
  emit('changed')
  try {
    const items = await loadVocabulary(async (limit, offset) => (await listVocab(limit, offset)).items)
    if (mounted) allItems.value = items
  } catch {
    if (mounted) actionError.value = t('vocabulary.could-not-refresh-the-word-list')
  }
}

async function importMistakes() {
  if (!startMutation('mistakes')) return
  try {
    const result = await idictation.importMistakes()
    if (!mounted) return
    if (!result) {
      notice.value = t('vocabulary.there-are-no-missed-words-to-import')
      return
    }
    scope.value = 'book:' + result.bookId
    unitId.value = result.unitId
    resetFilters()
    notice.value = t('vocabulary.imported-mistake-records', { p0: (result.imported) })
    await notifyChanged()
  } catch (failure) {
    actionError.value = formatUiError(failure, 'vocabulary.could-not-import-missed-words-try-again')
  } finally {
    mutating.value = ''
  }
}

async function persistLists(next) {
  await preferences.setDurable(VOCAB_CUSTOM_LISTS_KEY, next)
  namedLists.value = next
  emit('changed')
}

async function toggleDictationFavorite(item) {
  if (!startMutation('dictation-favorite')) return
  try {
    const added = !dictationFavorites.value.has(item.id)
    await persistLists(changeDictationFavorite(namedLists.value, item.id, added))
    notice.value = added ? t('vocabulary.saved-2', { p0: (item.term) }) : t('vocabulary.removed-from-favourites', { p0: (item.term) })
  } catch {
    actionError.value = t('vocabulary.could-not-save-dictation-favourites-try-again')
  } finally {
    mutating.value = ''
  }
}

function addListMember(listId, itemId) {
  const next = namedLists.value.map(list => list.id === listId
    ? { ...list, members: [...new Set([...list.members, itemId])] }
    : list)
  return persistLists(next)
}

async function createList() {
  const title = listName.value
  if (!title || !startMutation('new-list')) return
  try {
    if (namedLists.value.some(list => list.title.toLowerCase() === title.toLowerCase())) {
      actionError.value = t('vocabulary.a-word-list-with-this-name-already')
      return
    }
    const id = `list:${crypto.randomUUID()}`
    await persistLists([...namedLists.value, { id, title, members: [] }])
    scope.value = id
    unitId.value = ''
    resetFilters()
    listName.value = ''
    notice.value = t('vocabulary.created', { p0: (title) })
  } catch {
    actionError.value = t('vocabulary.could-not-create-the-word-list-try')
  } finally {
    mutating.value = ''
  }
}

async function assignWord(item, event) {
  const list = namedLists.value.find(list => list.id === event.target.value)
  event.target.value = ''
  if (!list || !startMutation('assign')) return
  try {
    await addListMember(list.id, item.id)
    notice.value = t('vocabulary.added-to', { p0: (item.term), p1: (list.title) })
  } catch {
    actionError.value = t('vocabulary.could-not-add-the-word-to-the')
  } finally {
    mutating.value = ''
  }
}

async function addWord() {
  const term = manualTerm.value
  const definition = manualMeaning.value
  if (!vocabularyKey(term) || !startMutation('manual')) return
  const target = namedList.value
  try {
    const saved = allItems.value.find(item => item.normalizedTerm === vocabularyKey(term))
    const listId = target?.id || 'custom'
    const item = saved && (target || saved.tags?.includes('custom')) ? saved : (await upsertVocab({
      term: saved?.term || term,
      tags: target ? [] : ['custom']
    })).item
    if (definition) await saveListContent(listId, { [item.id]: { definition } })
    if (target) await addListMember(listId, item.id)
    scope.value = listId
    unitId.value = ''
    resetFilters()
    notice.value = t('vocabulary.saved-3', { p0: (term) })
    manualTerm.value = ''
    manualMeaning.value = ''
    await notifyChanged()
  } catch {
    actionError.value = t('vocabulary.could-not-save-try-again')
  } finally {
    mutating.value = ''
  }
}

function askRemove(item) {
  removing.value = { ...item, listId: canEditScope.value ? studyListId.value : null }
  removeDialog.value?.showModal()
}

function askClearList() {
  if (!canEditScope.value) return
  removing.value = {
    clear: true,
    listId: studyListId.value,
    title: scopeTitle.value
  }
  removeDialog.value?.showModal()
}

async function removeWord() {
  const item = removing.value
  if (!item || !startMutation('remove')) return
  removeDialog.value?.close()
  removing.value = null
  try {
    if (item.listId) {
      const named = item.listId.startsWith('list:')
      const removed = await removeCapturedVocabItems(item.listId, item.clear ? null : item.id)
      if (!removed && !named) throw new Error('Vocabulary item absent')
      if (named) await reloadTauriPreferences()
    } else {
      if (!await deleteVocab(item.id)) throw new Error('Vocabulary item absent')
    }
    await notifyChanged()
    notice.value = item.clear ? t('vocabulary.cleared', { p0: (item.title) }) : t('vocabulary.removed', { p0: (item.term) })
  } catch {
    actionError.value = t('vocabulary.could-not-remove-try-again')
  } finally {
    mutating.value = ''
  }
}

async function importFile(event) {
  const input = event.target
  const file = input.files?.[0]
  input.value = ''
  if (file) await stagePickedFile(file)
}

async function stagePickedFile(file) {
  if (!canPickImport.value || !startMutation('file')) return
  try {
    if (file.size > 16_000_000) throw new Error(t('vocabulary.the-file-exceeds-16-mb'))
    if (/\.xlsx$/i.test(file.name) && file.size > 2_000_000) throw new Error(t('vocabulary.the-word-list-file-exceeds-2-mb'))
    const { entries, progress } = await readVocabularyImport(file)
    if (!mounted) return
    if (progress) {
      showProgressRestore(progress)
      return
    }
    if (file.size > 2_000_000) throw new Error(t('vocabulary.the-word-list-file-exceeds-2-mb'))
    showWordImport(entries)
  } catch (failure) {
    actionError.value = failure instanceof SyntaxError ? t('vocabulary.the-json-word-list-is-invalid') : (formatUiError(failure, 'vocabulary.could-not-import-try-again'))
  } finally {
    mutating.value = ''
  }
}

function showWordImport(entries) {
  if (!canEditWordDetails.value) throw new Error(t('vocabulary.choose-a-local-word-list-to-import'))
  const batch = stageVocabularyImport(entries, allItems.value, scopedItems.value)
  importError.value = ''
  pendingImport.value = { listId: studyListId.value, title: scopeTitle.value, batch, entries: [...entries.values()] }
  importDialog.value?.showModal()
}

function stagePastedWords() {
  if (!canPickImport.value || !startMutation('paste')) return
  try {
    if (new Blob([pastedWords.value]).size > 2_000_000) throw new Error(t('vocabulary.the-word-list-file-exceeds-2-mb'))
    showWordImport(parseVocabularyFile('pasted.tsv', pastedWords.value))
  } catch (failure) {
    actionError.value = formatUiError(failure, 'vocabulary.could-not-import-try-again')
  } finally {
    mutating.value = ''
  }
}

async function saveListContent(listId, patches) {
  if (!Object.keys(patches).length) return
  const { items } = await listSettings('vocabulary-list-content')
  const stored = items.find(entry => entry.key === listId)
  if (stored && (!stored.value || typeof stored.value !== 'object' || Array.isArray(stored.value))) {
    throw new Error('List content is unreadable; refusing to overwrite it.')
  }
  const saved = stored?.value || {}
  const next = { ...saved }
  for (const [id, patch] of Object.entries(patches)) {
    Object.defineProperty(next, id, { value: { ...saved[id], ...patch }, enumerable: true, configurable: true })
  }
  await upsertSetting('vocabulary-list-content', listId, next)
  listContent.value = [...listContent.value.filter(row => row.key !== listId), { key: listId, value: next }]
}

async function applyVocabularyImport() {
  const pending = pendingImport.value
  if (!pending || !startMutation('apply-file')) return
  const { listId, title, entries } = pending
  importError.value = ''
  try {
    const counts = await mergeVocabularyWordList(listId, entries)
    importDialog.value?.close()
    resetFilters()
    notice.value = t('vocabulary.imported-to-new-updated', { p0: (title), p1: (counts.added), p2: (counts.updated) })
    await notifyChanged()
  } catch (failure) {
    importError.value = formatUiError(failure, 'vocabulary.could-not-import-the-list-try-again')
  } finally {
    mutating.value = ''
  }
}

function openWordEditor(item) {
  const listId = studyListId.value
  wordEdit.value = {
    id: item.id, term: item.term, title: scopeTitle.value, listId, original: item,
    definition: item.definition || '', example: item.example || '', phonetic: item.phonetic || '',
    topic: item.topic || '', synonymGroup: item.synonymGroup || '',
    note: vocabNoteFor(notes.value, listId, item.id)
  }
  editError.value = ''
  editDialog.value?.showModal()
}

async function saveWordEditor() {
  const edit = wordEdit.value
  if (!edit || !startMutation('edit')) return
  const { id, listId, term, definition, example, phonetic, topic, synonymGroup, note, original } = edit
  editError.value = ''
  try {
    const patch = Object.fromEntries(Object.entries({ definition, example, phonetic, topic, synonymGroup })
      .filter(([field, value]) => value !== (original[field] || ''))
      .map(([field, value]) => [field, value || null]))
    if (Object.keys(patch).length) await saveListContent(listId, { [id]: patch })
    if (note !== vocabNoteFor(notes.value, listId, id)) notes.value = await saveVocabNote(listId, id, note)
    editDialog.value?.close()
    notice.value = t('vocabulary.saved-3', { p0: (term) })
    await notifyChanged()
  } catch {
    editError.value = t('vocabulary.could-not-save-the-entry-try-again')
  } finally {
    mutating.value = ''
  }
}

async function prepareProgressRestore(event) {
  const input = event.target
  const file = input.files?.[0]
  input.value = ''
  if (!file || !startMutation('read-progress')) return
  try {
    if (file.size > 16_000_000) throw new Error(t('vocabulary.the-progress-backup-exceeds-16-mb'))
    const text = await file.text()
    const progress = parseVocabularyProgress(text)
    if (mounted) showProgressRestore(progress)
  } catch (failure) {
    actionError.value = failure instanceof SyntaxError ? t('vocabulary.the-progress-backup-json-is-invalid') : (formatUiError(failure, 'vocabulary.could-not-read-the-progress-backup'))
  } finally {
    mutating.value = ''
  }
}

function showProgressRestore(progress) {
  pendingProgress.value = progress
  progressDialog.value?.showModal()
}

function cancelProgressRestore() {
  pendingProgress.value = null
  progressDialog.value?.close()
}

async function applyProgressRestore() {
  const progress = pendingProgress.value
  if (!progress || !startMutation('restore-progress')) return
  cancelProgressRestore()
  try {
    const listId = await restoreVocabularyProgress(progress)
    if (mounted) emit('restored', listId)
  } catch (failure) {
    actionError.value = formatUiError(failure, 'vocabulary.could-not-restore-try-again')
  } finally {
    mutating.value = ''
  }
}

async function exportProgress() {
  if (!startMutation('export-progress')) return
  try {
    const isSpelling = Boolean(builtInList.value?.spellingField)
    const items = isSpelling ? scopedItems.value.map(item => ({ ...item, definition: item.definition || t('vocabulary.no-chinese-definition-available') })) : scopedItems.value
    const listId = studyListId.value
    const title = scopeTitle.value
    const plan = vocabStudyPlanForList(await readPreferenceStrict('vocabulary-study-plan', {}), listId)
    const allNotes = await readVocabNotes()
    const notes = Object.fromEntries(items.map(item => [item.id, vocabNoteFor(allNotes, listId, item.id)]))
    const metadata = Object.fromEntries(items.map(item => {
      const saved = scopedMetadata.value.get(item.id)
      const evidence = spellingEvidenceForList(spellingEvidence.value.get(item.id), listId)
      if (!evidence) return [item.id, saved]
      return [item.id, { ...saved, examId: evidence.assetId ?? saved?.examId,
        questionId: evidence.entry?.questionId ?? saved?.questionId,
        userInput: evidence.entry?.userInput ?? saved?.userInput, errorCount: spellingCount(item) }]
    }))
    const progress = buildVocabularyProgress({ items, listId, title, plan, notes, metadata })
    downloadTextFile(`${APP_SLUG}-vocabulary-progress.json`, JSON.stringify(progress, null, 2), 'application/json')
    notice.value = t('vocabulary.learning-progress-exported')
  } catch {
    actionError.value = t('vocabulary.could-not-export-learning-progress-try-again')
  } finally {
    mutating.value = ''
  }
}

function exportWords() {
  const words = rows.value.map(item => ({ word: item.term, meaning: item.definition, phonetic: item.phonetic, example: item.example }))
  downloadTextFile(`${APP_SLUG}-vocabulary.json`, JSON.stringify({ words }, null, 2), 'application/json')
}

function exportWordList() {
  const items = scopedItems.value.map(item => ({ ...item, freq: item.freq ?? scopedMetadata.value.get(item.id)?.freq }))
  const payload = buildShareableWordList(items, studyListId.value, scopeTitle.value)
  downloadTextFile(`${APP_SLUG}-shareable-wordlist.json`, JSON.stringify(payload, null, 2), 'application/json')
  notice.value = t('vocabulary.shareable-word-list-exported')
}
</script>

<style scoped>
.wordbook-controls { display: grid; gap: var(--anth-space-2); }
.wordbook-controls .management-controls { margin-block: var(--anth-space-2); }
.wordbook-controls summary { cursor: pointer; }
.word-importance { width: 4rem; }
.word-page { width: 5rem; }
.word-map { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 20rem), 1fr)); gap: var(--anth-space-3); }
.word-map > section { border: var(--border-width-thin) solid var(--border-ink); padding: var(--anth-space-3); min-width: 0; }
.word-map h4 { margin-top: 0; }
.word-map ul { display: grid; gap: var(--anth-space-2); list-style: none; padding: 0; }
.word-map li { overflow-wrap: anywhere; }
.vocab-management { display: grid; gap: var(--anth-space-4); }
.management-head, .list-head, .management-controls, .management-tools {
  display: flex; align-items: center; flex-wrap: wrap; gap: var(--anth-space-2);
}
.management-head, .list-head { justify-content: space-between; }
.management-head h2, .list-head h3, .management-row p { margin: 0; }
.management-tools, .word-browser, .manual-card { padding: var(--anth-space-4); }
.word-browser { display: grid; gap: var(--anth-space-3); }
.list-head p { margin: .25rem 0 0; }
.learned-toggle { display: inline-flex; align-items: center; gap: .35rem; white-space: nowrap; }
.list-head .section-meta { margin-inline-start: .35rem; font-weight: normal; }
.management-controls .input { width: auto; max-width: 100%; }
.management-controls .management-search { flex: 1 1 12rem; }
.online-tools { padding-block: var(--anth-space-2); border-block-start: 1px solid var(--anth-rule); }
.manual-card summary { cursor: pointer; font-weight: 600; }
.manual-form { display: flex; flex-wrap: wrap; align-items: end; gap: var(--anth-space-2); margin-block-start: var(--anth-space-3); }
.manual-form label { display: grid; gap: .25rem; flex: 1 1 10rem; }
.management-row { grid-template-columns: minmax(0, 1fr) auto; }
.management-term { font-family: var(--anth-font-serif); }
.management-row p { overflow-wrap: anywhere; }
.management-row .list-row-trail { flex-wrap: wrap; justify-content: end; }
.management-row .list-assignment { width: auto; max-width: 12rem; min-height: 2rem; font-size: var(--anth-text-small-size); }
.file-import { cursor: pointer; }
.file-import:focus-within { outline: 2px solid var(--anth-accent); outline-offset: 2px; }
.file-import.is-disabled { opacity: .5; cursor: default; }
.remove-dialog { max-width: min(28rem, calc(100vw - 2rem)); }
.word-edit-form { display: grid; gap: var(--anth-space-2); }
.word-edit-form h3, .word-edit-form p { margin: 0; }
.word-edit-form label { display: grid; gap: .25rem; }
.remove-dialog::backdrop { background: #1f1d1a70; }
@media (max-width: 640px) {
  .management-row { grid-template-columns: 1fr; }
  .management-row .list-row-trail { justify-content: start; }
}
</style>
