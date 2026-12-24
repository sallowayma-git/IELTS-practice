import { isLanMode } from './lan-mode.js'

const TEXT_INPUT_TYPES = new Set(['text', 'search', 'email', 'url', 'tel', 'password', 'number'])

export function isTextEditingTarget(target) {
    return target instanceof HTMLTextAreaElement
        || (target instanceof HTMLInputElement && TEXT_INPUT_TYPES.has(target.type))
        || (target instanceof HTMLElement && target.isContentEditable)
}

const NATIVE_MENU_TARGETS = 'a, img, button, [role="button"]'
// On the tablet a held finger picks up a drag option instead of opening the system
// menu, and a highlight that opens the dictionary is still text to select.
const TABLET_MENU_TARGETS = 'a, img, button, [role="button"]:not(.hl), .drag-item, .draggable-word, [draggable]'

// A touch long-press is how Android starts text selection; cancelling its
// contextmenu cancels the selection. Interactive elements keep the old policy.
export function isTouchTextPress(event) {
    const targets = isLanMode() ? TABLET_MENU_TARGETS : NATIVE_MENU_TARGETS
    return event.pointerType === 'touch'
        && !(event.target instanceof Element && event.target.closest(targets))
}

export function shouldBlockContextMenu(event) {
    return !isTextEditingTarget(event.target) && !isTouchTextPress(event)
}

export function installContextMenuPolicy() {
    // Let component handlers run before suppressing the WebView's default menu.
    window.addEventListener('contextmenu', (event) => {
        if (shouldBlockContextMenu(event)) event.preventDefault()
    })
}
