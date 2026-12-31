<script setup lang="ts">
import { NPagination } from 'naive-ui'

import { pageSizes } from './pagination'

withDefaults(
    defineProps<{
        itemCount: number
        countUnit?: string
        page: number
        pageCount?: number
        pageSize: number
        pageSlot?: number
    }>(),
    { countUnit: '条', pageSlot: 9 },
)
const emit = defineEmits<{
    'update:page': [page: number]
    'update:pageSize': [size: number]
}>()

function submitPageJump(event: KeyboardEvent) {
    const input = event.target
    if (input instanceof HTMLInputElement && !input.readOnly && !event.isComposing) input.blur()
}
</script>

<template>
    <nav class="pagination-bar" @keydown.enter="submitPageJump">
        <span class="pagination-total">共 {{ itemCount }} {{ countUnit }}</span>
        <n-pagination
            class="pagination-controls"
            size="medium"
            show-quick-jumper
            show-size-picker
            show-quick-jump-dropdown
            :page="page"
            v-bind="pageCount === undefined ? { itemCount } : { pageCount }"
            :page-size="pageSize"
            :page-sizes="pageSizes"
            :page-slot="pageSlot"
            @update:page="emit('update:page', $event)"
            @update:page-size="emit('update:pageSize', $event)"
        />
    </nav>
</template>

<style scoped>
.pagination-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 16px;
}
.pagination-total {
    color: var(--archive-muted);
    font-size: 13px;
    white-space: nowrap;
}
.pagination-controls {
    margin-inline-start: auto;
    min-width: 0;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 8px 4px;
}
.pagination-bar :deep(.pagination-controls > *) {
    margin: 0;
}
</style>
