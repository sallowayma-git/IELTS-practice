/** Three soft notes. Opening the clock was a click, so audio may play. */
export function playChime() {
  const audio = new AudioContext()
  const start = audio.currentTime
  for (const [index, frequency] of [659, 784, 988].entries()) {
    const at = start + index * 0.28
    const tone = audio.createOscillator()
    const volume = audio.createGain()
    tone.frequency.value = frequency
    volume.gain.setValueAtTime(0, at)
    volume.gain.linearRampToValueAtTime(0.18, at + 0.03)
    volume.gain.exponentialRampToValueAtTime(0.001, at + 1.1)
    tone.connect(volume).connect(audio.destination)
    tone.start(at)
    tone.stop(at + 1.2)
  }
  setTimeout(() => audio.close(), 2500)
}
