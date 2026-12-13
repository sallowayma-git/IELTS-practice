<template>
  <Teleport to="body">
    <div class="nina-shower" inert aria-hidden="true">
      <span v-for="(size, i) in sizes" :key="i" :style="{
        left: (5 + i * 10) + '%', animationDelay: ((i * 7) % 10) * 90 + 'ms',
        '--sway': (i % 2 ? 24 : -24) + 'px', '--rest': (18 + i * 19 % 58) + '%'
      }">
        <MoodMascot mood="joyful" :size="size" />
      </span>
    </div>
  </Teleport>
</template>

<script setup>
import { onBeforeUnmount } from 'vue'
import MoodMascot from '@/components/mascot/MoodMascot.vue'

const emit = defineEmits(['done'])
const sizes = [42, 64, 48, 38, 58, 44, 66, 40, 54, 46]
const timer = setTimeout(() => emit('done'), 3500)
onBeforeUnmount(() => clearTimeout(timer))
</script>

<style scoped>
.nina-shower { position: fixed; inset: 0; z-index: 10000; pointer-events: none; overflow: hidden; }
.nina-shower > span { position: absolute; top: -72px; animation: nina-fall 2.55s ease-in both; }
@keyframes nina-fall {
  from { transform: translateX(-50%) rotate(-12deg); }
  50% { transform: translate(calc(-50% + var(--sway)), 48vh) rotate(15deg); }
  to { transform: translate(-50%, calc(100vh + 90px)) rotate(-8deg); }
}
@media (prefers-reduced-motion: reduce) {
  .nina-shower > span { top: var(--rest); transform: translateX(-50%); animation: nina-fade 1s both; }
  @keyframes nina-fade { from, to { opacity: 0; } 40% { opacity: 1; } }
}
</style>
