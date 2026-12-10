/**
 * Scrim click closes only when the press and the release both landed on the
 * scrim itself, so dragging a text selection out of a panel never dismisses.
 * Usage: `<div class="settings-detail-modal" v-on="scrim">`.
 */
export function useScrimDismiss(close) {
  let pressedOnScrim = false
  return {
    mousedown(event) {
      pressedOnScrim = event.target === event.currentTarget
    },
    click(event) {
      const dismiss = pressedOnScrim && event.target === event.currentTarget
      pressedOnScrim = false
      if (dismiss) close()
    }
  }
}
