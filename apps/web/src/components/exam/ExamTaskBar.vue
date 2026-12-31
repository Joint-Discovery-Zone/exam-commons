<script setup lang="ts">
import { NPageHeader, NTooltip } from 'naive-ui'
import { useRouter } from 'vue-router'
import type { RouteLocationRaw } from 'vue-router'
defineProps<{ back: RouteLocationRaw; title?: string | undefined; review?: boolean }>()
const router = useRouter()
</script>

<template>
    <header class="task-bar">
        <n-page-header class="archive-container task-inner" @back="router.push(back)">
            <template #title>
                <n-tooltip :disabled="!title">
                    <template #trigger
                        ><h1>{{ title || (review ? '答卷回顾' : '自测作答') }}</h1></template
                    >
                    {{ title }}
                </n-tooltip>
            </template>
            <template #extra
                ><div class="task-actions"><slot /></div
            ></template>
        </n-page-header>
        <div v-if="$slots.progress" class="task-progress">
            <slot name="progress" />
        </div>
    </header>
</template>

<style scoped>
.task-bar {
    position: sticky;
    top: 0;
    z-index: 10;
    background: var(--archive-surface);
    border-bottom: 1px solid var(--archive-border);
}
.task-progress {
    position: absolute;
    inset: auto 0 0;
    pointer-events: none;
}
.task-inner :deep(.n-page-header) {
    min-height: 64px;
    gap: 12px;
}
.task-inner :deep(.n-page-header__main),
.task-inner :deep(.n-page-header__title) {
    min-width: 0;
}
.task-inner h1 {
    margin: 0;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 16px;
}
.task-actions {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-inline-start: auto;
}
@media (max-width: 900px) {
    .task-inner :deep(.n-page-header) {
        flex-wrap: wrap;
        padding-block: 10px;
    }
    .task-actions {
        flex-wrap: wrap;
    }
}
@media (max-width: 540px) {
    .task-actions {
        width: 100%;
        justify-content: space-between;
        gap: 6px;
    }
}
</style>
