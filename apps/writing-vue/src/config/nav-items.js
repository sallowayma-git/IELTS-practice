import { t } from '../i18n/index.js'
import { featureFlags } from './feature-flags.js'
import { coachDisplayName } from '../modules/companion/coach-name.js'
import { lanBlocksNavKey } from '../utils/lan-mode.js'

// Top-nav catalog. Array order is the default order; users may reorder and
// hide entries via useNavLayout. `pinned` entries can be reordered but never hidden.

// Each entry owns the path prefixes it represents; the first match wins.
// Entries that share a route are told apart by `view`, the route's `view` query
// ('' when it has none).
// `sub` entries render as a second row while their parent is active.
const libraryView = (view) => ({ path: '/', query: { view } })

export const NAV_ITEMS = [
  { key: 'overview', to: '/', get label() { return t('shell.overview') }, match: ['/'], view: '', pinned: true },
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
      { key: 'listening', to: '/listening', get label() { return t('shell.listening') }, match: ['/listening'] },
      { key: 'mine', to: '/my-questions', get label() { return t('authoring.my-questions') }, match: ['/my-questions'] },
      { key: 'sets', to: '/sets', get label() { return t('sets.my-sets') }, match: ['/sets'] }
    ].filter((item) => !lanBlocksNavKey(item.key))
  },
  ...(featureFlags.learnerModelV1
    ? [{ key: 'learner', to: '/reading/learner', get label() { return t('shell.skills') }, match: ['/reading/learner'] }]
    : []),
  {
    key: 'vocabulary',
    to: '/vocabulary',
    get label() { return t('shell.vocabulary') },
    match: ['/vocabulary'],
    sub: [
      { key: 'study', to: '/vocabulary', get label() { return t('shell.study-words') }, match: ['/vocabulary'], view: '' },
      { key: 'words', to: { path: '/vocabulary', query: { view: 'words' } }, get label() { return t('shell.word-lists') }, match: ['/vocabulary'], view: 'words' }
    ]
  },
  { key: 'notebook', to: '/notebook', get label() { return t('shell.notebook') }, match: ['/notebook'] },
  { key: 'history', to: '/history', get label() { return t('shell.history') }, match: ['/history'] },
  { key: 'more', to: libraryView('more'), get label() { return t('shell.more') }, match: ['/'], view: 'more' },
  { key: 'settings', to: '/settings', get label() { return t('settings.settings') }, match: ['/settings'], pinned: true }
].filter((item) => !lanBlocksNavKey(item.key))
