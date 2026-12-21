import { onBeforeUnmount, onMounted } from 'vue'

/** Calls `close` when a press lands outside `box`. */
export function useOutsidePress(box, close) {
  const onPress = (event) => {
    if (box.value && !box.value.contains(event.target)) close()
  }
  onMounted(() => document.addEventListener('pointerdown', onPress, true))
  onBeforeUnmount(() => document.removeEventListener('pointerdown', onPress, true))
}
