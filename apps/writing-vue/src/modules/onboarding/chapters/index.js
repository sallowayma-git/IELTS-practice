import start from './start.js'
import library from './library.js'
import reading from './reading.js'
import writing from './writing.js'
import listening from './listening.js'
import notebook from './notebook.js'
import vocabulary from './vocabulary.js'
import history from './history.js'
import settings from './settings.js'

// Tour order. A chapter with no steps is skipped by the tour.
export const TOUR_CHAPTERS = [start, library, reading, writing, listening, notebook, vocabulary, history, settings]
