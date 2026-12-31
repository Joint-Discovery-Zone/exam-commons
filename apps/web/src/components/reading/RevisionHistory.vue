<script setup lang="ts">
import { NAlert, NButton, NEmpty, NSkeleton, NTime, NTimeline, NTimelineItem } from 'naive-ui'
import { onMounted, ref } from 'vue'

import type { Revision } from 'exam-commons-api-client'

import { readerApi } from '../../api/archive'
import { loadContributors, type Contributor } from '../../features/reading/readingDetails'
import ContributorLink from './ContributorLink.vue'

const props = defineProps<{
    kind: 'papers' | 'questions'
    id: string
    selected: string
    current?: string
}>()
const emit = defineEmits<{ loaded: [items: Revision[]] }>()
const items = ref<Revision[]>()
const failed = ref(false)
const authors = ref(new Map<string, Contributor>())
const loadingAuthors = ref(false)

async function load() {
    failed.value = false
    try {
        const history = (
            await readerApi.get<{ items: Revision[] }>(`${props.kind}/${props.id}/revisions`)
        ).items
        items.value = history
        emit('loaded', history)
        if (props.kind === 'questions') {
            loadingAuthors.value = true
            authors.value = await loadContributors(history.map((item) => item.created_by))
            loadingAuthors.value = false
        }
    } catch {
        failed.value = true
    }
}
onMounted(load)
</script>

<template>
    <n-alert v-if="failed" type="error"
        >版本历史无法加载。 <n-button text @click="load">重试</n-button></n-alert
    >
    <n-skeleton v-else-if="!items" text :repeat="3" />
    <n-empty v-else-if="!items.length" description="暂无可见版本" />
    <n-timeline v-else>
        <n-timeline-item
            v-for="item in items"
            :key="item.id"
            :type="item.id === selected ? 'success' : 'default'"
        >
            <template #header>
                <span v-if="kind === 'questions' && item.id === selected" aria-current="page"
                    >v{{ item.version }}</span
                >
                <router-link v-else :to="{ query: { revision: item.id } }"
                    >{{ kind === 'papers' ? '版本 ' : 'v' }}{{ item.version }}</router-link
                >
                <span v-if="item.id === current"> · 当前版本</span>
                <span v-else-if="item.id === selected"> · 正在查看</span>
            </template>
            <div v-if="item.change_summary">{{ item.change_summary }}</div>
            <div class="revision-credit">
                <contributor-link
                    v-if="kind === 'questions'"
                    :contributor="authors.get(item.created_by)"
                >
                    <template #fallback>
                        <span>{{ loadingAuthors ? '加载署名…' : '署名不可用' }}</span>
                    </template>
                </contributor-link>
                <n-time
                    :time="new Date(item.created_at)"
                    v-bind="kind === 'questions' ? { format: 'yyyy-MM-dd' } : {}"
                />
            </div>
        </n-timeline-item>
    </n-timeline>
</template>

<style scoped>
a {
    color: var(--archive-primary);
}
.revision-credit {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 8px;
    color: var(--archive-muted);
    font-variant-numeric: tabular-nums;
}
</style>
