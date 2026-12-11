<template>
  <ul v-if="citations.length" class="co-cites" :aria-label="t('companion.citations')">
    <li v-for="ref in citations" :key="`${ref.kind}:${ref.id}`">
      <button v-if="isNavigableRef(ref)" class="co-chip" :class="`co-chip--${ref.kind}`" type="button" @click="$emit('open', ref)">
        {{ label(ref) }}
      </button>
      <span v-else class="co-chip" :class="`co-chip--${ref.kind}`">{{ label(ref) }}</span>
    </li>
  </ul>
</template>

<script setup>
import { t } from '@/i18n/index.js'
import { isNavigableRef } from '../refs.js'

defineProps({ citations: { type: Array, default: () => [] } })
defineEmits(['open'])

const label = (ref) => ref.label || t(`companion.ref-${ref.kind}`)
</script>
