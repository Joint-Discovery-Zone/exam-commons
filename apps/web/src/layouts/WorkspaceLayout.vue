<script setup lang="ts">
import { useRoute } from 'vue-router'

import { userId } from '../api/auth'

const route = useRoute()
</script>

<template>
    <router-view v-if="userId" :key="route.path + ':' + userId" />
    <main v-else class="archive-container workspace">
        <h1>请登录后继续</h1>
        <router-link :to="{ name: 'account', query: { redirect: route.fullPath } }"
            >登录</router-link
        >
    </main>
</template>

<style>
.workspace {
    padding-block: 32px 48px;
}
.workspace,
.task-bar {
    --exam-green: color-mix(in srgb, var(--archive-primary) 10%, var(--archive-surface));
}
.workspace h1 {
    margin: 0 0 8px;
    font-family: var(--archive-title-font);
    line-height: 1.25;
}
.workspace-summary {
    margin-bottom: 24px;
}
.workspace-columns {
    display: grid;
    grid-template-columns: repeat(12, minmax(0, 1fr));
    align-items: start;
    gap: 24px;
}
.workspace-columns > :first-child {
    grid-column: span 9;
    min-width: 0;
}
.workspace-outline {
    grid-column: span 3;
    position: sticky;
    top: 96px;
    --question-outline-height: calc(100dvh - 112px);
}
.exam-badge {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 5px 9px;
    border-radius: 6px;
    white-space: nowrap;
    background: var(--exam-green);
    color: var(--archive-primary);
    font-variant-numeric: tabular-nums;
}
@media (max-width: 900px) {
    .workspace-columns {
        grid-template-columns: minmax(0, 1fr);
    }
    .workspace-columns > :first-child,
    .workspace-outline {
        grid-column: auto;
    }
    .workspace-outline {
        position: static;
        --question-outline-height: none;
    }
}
</style>
