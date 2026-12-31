<script setup lang="ts">
import { NPageHeader, NTabPane, NTabs } from 'naive-ui'
import { onMounted, onUnmounted, ref } from 'vue'

defineProps<{
    bodyLabel: string
    sidebarLabel: string
    sourcesLabel?: string
    historyEager?: boolean
}>()
const tab = defineModel<string>('tab', { default: 'body' })

const header = ref<HTMLElement>()
const heading = ref<HTMLElement>()
const compact = ref(false)
const fullHeight = ref(0)
const compactHeight = ref(0)
let frame = 0
let observer: ResizeObserver | undefined

function measure() {
    frame = 0
    if (!header.value || !heading.value) return
    if (compact.value) compactHeight.value = heading.value.offsetHeight
    else fullHeight.value = heading.value.offsetHeight
    compact.value = header.value.getBoundingClientRect().bottom <= 0
}

function scheduleMeasure() {
    if (!frame) frame = requestAnimationFrame(measure)
}

onMounted(() => {
    measure()
    window.addEventListener('scroll', scheduleMeasure, { passive: true })
    window.addEventListener('resize', scheduleMeasure)
    observer = new ResizeObserver(scheduleMeasure)
    if (header.value) observer.observe(header.value)
    if (heading.value) observer.observe(heading.value)
})

onUnmounted(() => {
    window.removeEventListener('scroll', scheduleMeasure)
    window.removeEventListener('resize', scheduleMeasure)
    observer?.disconnect()
    cancelAnimationFrame(frame)
})
</script>

<template>
    <div
        class="reading-detail"
        :style="compactHeight ? { '--reading-bar-height': compactHeight + 'px' } : undefined"
    >
        <slot name="breadcrumbs" />
        <header ref="header" :style="compact ? { minHeight: fullHeight + 'px' } : undefined">
            <div ref="heading" :class="{ 'reading-sticky-header': compact }">
                <n-page-header class="reading-heading" :class="{ 'archive-container': compact }">
                    <template #title>
                        <div class="reading-title"><slot name="title" /></div>
                        <div v-if="$slots.metadata" class="reading-metadata"
                            ><slot name="metadata"
                        /></div>
                    </template>
                    <template #extra>
                        <div class="reading-actions"><slot name="actions" /></div>
                    </template>
                </n-page-header>
            </div>
        </header>
        <n-tabs v-model:value="tab" type="line">
            <n-tab-pane name="body" :tab="bodyLabel" display-directive="show:lazy">
                <div class="reading-columns" :class="{ 'with-sidebar': $slots.sidebar }">
                    <div class="reading-body"><slot /></div>
                    <aside v-if="$slots.sidebar" class="reading-sidebar" :aria-label="sidebarLabel">
                        <slot name="sidebar" />
                    </aside>
                </div>
            </n-tab-pane>
            <slot name="extra-tabs" />
            <n-tab-pane v-if="$slots.sources" name="sources" :tab="sourcesLabel ?? '来源与审核'"
                ><slot name="sources"
            /></n-tab-pane>
            <n-tab-pane
                v-if="$slots.history"
                name="history"
                tab="版本历史"
                :display-directive="historyEager ? 'show' : 'if'"
                ><slot name="history"
            /></n-tab-pane>
        </n-tabs>
    </div>
</template>

<style scoped>
.reading-detail {
    display: grid;
    gap: 20px;
}
.reading-heading {
    flex-wrap: wrap;
    gap: 12px;
}
.reading-heading :deep(.n-page-header__main),
.reading-heading :deep(.n-page-header__title) {
    min-width: 0;
}
.reading-title {
    margin-bottom: 12px;
    font: 600 28px/36px var(--archive-title-font);
    overflow-wrap: anywhere;
}
.reading-title :slotted(h1) {
    margin: 0;
    font: inherit;
}
.reading-metadata,
.reading-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
}
.reading-metadata {
    color: var(--archive-muted);
}
.reading-actions {
    gap: 10px;
}
.reading-sticky-header {
    position: fixed;
    inset: 0 0 auto;
    z-index: 6;
    background: var(--archive-surface);
    border-bottom: 1px solid var(--archive-border);
}
.reading-sticky-header .reading-heading {
    min-height: 68px;
    padding-block: 6px;
}
.reading-sticky-header .reading-title {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    overflow: hidden;
    margin-bottom: 4px;
    font-size: 18px;
    line-height: 24px;
}
.reading-columns {
    display: grid;
    gap: var(--reading-column-gap, 24px);
}
.reading-columns.with-sidebar {
    grid-template-columns: var(--reading-columns, minmax(0, 3fr) minmax(0, 1fr));
}
.reading-body {
    min-width: 0;
}
.reading-sidebar {
    position: sticky;
    top: calc(var(--reading-bar-height, 68px) + 4px);
    align-self: start;
    min-width: 0;
    max-height: min(75vh, calc(100dvh - var(--reading-bar-height, 68px) - 12px));
    overflow: auto;
    scrollbar-width: thin;
}
@media (max-width: 760px) {
    .reading-columns.with-sidebar {
        grid-template-columns: minmax(0, 1fr);
        gap: 16px;
    }
    .reading-sidebar {
        position: static;
        order: var(--reading-mobile-sidebar-order, 0);
        max-height: none;
        overflow: visible;
    }
}
</style>
