<script setup lang="ts">
import { NListItem } from 'naive-ui'
import type { RouteLocationRaw } from 'vue-router'

defineProps<{ title: string; truncate?: boolean; to?: RouteLocationRaw | undefined }>()
</script>

<template>
    <n-list-item style="padding: 0">
        <div class="result-row">
            <component :is="to ? 'router-link' : 'div'" :to="to" class="result-main">
                <div class="result-title">
                    <slot name="title"><h3 :class="{ snippet: truncate }">{{ title }}</h3></slot>
                    <slot name="tags" />
                </div>
                <div v-if="$slots.meta" class="result-meta"><slot name="meta" /></div>
            </component>
            <div v-if="$slots.secondary" class="result-secondary"><slot name="secondary" /></div>
        </div>
    </n-list-item>
</template>

<style scoped>
.result-row {
    display: flex;
}
.result-main {
    flex: 1;
    min-width: 0;
    padding: 16px 24px;
}
a.result-main {
    color: inherit;
    text-decoration: none;
    cursor: pointer;
}
a.result-main:hover h3,
a.result-main:focus-visible h3 {
    color: var(--archive-primary);
}
.result-row a.result-main:focus-visible {
    outline-offset: -3px;
}
.result-secondary {
    align-self: center;
    padding-right: 24px;
}
.result-title {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
}
.result-title h3 {
    margin: 0;
    font-size: 16px;
    font-weight: 600;
    line-height: 24px;
    overflow-wrap: anywhere;
}
.snippet {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    overflow: hidden;
}
.result-meta {
    margin-top: 4px;
    color: var(--archive-muted);
    font-size: 14px;
    line-height: 22px;
}
</style>
