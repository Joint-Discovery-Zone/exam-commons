<script setup lang="ts" generic="Entry extends { key: string; label: string }">
import { Bookmark } from '@vicons/ionicons5'
import { NBadge, NButton, NCard, NIcon, NTooltip } from 'naive-ui'
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'

import type { PaperHeading } from 'exam-commons-markdown'

const props = defineProps<{
    groups: { heading?: PaperHeading; items: Entry[] }[]
    state: (entry: Entry) => string
    isMarked?: (entry: Entry) => boolean
    current?: string
    answered?: number
    total?: number
    mode?: 'reading' | 'review'
}>()
const emit = defineEmits<{ select: [entry: Entry]; jump: [anchor: string] }>()
const markLabel = (entry: Entry) => (props.isMarked?.(entry) ? ' · 已标记' : '')
const legend = computed(() => {
    const states = new Set<string>()
    let hasMarked = false
    for (const { items } of props.groups) {
        for (const entry of items) {
            states.add(props.state(entry))
            if (props.mode === 'reading' && entry.key === props.current) states.add('当前题目')
            if (props.isMarked?.(entry)) hasMarked = true
        }
    }

    const labels =
        props.mode === 'review'
            ? ['满分', '部分得分', '不得分', '暂未评分']
            : props.mode === 'reading'
              ? ['当前题目', '缺题']
              : ['已作答', '未作答', '缺题']
    return { labels: labels.filter((label) => states.has(label)), hasMarked }
})
const firstHeadingLevel = computed(() =>
    Math.min(6, ...props.groups.map((group) => group.heading?.depth ?? 6)),
)
const outline = ref<HTMLElement>()

function revealCurrent() {
    const scroller = outline.value
    if (!scroller || scroller.scrollHeight <= scroller.clientHeight) return
    const current = scroller.querySelector<HTMLElement>('.outline-cell[aria-current]')
    if (!current?.getClientRects().length) return
    const tile = current.getBoundingClientRect()
    const top = scroller.getBoundingClientRect().top + scroller.clientTop
    const bottom = top + scroller.clientHeight
    if (tile.top < top + 4) scroller.scrollTop += tile.top - top - 4
    else if (tile.bottom > bottom - 4) scroller.scrollTop += tile.bottom - bottom + 4
}

watch([() => props.current, () => props.groups], revealCurrent, { flush: 'post' })
onMounted(() => {
    revealCurrent()
    window.addEventListener('resize', revealCurrent)
})
onUnmounted(() => window.removeEventListener('resize', revealCurrent))
</script>

<template>
    <n-card
        class="outline-card"
        :class="{ 'review-outline': mode === 'review' }"
        size="small"
        title="题号目录"
    >
        <template v-if="answered !== undefined && total !== undefined" #header-extra
            ><span class="outline-count">已答 {{ answered }} / {{ total }} 题</span></template
        >
        <div ref="outline" class="outline-groups">
            <div
                v-for="(group, index) in groups"
                :key="index"
                class="outline-group"
                :style="
                    group.heading
                        ? { '--outline-indent': group.heading.depth - firstHeadingLevel }
                        : undefined
                "
            >
                <div
                    v-if="group.heading"
                    class="outline-heading"
                    role="heading"
                    :aria-level="group.heading.depth"
                    :class="{ 'outline-heading-root': group.heading.depth === firstHeadingLevel }"
                    >{{ group.heading.label }}</div
                >
                <div v-if="group.items.length" class="outline-grid">
                    <template v-if="mode === 'reading' && !isMarked">
                        <a
                            v-for="entry in group.items"
                            :key="entry.key"
                            :href="'#' + entry.key"
                            :aria-current="current === entry.key ? 'location' : undefined"
                            :aria-label="`第 ${entry.label} 题${state(entry) === '缺题' ? ' · 缺题' : ''}`"
                            :class="['outline-cell', state(entry)]"
                            @click.prevent="emit('jump', entry.key)"
                        >
                            {{ entry.label }}
                        </a>
                    </template>
                    <template v-else>
                        <n-badge
                            v-for="entry in group.items"
                            :key="entry.key"
                            class="outline-badge"
                            :show="isMarked?.(entry) ?? false"
                            :offset="[-2, -1]"
                            color="var(--archive-surface)"
                        >
                            <template #value>
                                <n-icon
                                    :component="Bookmark"
                                    color="var(--exam-mark-color)"
                                    aria-hidden="true"
                                />
                            </template>
                            <a
                                v-if="mode"
                                :href="(mode === 'review' ? '#review-' : '#') + entry.key"
                                :aria-current="current === entry.key ? 'location' : undefined"
                                :aria-label="
                                    mode === 'review'
                                        ? `定位第 ${entry.label} 题 · ${state(entry)}${markLabel(entry)}`
                                        : `第 ${entry.label} 题${state(entry) === '缺题' ? ' · 缺题' : ''}`
                                "
                                :class="['outline-cell', state(entry)]"
                                @click.prevent="emit('jump', entry.key)"
                            >
                                {{ entry.label }}
                            </a>
                            <n-tooltip v-else>
                                <template #trigger>
                                    <n-button
                                        size="small"
                                        quaternary
                                        :class="['outline-cell', state(entry)]"
                                        :aria-current="current === entry.key ? 'true' : undefined"
                                        :aria-label="`第 ${entry.label} 题 · ${state(entry)}${markLabel(entry)}`"
                                        @click="emit('select', entry)"
                                    >
                                        {{ entry.label }}
                                    </n-button>
                                </template>
                                {{ state(entry) }}{{ markLabel(entry) }}
                            </n-tooltip>
                        </n-badge>
                    </template>
                </div>
            </div>
        </div>
        <div v-if="legend.labels.length || legend.hasMarked" class="outline-legend">
            <span v-for="label in legend.labels" :key="label"
                ><i :class="['outline-swatch', label]" aria-hidden="true" />{{ label }}</span
            >
            <span v-if="legend.hasMarked">
                <n-icon
                    class="outline-mark-legend"
                    :component="Bookmark"
                    color="var(--exam-mark-color)"
                    aria-hidden="true"
                />
                已标记
            </span>
        </div>
    </n-card>
</template>

<style scoped>
.outline-count {
    white-space: nowrap;
    font-size: 12px;
    color: var(--archive-muted);
    font-variant-numeric: tabular-nums;
}
.outline-card {
    max-height: var(--question-outline-height, none);
}
.outline-card > :deep(.n-card-content) {
    display: flex;
    flex-direction: column;
    min-height: 0;
}
.outline-groups {
    display: grid;
    align-content: start;
    gap: 12px;
    min-height: 0;
    overflow-y: auto;
    scrollbar-width: thin;
    padding: 4px;
    margin: -4px;
}
.outline-group {
    padding-inline-start: calc(var(--outline-indent, 0) * 8px);
}
.outline-heading {
    color: var(--archive-muted);
    font-size: 13px;
    line-height: 1.45;
    overflow-wrap: anywhere;
}
.outline-heading-root {
    color: var(--archive-text);
    font-weight: 600;
}
.outline-heading + .outline-grid {
    margin-top: 6px;
}
.outline-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, 32px);
    gap: 8px;
    padding: 0;
}
.outline-cell,
.outline-swatch {
    border: 1px solid var(--archive-border);
    border-radius: 5px;
    background: var(--archive-background);
    color: var(--archive-text);
}
.outline-mark-legend {
    font-size: 12px;
}
.outline-badge > :deep(.n-badge-sup) {
    width: 12px;
    height: 12px;
    padding: 0;
    border-radius: 2px;
    font-size: 12px;
    pointer-events: none;
}
.outline-cell {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    padding: 0;
    margin: 0;
    font-variant-numeric: tabular-nums;
    text-decoration: none;
}
.outline-cell.已作答,
.outline-legend .已作答 {
    color: var(--archive-primary);
    border-color: var(--archive-primary);
    background: var(--exam-green);
}
.部分已答 {
    color: var(--archive-primary);
}
.outline-cell.缺题,
.outline-legend .缺题 {
    color: var(--archive-missing-text);
    background: var(--archive-missing-surface);
}
.outline-cell[aria-current='true'],
.outline-cell:focus-within {
    outline: 2px solid var(--archive-primary);
    outline-offset: 2px;
}
.outline-card:not(.review-outline) .outline-cell[aria-current='location'],
.outline-legend .当前题目 {
    border-color: var(--archive-primary);
    color: var(--archive-primary);
    background: color-mix(in srgb, var(--archive-primary) 10%, var(--archive-surface));
}
.review-outline :is(.outline-cell, .outline-swatch) {
    color: var(--grade-color);
    border-color: color-mix(in srgb, var(--grade-color) 45%, var(--archive-surface));
    background: color-mix(in srgb, var(--grade-color) 14%, var(--archive-surface));
}
.review-outline .满分 {
    --grade-color: var(--archive-primary);
}
.review-outline .部分得分 {
    --grade-color: light-dark(#805900, #facc4b);
}
.review-outline .不得分 {
    --grade-color: light-dark(#ba1a1a, #f28b8b);
}
.review-outline .暂未评分 {
    --grade-color: var(--archive-muted);
}
.review-outline .outline-cell[aria-current='location'] {
    outline: 2px solid var(--archive-text);
    outline-offset: 2px;
}
.outline-legend {
    flex-shrink: 0;
    border-top: 1px solid var(--archive-border);
    margin-top: 16px;
    padding-top: 12px;
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    font-size: 12px;
    color: var(--archive-muted);
}
.outline-legend span {
    display: inline-flex;
    align-items: center;
    gap: 4px;
}
.outline-swatch {
    width: 12px;
    height: 12px;
}
</style>
