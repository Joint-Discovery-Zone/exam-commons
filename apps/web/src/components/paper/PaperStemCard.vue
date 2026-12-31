<script setup lang="ts">
import { NCard } from 'naive-ui'
defineProps<{ interactive?: boolean }>()
</script>

<template>
    <n-card size="small" class="stem-card" :class="{ 'stem-interactive': interactive }"
        ><slot
    /></n-card>
</template>

<style scoped>
.stem-card {
    position: relative;
}
.stem-interactive {
    cursor: pointer;
    transition: border-color 120ms;
}
.stem-interactive:hover,
.stem-interactive:focus-within {
    border-color: var(--archive-primary);
}
.stem-interactive :deep(.question-node) {
    padding-inline-end: 22px;
}
.stem-interactive :deep(.question-node .question-node) {
    padding-inline-end: 0;
}
</style>
