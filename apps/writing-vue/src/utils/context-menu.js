const TEXT_INPUT_TYPES = new Set(['text', 'search', 'email', 'url', 'tel', 'password', 'number'])

export function isTextEditingTarget(target) {
    return target instanceof HTMLTextAreaElement
        || (target instanceof HTMLInputElement && TEXT_INPUT_TYPES.has(target.type))
        || (target instanceof HTMLElement && target.isContentEditable)
}

const NATIVE_MENU_TARGETS = 'a, img, button, [role="button"]'

// A touch long-press is how Android starts text selection; cancelling its
// contextmenu cancels the selection. Interactive elements keep the old policy.
export function isTouchTextPress(event) {
    return event.pointerType === 'touch'
        && !(event.target instanceof Element && event.target.closest(NATIVE_MENU_TARGETS))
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
