import { onBeforeUnmount, onMounted } from 'vue'

// Only the topmost open dialog answers Escape.
const stack = []

function onKeydown(event) {
  // IME composition (keyCode 229) and keys another handler already took are not ours.
  if (event.isComposing || event.keyCode === 229 || event.defaultPrevented) return
  if (event.key === 'Escape') stack[stack.length - 1]?.()
}

export function useEscapeClose(close) {
  onMounted(() => {
    if (!stack.length) document.addEventListener('keydown', onKeydown)
    stack.push(close)
  })
  onBeforeUnmount(() => {
    const index = stack.lastIndexOf(close)
    if (index >= 0) stack.splice(index, 1)
    if (!stack.length) document.removeEventListener('keydown', onKeydown)
  })
}
