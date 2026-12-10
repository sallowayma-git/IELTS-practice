<template>
  <RouterLink v-slot="{ href, navigate }" :to="historyBack || fallback" custom>
    <a :href="href" @click="returnToHistory(router, route, $event) || navigate($event)">
      <slot v-if="historyBack" name="history">{{ t('reading.back-to-history') }}</slot>
      <slot v-else />
    </a>
  </RouterLink>
</template>

<script setup>
import { t } from '../../../i18n/index.js'
import { computed } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { historyReturnPath, returnToHistory } from '../return.js'

defineProps({ fallback: { type: [String, Object], default: '/history' } })
const router = useRouter()
const route = useRoute()
const historyBack = computed(() => historyReturnPath(route))
</script>
