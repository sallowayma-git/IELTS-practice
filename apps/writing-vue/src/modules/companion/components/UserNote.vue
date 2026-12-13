<template>
  <div class="co-note-row">
    <p class="co-note" :class="{ 'is-pending': message.local }">{{ message.content }}<small v-for="label in message.referenceLabels" :key="label" class="co-reference-label">@{{ label }}</small></p>
  </div>
</template>

<script setup>
defineProps({ message: { type: Object, required: true } })
</script>
