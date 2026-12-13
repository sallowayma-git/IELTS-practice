import { t } from '../i18n/index.js'
import { featureFlags } from './feature-flags.js'
import { coachDisplayName } from '../modules/companion/coach-name.js'

// Top-nav catalog. Array order is the default order; users may reorder and
// hide entries via useNavLayout. `pinned` entries can be reordered but never hidden.

// Each entry owns the path prefixes it represents; the first match wins.
// Library entries share route '/' and are told apart by their `view` query.
// `sub` entries render as a second row while their parent is active.
const libraryView = (view) => ({ path: '/', query: view === 'overview' ? {} : { view } })

export const NAV_ITEMS = [
  { key: 'overview', to: libraryView('overview'), get label() { return t('shell.overview') }, match: ['/'], view: 'overview', pinned: true },
  { key: 'checklist', to: '/checklist', get label() { return t('checklist.title') }, match: ['/checklist'] },
  { key: 'coach', to: '/coach', get label() { return coachDisplayName() }, match: ['/coach'] },
  {
    key: 'browse',
    to: libraryView('browse'),
    get label() { return t('shell.question-bank') },
    match: ['/'],
    view: 'browse',
    sub: [
      { key: 'reading', to: libraryView('browse'), get label() { return t('settings.reading') }, match: ['/'], view: 'browse' },
      { key: 'writing', to: '/topics', get label() { return t('settings.writing') }, match: ['/topics', '/writing', '/evaluating/', '/result/'] },
      { key: 'listening', to: '/listening', get label() { return t('shell.listening') }, match: ['/listening'] }
    ]
  },
  ...(featureFlags.learnerModelV1
    ? [{ key: 'learner', to: '/reading/learner', get label() { return t('shell.skills') }, match: ['/reading/learner'] }]
    : []),
  { key: 'vocabulary', to: '/vocabulary', get label() { return t('shell.vocabulary') }, match: ['/vocabulary'] },
  { key: 'notebook', to: '/notebook', get label() { return t('shell.notebook') }, match: ['/notebook'] },
  { key: 'history', to: '/history', get label() { return t('shell.history') }, match: ['/history'] },
  { key: 'more', to: libraryView('more'), get label() { return t('shell.more') }, match: ['/'], view: 'more' },
  { key: 'settings', to: '/settings', get label() { return t('settings.settings') }, match: ['/settings'], pinned: true }
]
