import start from './start.js'
import overview from './overview.js'
import library from './library.js'
import practice from './practice.js'
import writing from './writing.js'
import vocabulary from './vocabulary.js'
import notebook from './notebook.js'
import history from './history.js'
import settings from './settings.js'

// Tour order: the welcome card, then one chapter per screen. In each chapter
// steps[0] is the overview card of that screen and the rest are its details.
export const TOUR_CHAPTERS = [start, overview, library, practice, writing, vocabulary, notebook, history, settings]
