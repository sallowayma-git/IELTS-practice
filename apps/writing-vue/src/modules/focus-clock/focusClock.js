import { readonly, shallowRef } from 'vue'

// One full-screen clock for the app, mounted in App.vue.
const session = shallowRef(null)
export const focusSession = readonly(session)

/** `mode`: 'clock' shows the time, 'up' counts up, 'down' counts down. `task` collects the focused time. */
export function openFocusClock({ mode = 'clock', task = null } = {}) {
  session.value = { mode, task: task && { id: task.id, title: task.title, parentId: task.parentId, occurrence: task.occurrence } }
}

export function closeFocusClock() {
  session.value = null
}
