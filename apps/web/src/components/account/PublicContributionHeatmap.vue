<script setup lang="ts">
import { NAlert, NButton, NCard, NHeatmap, NNumberAnimation, NSelect, NSkeleton } from 'naive-ui'
import type { HeatmapData } from 'naive-ui'
import { computed, ref, watch } from 'vue'

import type { Contributions } from 'exam-commons-api-client'

const props = defineProps<{ contributions: Contributions | undefined; failed: boolean }>()
defineEmits<{ retry: [] }>()
const countLabels = {
    created_paper_count: '收录试卷',
    created_question_count: '收录题目',
    created_solution_count: '参考解答',
    source_count: '来源材料',
    revision_count: '版本记录',
    review_count: '审核记录',
}
const today = new Date()
today.setHours(0, 0, 0, 0)
const currentYear = today.getFullYear()
const year = ref(currentYear)
watch(
    () => props.contributions,
    () => {
        year.value = currentYear
    },
)
const dates = computed(() => {
    if (!props.contributions) return undefined
    const counts = new Map<number, number>()
    for (const [date, count] of Object.entries(props.contributions.public_days)) {
        const timestamp = new Date(date + 'T00:00:00').getTime()
        if (timestamp <= today.getTime()) counts.set(timestamp, count)
    }
    return counts
})
const years = computed(() => {
    const options = new Set([currentYear])
    for (const stamp of dates.value?.keys() ?? []) options.add(new Date(stamp).getFullYear())
    return [...options].sort((a, b) => b - a).map((value) => ({ value, label: value + ' 年' }))
})
const data = computed<HeatmapData | undefined>(() => {
    if (!dates.value) return undefined
    const end = year.value === currentYear ? today : new Date(year.value, 11, 31)
    const points: HeatmapData = []
    for (const day = new Date(year.value, 0, 1); day <= end; day.setDate(day.getDate() + 1)) {
        const timestamp = day.getTime()
        points.push({ timestamp, value: dates.value.get(timestamp) ?? 0 })
    }
    return points
})
const total = computed(() => data.value?.reduce((sum, point) => sum + (point.value ?? 0), 0) ?? 0)
</script>

<template>
    <n-card class="activity-card" title="公开贡献" aria-label="公开贡献">
        <template v-if="data" #header-extra>
            <n-select
                v-model:value="year"
                size="small"
                class="year-select"
                aria-label="贡献年份"
                :options="years"
            />
        </template>
        <dl v-if="contributions" class="stats" aria-label="累计公开贡献统计">
            <template v-for="(label, key) in countLabels" :key="key">
                <div v-if="contributions.counts[key] !== undefined">
                    <dt>{{ label }}</dt>
                    <dd
                        ><n-number-animation
                            :to="contributions.counts[key]"
                            :duration="600"
                            show-separator
                    /></dd>
                </div>
            </template>
        </dl>
        <n-alert v-if="props.failed" type="error">
            无法读取公开贡献日期。
            <n-button text @click="$emit('retry')">重试</n-button>
        </n-alert>
        <n-skeleton v-else-if="!data" height="130px" />
        <template v-else>
            <p class="total">{{ year }} 年 · {{ total }} 次公开贡献</p>
            <div class="heatmap-scroll">
                <n-heatmap
                    :data="data"
                    tooltip
                    :show-color-indicator="total > 0"
                    minimum-color="var(--archive-surface-hover)"
                    :active-colors="[
                        'color-mix(in srgb, var(--archive-primary) 25%, var(--archive-surface))',
                        'color-mix(in srgb, var(--archive-primary) 50%, var(--archive-surface))',
                        'color-mix(in srgb, var(--archive-primary) 75%, var(--archive-surface))',
                        'var(--archive-primary)',
                    ]"
                />
            </div>
            <p class="hint">仅统计公开版本和来源录入。</p>
        </template>
    </n-card>
</template>

<style scoped>
.stats {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(105px, 1fr));
    gap: 12px 16px;
    margin: 0 0 20px;
    padding-bottom: 16px;
    border-bottom: 1px solid var(--archive-border);
}
.stats dt {
    color: var(--archive-muted);
    font-size: 13px;
}
.stats dd {
    margin: 4px 0 0;
    font: 600 24px/1.2 var(--archive-title-font);
    font-variant-numeric: tabular-nums;
}
.hint {
    margin: 8px 0 0;
    color: var(--archive-muted);
    font-size: 12px;
}
.total {
    margin: 0 0 12px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
}
.year-select {
    width: 108px;
}
.heatmap-scroll {
    overflow-x: auto;
    padding-bottom: 4px;
}
</style>
