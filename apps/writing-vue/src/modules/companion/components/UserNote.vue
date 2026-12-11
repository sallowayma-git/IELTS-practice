<template>
  <div class="co-note-row">
    <p class="co-note" :class="{ 'is-pending': message.local }">{{ message.content }}</p>
  </div>
</template>

<script setup>
defineProps({ message: { type: Object, required: true } })
</script>
