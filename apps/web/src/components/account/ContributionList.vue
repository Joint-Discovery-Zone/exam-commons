<script setup lang="ts">
import { NEmpty, NList, NRadioButton, NRadioGroup, NSkeleton, NSpace, NTag, NTime } from 'naive-ui'
import { computed, ref, shallowRef, watch } from 'vue'
import type { RouteLocationRaw } from 'vue-router'

import type {
    ArchiveRecord,
    Contributions,
    DataRecord,
    Kind,
    QuestionRevision,
    Revision,
} from 'exam-commons-api-client'

import { archiveApi } from '../../api/archive'
import { questionTitle } from '../../features/reading/paperPresentation'
import AppPagination from '../AppPagination.vue'
import ArchiveListItem from '../ArchiveListItem.vue'

const props = defineProps<{ data: Contributions }>()
const labels: Record<Kind, string> = {
    papers: '试卷',
    questions: '题目',
    solutions: '解答',
    sources: '来源',
    reviews: '审核',
    tags: '标签',
    assets: '附件',
    'question-relations': '题目关联',
}
const publication = { DRAFT: '草稿', PUBLISHED: '已发布', WITHDRAWN: '已撤回' }
const filter = ref<Kind | 'all'>('all')
const page = ref(1)
const defaultPageSize = 10
const pageSize = ref(defaultPageSize)
type Entry = { id: string; kind: Kind; objectId?: string }
type Details = {
    title: string
    date?: string
    version?: number
    summary?: string
    status?: ArchiveRecord['status']
    link?: RouteLocationRaw
}
const rows = shallowRef<{ entry: Entry; details?: Details }[]>()
const entries = computed<Entry[]>(() => [
    ...props.data.objects,
    ...props.data.revisions.map((item) => ({
        id: item.id,
        kind: item.kind,
        objectId: item.object_id,
    })),
])
const filtered = computed(() =>
    entries.value.filter((item) => filter.value === 'all' || item.kind === filter.value),
)
const options = computed(() => [
    { label: '全部', value: 'all' },
    ...Object.entries(labels)
        .filter(
            ([kind]) =>
                ['papers', 'questions', 'solutions', 'sources'].includes(kind) ||
                entries.value.some((entry) => entry.kind === kind),
        )
        .map(([value, label]) => ({ label, value })),
])

async function describe(entry: Entry, api: typeof archiveApi): Promise<Details> {
    if (!['papers', 'questions', 'solutions'].includes(entry.kind)) {
        const record = await api.get<DataRecord>(entry.kind + '/' + entry.id)
        return {
            title:
                typeof record.name === 'string'
                    ? record.name
                    : labels[entry.kind] + ' · ' + entry.id.slice(0, 8),
            date: record.created_at,
        }
    }
    const record = entry.objectId
        ? undefined
        : await api.get<ArchiveRecord>(entry.kind + '/' + entry.id)
    const revision = record?.current_revision ?? (await api.get<Revision>('revisions/' + entry.id))
    const snapshot = entry.objectId ? { query: { revision: entry.id } } : {}
    const metadata = {
        date: revision.created_at,
        version: revision.version,
        ...(revision.change_summary && { summary: revision.change_summary }),
        ...(record && { status: record.status }),
    }
    if ('paper_id' in revision) {
        return {
            ...metadata,
            title: revision.name,
            link: { name: 'paper', params: { paperId: revision.paper_id }, ...snapshot },
        }
    }
    if ('question_id' in revision) {
        return {
            ...metadata,
            title: questionTitle(revision.content),
            link: { name: 'question', params: { questionId: revision.question_id }, ...snapshot },
        }
    }
    const solution =
        record ??
        (await api.get<ArchiveRecord>('solutions/' + revision.solution_id).catch(() => undefined))
    const question = solution?.question_revision_id
        ? await api
              .get<QuestionRevision>('revisions/' + solution.question_revision_id)
              .catch(() => undefined)
        : undefined
    return {
        ...metadata,
        title: revision.title || '解答 · ' + revision.id.slice(0, 8),
        ...(question && {
            link: {
                name: 'question',
                params: { questionId: question.question_id },
                query: { revision: question.id },
            },
        }),
    }
}

const currentPage = computed(() =>
    Math.min(page.value, Math.max(1, Math.ceil(filtered.value.length / pageSize.value))),
)

watch(
    [filtered, currentPage, pageSize],
    async ([items, page, size], _, cleanup) => {
        let active = true
        cleanup(() => {
            active = false
        })
        rows.value = undefined
        const offset = (page - 1) * size
        const result = await Promise.all(
            items.slice(offset, offset + size).map(async (entry) => {
                const details = await describe(entry, archiveApi).catch(() => undefined)
                return { entry, ...(details && { details }) }
            }),
        )
        if (active) rows.value = result
    },
    { immediate: true },
)

function changeFilter(value: Kind | 'all') {
    filter.value = value
    page.value = 1
}

function changePageSize(size: number) {
    const firstItem = (currentPage.value - 1) * pageSize.value
    page.value = Math.floor(firstItem / size) + 1
    pageSize.value = size
}
</script>

<template>
    <n-space class="contribution-filters" justify="space-between" align="center">
        <n-radio-group
            size="small"
            :value="filter"
            aria-label="筛选贡献类型"
            @update:value="changeFilter"
        >
            <n-radio-button v-for="option in options" :key="option.value" :value="option.value">{{
                option.label
            }}</n-radio-button>
        </n-radio-group>
    </n-space>
    <n-empty v-if="!filtered.length" class="contribution-empty" description="暂无该类型的贡献" />
    <n-skeleton v-else-if="!rows" class="contribution-empty" text :repeat="4" />
    <n-list v-else bordered hoverable>
        <archive-list-item
            v-for="{ entry, details } in rows"
            :key="entry.id"
            :title="details?.title ?? '详情暂不可读取 · ' + entry.id.slice(0, 8)"
            :truncate="entry.kind === 'questions'"
            :to="details?.link"
        >
            <template #tags>
                <n-tag size="small" :bordered="false"
                    >{{ labels[entry.kind] }}{{ entry.objectId ? '修订' : '' }}</n-tag
                >
                <n-tag
                    v-if="details?.status"
                    size="small"
                    :bordered="false"
                    :type="details.status === 'PUBLISHED' ? 'success' : 'default'"
                    >{{ publication[details.status] }}</n-tag
                >
            </template>
            <template v-if="details && (details.date || details.version || details.summary)" #meta>
                <div v-if="details.date || details.version" class="entry-meta">
                    <span v-if="details.version">v{{ details.version }}</span
                    ><n-time v-if="details.date" :time="new Date(details.date)" />
                </div>
                <p v-if="details.summary" class="summary">{{ details.summary }}</p>
            </template>
        </archive-list-item>
    </n-list>
    <app-pagination
        v-if="filtered.length > defaultPageSize"
        class="pages"
        aria-label="贡献记录分页"
        :page="currentPage"
        :page-size="pageSize"
        :item-count="filtered.length"
        count-unit="条贡献"
        @update:page="page = $event"
        @update:page-size="changePageSize"
    />
</template>

<style scoped>
.contribution-filters {
    margin-bottom: 16px;
}
.entry-meta {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    font-variant-numeric: tabular-nums;
}
.summary {
    margin: 0;
    overflow-wrap: anywhere;
}
.muted {
    color: var(--archive-muted);
}
.contribution-empty,
.pages {
    margin: 16px;
}
</style>
