<script setup lang="ts">
import { NCard, NTag } from 'naive-ui'

import MarkdownContent from '../MarkdownContent.vue'

defineProps<{
    label: string
    points?: string | null | undefined
    notes?: string | null
    unavailable?: boolean
}>()
</script>

<template>
    <n-card
        size="small"
        :theme-overrides="unavailable ? {} : { color: 'var(--archive-missing-surface)' }"
    >
        <div class="missing-row">
            <div class="missing-text">
                <div class="missing-heading">
                    <strong>{{ label }}</strong>
                    <span v-if="points != null">({{ points }} 分)</span>
                    <n-tag size="small" type="warning" :bordered="false">{{
                        unavailable ? '暂不可读取' : '尚未收录'
                    }}</n-tag>
                </div>
                <markdown-content v-if="notes" :text="notes" />
                <p v-else
                    ><slot>{{
                        unavailable
                            ? '该题目版本暂不可读取。'
                            : '该题位尚未收录。可核对可见的原卷材料。'
                    }}</slot></p
                >
            </div>
            <slot name="actions" />
        </div>
    </n-card>
</template>

<style scoped>
.missing-row,
.missing-heading {
    display: flex;
    align-items: center;
    gap: 8px;
}
.missing-row {
    justify-content: space-between;
    align-items: flex-start;
    gap: 12px;
}
.missing-heading {
    flex-wrap: wrap;
    color: var(--archive-muted);
}
.missing-heading strong {
    color: var(--archive-text);
    font-variant-numeric: tabular-nums;
}
.missing-text {
    display: grid;
    gap: 8px;
    min-width: 0;
}
.missing-text p {
    margin: 0;
    color: var(--archive-muted);
}
</style>
