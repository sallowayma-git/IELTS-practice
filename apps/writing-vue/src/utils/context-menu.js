const TEXT_INPUT_TYPES = new Set(['text', 'search', 'email', 'url', 'tel', 'password', 'number'])

export function isTextEditingTarget(target) {
    return target instanceof HTMLTextAreaElement
        || (target instanceof HTMLInputElement && TEXT_INPUT_TYPES.has(target.type))
        || (target instanceof HTMLElement && target.isContentEditable)
}

export function installContextMenuPolicy() {
    // Let component handlers run before suppressing the WebView's default menu.
    window.addEventListener('contextmenu', (event) => {
        if (!isTextEditingTarget(event.target)) event.preventDefault()
    })
}
