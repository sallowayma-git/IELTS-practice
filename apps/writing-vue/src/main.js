import { createApp } from 'vue'
import { createRouter, createWebHashHistory } from 'vue-router'
import App from './App.vue'
import { initializeAppearance } from './composables/appearance.js'
import { useAppUpdates } from './composables/useAppUpdates.js'
import { historyPosition, installHistoryReturn } from './modules/history/return.js'
import { installPageTransitions } from './composables/usePageTransition.js'
import { installRoutePrefetch } from './composables/useRoutePrefetch.js'
import { featureFlags } from './config/feature-flags.js'
import { installContextMenuPolicy } from './utils/context-menu.js'
import { lanBlocksRoute } from './utils/lan-mode.js'
import './styles/design-system/fonts.css'
import './styles/main.css'
import './styles/design-system/appearance-dark.css'
import './styles/design-system/appearance-nina.css'
import './styles/a11y-performance.css'
import './styles/route-motion.css'

const SESSION_ID_PATTERN = /^[a-z0-9][a-z0-9_-]{0,127}$/i

function isValidSessionId(sessionId) {
    return SESSION_ID_PATTERN.test(String(sessionId || '').trim())
}

// Hash history is the Tauri WebView navigation boundary.
const router = createRouter({
    history: createWebHashHistory(),
    // A new page starts at the top. Back/forward, in-page section switches,
    // hash jumps and a history page with its own saved position keep theirs.
    scrollBehavior(to, from, savedPosition) {
        if (savedPosition || to.hash || to.path === from.path) return false
        if (to.name === 'History' && historyPosition(to.fullPath)) return false
        return { top: 0, left: 0, behavior: 'instant' }
    },
    routes: [
        {
            path: '/',
            name: 'PracticeLibrary',
            meta: { allowUpdatePrompt: true },
            component: () => import('./views/PracticeLibraryPage.vue')
        },
        {
            path: '/writing',
            name: 'Compose',
            component: () => import('./views/ComposePage.vue')
        },
        {
            path: '/writing/simulation',
            name: 'WritingSimulationLibrary',
            component: () => import('./views/WritingSimulationLibraryPage.vue')
        },
        {
            path: '/writing/simulation/:simulationId',
            name: 'WritingSimulation',
            component: () => import('./views/WritingSimulationPage.vue'),
            props: true
        },
        {
            path: '/library',
            name: 'PracticeLibraryAlias',
            redirect: { name: 'PracticeLibrary' }
        },
        ...(featureFlags.learnerModelV1 ? [{
            path: '/reading/learner',
            name: 'ReadingLearnerModel',
            component: () => import('./views/LearnerModelPage.vue')
        }] : []),
        {
            path: '/coach',
            name: 'Coach',
            component: () => import('./modules/companion/CompanionPage.vue')
        },
        {
            path: '/checklist',
            name: 'Checklist',
            meta: { allowUpdatePrompt: true },
            component: () => import('./modules/checklist/ChecklistPage.vue')
        },
        {
            path: '/notebook',
            name: 'Notebook',
            meta: { allowUpdatePrompt: true },
            component: () => import('./views/NotebookPage.vue')
        },
        {
            path: '/vocabulary',
            name: 'Vocabulary',
            component: () => import('./views/VocabularyPage.vue')
        },
        {
            path: '/memory-center',
            name: 'MemoryCenter',
            redirect: { name: 'Notebook' }
        },
        // The agent workbench is a developer surface: off the user nav, and
        // registered only when VITE_FEATURE_AGENT_WORKSPACE_V1=true.
        ...(featureFlags.agentWorkspaceV1 ? [{
            path: '/dev/agent',
            name: 'AgentConsole',
            component: () => import('./views/AgentConsolePage.vue')
        }] : []),
        {
            path: '/agent',
            redirect: featureFlags.agentWorkspaceV1 ? { name: 'AgentConsole' } : { name: 'Notebook' }
        },
        {
            path: '/expressions',
            name: 'Expressions',
            component: () => import('./views/ExpressionsPage.vue')
        },
        {
            path: '/reading-recall/:assetId?',
            name: 'ReadingRecall',
            component: () => import('./views/ReadingRecallPage.vue')
        },
        {
            path: '/reading/:assetId',
            name: 'PracticeReading',
            component: () => import('./views/PracticeReadingPage.vue'),
            props: true
        },
        {
            // Former isolated preview of the unified page; the exam route now
            // renders the same skin, so old links land on it.
            path: '/reading-unified/:assetId',
            redirect: (to) => ({ name: 'PracticeReading', params: { assetId: to.params.assetId } })
        },
        {
            path: '/online-reading-suite/:suiteId',
            name: 'OnlineReadingSuite',
            component: () => import('./views/OnlineReadingSuitePage.vue'),
            props: true
        },
        {
            path: '/reading-suite/:sessionId/review',
            name: 'PracticeReadingSuiteReview',
            component: () => import('./views/PracticeReadingSuiteReviewPage.vue'),
            props: true
        },
        {
            path: '/reading-suite/:sessionId',
            name: 'PracticeReadingSuite',
            component: () => import('./views/PracticeReadingSuitePage.vue'),
            props: true
        },
        {
            path: '/reading/:assetId/review/:sessionId',
            name: 'PracticeReadingReview',
            component: () => import('./views/PracticeReadingPage.vue'),
            props: true
        },
        {
            path: '/listening',
            name: 'ListeningLibrary',
            meta: { allowUpdatePrompt: true },
            component: () => import('./views/ListeningLibraryPage.vue')
        },
        {
            path: '/listening/:assetId',
            name: 'PracticeListening',
            component: () => import('./views/PracticeListeningPage.vue'),
            props: true
        },
        {
            path: '/listening/:assetId/review/:attemptId',
            name: 'PracticeListeningReview',
            component: () => import('./views/PracticeListeningPage.vue'),
            props: true
        },
        {
            path: '/evaluating/:sessionId',
            name: 'Evaluating',
            component: () => import('./views/EvaluatingPage.vue'),
            props: true
        },
        {
            path: '/result/:sessionId',
            name: 'Result',
            component: () => import('./views/ResultPage.vue'),
            props: true
        },
        {
            path: '/topics',
            name: 'TopicManage',
            component: () => import('./views/TopicManagePage.vue')
        },
        {
            path: '/speaking',
            name: 'IdictationSpeaking',
            component: () => import('../../../plug/idictation/SpeakingTopics.vue')
        },
        {
            path: '/history',
            name: 'History',
            meta: { allowUpdatePrompt: true },
            component: () => import('./views/HistoryPage.vue')
        },
        {
            path: '/settings',
            name: 'Settings',
            component: () => import('./views/SettingsPage.vue')
        },
        // Living reference for the paper design system. Dev builds only:
        // the import and the route are dead code in production bundles.
        ...(import.meta.env.DEV ? [{
            path: '/dev/design-system',
            name: 'DesignSystem',
            component: () => import('./views/DesignSystemPage.vue')
        }] : []),
        {
            path: '/:pathMatch(.*)*',
            redirect: { name: 'PracticeLibrary' }
        }
    ]
})

router.beforeEach((to) => {
    if (lanBlocksRoute(to.name)) return { name: 'PracticeLibrary', replace: true }
    if (to.name === 'PracticeLibrary') {
        const view = Array.isArray(to.query.view) ? to.query.view[0] : to.query.view
        if (view === 'practice' || view === 'records') {
            return { name: 'History', query: { activity: 'reading' }, replace: true }
        }
    }
    if (to.name === 'Evaluating' || to.name === 'Result') {
        const sessionId = String(to.params.sessionId || '').trim()
        if (!isValidSessionId(sessionId)) {
            return { name: 'Compose' }
        }
    }
    if (to.name === 'WritingSimulation' && !isValidSessionId(to.params.simulationId)) {
        return { name: 'WritingSimulationLibrary' }
    }
    if (to.name === 'PracticeListeningReview') {
        const attemptId = String(to.params.attemptId || '').trim()
        if (!isValidSessionId(attemptId)) {
            return { name: 'ListeningLibrary' }
        }
    }
    return true
})

// Replacing an active question bank must finish before a new exam can open,
// including browser back, shortcuts, and navigation already loading a route.
router.beforeResolve((to, from) => {
    if (from.name === 'Settings' && to.name !== 'Settings') {
        const { state } = useAppUpdates()
        return !state.content.installing && !state.app.restarting
    }
    return true
})

installHistoryReturn(router)
installPageTransitions(router)
installRoutePrefetch(router)

installContextMenuPolicy()

const app = createApp(App)
app.use(router)
void initializeAppearance().finally(() => {
    app.mount('#app')
    if (typeof window !== 'undefined') {
        try {
            window.dispatchEvent(new CustomEvent('app-runtime-ready'))
        } catch (error) {
            console.warn('[PracticeShell] app-runtime-ready dispatch failed:', error)
        }
    }
})
