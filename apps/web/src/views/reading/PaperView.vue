<script setup lang="ts">
import { NAlert, NButton, NEmpty, NPopconfirm, NSkeleton, NTag, useMessage } from 'naive-ui'
import { computed, nextTick, onBeforeUnmount, ref, shallowReactive, shallowRef, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'

import type { ArchiveRecord, PaperRevision, QuestionNode } from 'exam-commons-api-client'

import { loadQuestionContents } from '../../api/archive'
import { deleteAssignment, loadAssignment, setAssignmentVisibility } from '../../api/assignments'
import { userId } from '../../api/auth'
import { createSelfTest } from '../../api/selfTests'
import AppPagination from '../../components/AppPagination.vue'
import MarkdownContent from '../../components/MarkdownContent.vue'
import { pageSizes } from '../../components/pagination'
import PaperMissingCard from '../../components/paper/PaperMissingCard.vue'
import PaperQuestion from '../../components/paper/PaperQuestion.vue'
import PublicationTag from '../../components/PublicationTag.vue'
import QuestionOutline from '../../components/QuestionOutline.vue'
import ContributorLink from '../../components/reading/ContributorLink.vue'
import PaperViewedButton from '../../components/reading/PaperViewedButton.vue'
import ReadingBreadcrumbs from '../../components/reading/ReadingBreadcrumbs.vue'
import RevisionHistory from '../../components/reading/RevisionHistory.vue'
import RevisionSources from '../../components/reading/RevisionSources.vue'
import ReadingIconButton from '../../components/ReadingIconButton.vue'
import { useCourse } from '../../features/course'
import {
    paperKindLabels,
    paperBlocks,
    paperMarkdown,
    paperOutlineGroups,
} from '../../features/reading/paperPresentation'
import { loadContributors, type Contributor } from '../../features/reading/readingDetails'
import { useReadingCopy } from '../../features/reading/useReadingCopy'
import { loadRevision, useReadingData } from '../../features/reading/useRevision'
import { useVisibleQuestion } from '../../features/reading/useVisibleQuestion'
import ReadingDetailLayout from '../../layouts/ReadingDetailLayout.vue'
import AccessResultView from '../system/AccessResultView.vue'

const route = useRoute()
const isAssignment = computed(() => route.name === 'assignment')
const label = computed(() => (isAssignment.value ? '作业' : '试卷'))
const archiveRoute = computed(() => (isAssignment.value ? 'assignment-archive' : 'archive'))
const router = useRouter()
const message = useMessage()
const creating = ref(false)
const copying = ref(false)
const shuffleGroup = ref<HTMLElement | null>(null)
const shuffleMenuOpen = ref(false)
const shuffleMenuPos = ref({ top: 0, left: 0, width: 0 })
const copy = useReadingCopy()
const tab = ref('body')
const outlineOpen = ref(false)
const { revision, record, context, loading, error, retry } = useReadingData<
    PaperRevision | Awaited<ReturnType<typeof loadAssignment>>['revision'],
    Pick<ArchiveRecord, 'id' | 'status'> & { created_by?: string }
>(
    () => (isAssignment.value ? 'assignmentId' : 'paperId'),
    (id, requested, active) =>
        isAssignment.value
            ? loadAssignment(id, active)
            : loadRevision<PaperRevision>(
                  'papers',
                  id,
                  requested,
                  (value, owner) => value.paper_id === owner,
                  active,
              ),
)
const paper = computed(() =>
    revision.value && 'paper_id' in revision.value ? revision.value : undefined,
)
const questionCache = computed(() =>
    revision.value ? shallowReactive(new Map<string, QuestionNode | null>()) : undefined,
)
const course = useCourse(() => revision.value?.course_id)
const creatorId = computed(() => (isAssignment.value ? record.value?.created_by : undefined))
const ownAssignment = computed(() => userId.value && creatorId.value === userId.value)
const creator = shallowRef<Contributor>()
watch(creatorId, async (id, _, cleanup) => {
    let active = true
    cleanup(() => {
        active = false
    })
    creator.value = undefined
    if (!id) return
    const contributors = await loadContributors([id])
    if (active) creator.value = contributors.get(id)
})

const pending = ref<'visibility' | 'delete' | null>(null)

async function manageAssignment(action: 'visibility' | 'delete') {
    const current = record.value
    if (!current || !ownAssignment.value || pending.value) return
    pending.value = action
    try {
        if (action === 'delete') {
            await deleteAssignment(current.id)
            if (current !== record.value) return
            message.success('作业已删除')
            await router.replace({ name: 'assignment-archive', query: { mine: 'true' } })
        } else {
            const publish = current.status !== 'PUBLISHED'
            await setAssignmentVisibility(current.id, publish)
            if (current !== record.value) return
            message.success(publish ? '作业已公开' : '作业已设为仅自己可见')
            retry()
        }
    } catch {
        if (current === record.value)
            message.error(action === 'delete' ? '删除作业失败' : '修改作业可见性失败')
    } finally {
        pending.value = null
    }
}

const items = computed(
    () =>
        revision.value?.items.map((item, index) => ({
            item,
            key: `item-${item.id}`,
            label: item.number || String(index + 1),
            score: context.value?.item_scores ? context.value.item_scores[item.id] : item.score,
        })) ?? [],
)
const blocks = computed(() => (revision.value ? paperBlocks(revision.value.body, items.value) : []))
const outlineGroups = computed(() => paperOutlineGroups(blocks.value))
const defaultPageSize = 20
const pageSize = computed(() => {
    const requested = Number(route.query.pageSize)
    return pageSizes.includes(requested) ? requested : defaultPageSize
})
const pagination = computed(() => {
    const starts = [0]
    const pageByAnchor = new Map<string, number>()
    let questions = 0
    let nextStart = 0
    for (const [index, block] of blocks.value.entries()) {
        if (!('entry' in block)) continue
        if (questions > 0 && questions % pageSize.value === 0) starts.push(nextStart)
        pageByAnchor.set(block.entry.key, starts.length)
        questions++
        // Text between questions stays with the next question, unless this is the end of the paper.
        nextStart = index + 1
    }
    return { starts, pageByAnchor, questions }
})
const pageCount = computed(() => pagination.value.starts.length)
const page = computed(() => {
    const anchorPage = pagination.value.pageByAnchor.get(route.hash.slice(1))
    if (anchorPage) return anchorPage
    const requested = Number(route.query.page)
    return Number.isSafeInteger(requested) ? Math.min(Math.max(1, requested), pageCount.value) : 1
})
const pageStart = computed(() => pagination.value.starts[page.value - 1] ?? 0)
const pageBlocks = computed(() =>
    blocks.value.slice(pageStart.value, pagination.value.starts[page.value]),
)
const pageRevisionIds = computed(() =>
    pageBlocks.value.flatMap((block) => {
        const id = 'entry' in block ? block.entry.item.question_revision_id : undefined
        return id ? [id] : []
    }),
)
const pageQuestionsPending = computed(() => {
    const cache = questionCache.value
    return !!cache && pageRevisionIds.value.some((id) => !cache.has(id))
})
const pageQuestionsError = ref(false)
const pageQuestionsRetry = ref(0)
watch(
    [questionCache, pageRevisionIds, pageQuestionsRetry],
    async ([cache, ids], _, cleanup) => {
        pageQuestionsError.value = false
        if (!cache) return
        const request = new AbortController()
        cleanup(() => request.abort())
        try {
            await loadQuestionContents(ids, cache, request.signal)
        } catch {
            if (!request.signal.aborted) pageQuestionsError.value = true
        }
    },
    { immediate: true },
)
const anchors = computed(() =>
    pageBlocks.value.flatMap((block) => ('entry' in block ? [block.entry.key] : [])),
)
const currentItem = useVisibleQuestion(
    () => anchors.value,
    () => 104,
    () => route.hash.slice(1),
    () => tab.value === 'body',
)

function questionNode(id: string | null | undefined) {
    return id ? (questionCache.value?.get(id) ?? undefined) : undefined
}

function hasQuestion(node: QuestionNode): boolean {
    const content = node.content
    return (
        content?.kind === 'ATOMIC' ||
        (content?.kind === 'COMPOSITE' &&
            content.data.subquestions.some(({ node }) => hasQuestion(node)))
    )
}

function selfTestItems() {
    return items.value.flatMap(({ item, score }) => {
        const node = questionNode(item.question_revision_id)
        return item.question_revision_id && node && hasQuestion(node)
            ? [
                  {
                      id: item.id,
                      number: item.number,
                      question_revision_id: item.question_revision_id,
                      score: score ?? null,
                      node_scores: item.node_scores,
                  },
              ]
            : []
    })
}

function questionTypeKey(node: QuestionNode | undefined): string {
    const content = node?.content
    if (!content) return 'UNKNOWN'
    if (content.kind === 'COMPOSITE') return 'COMPOSITE'
    return content.data.type
}

function shuffleGroupedBy<T>(items: T[], typeOf: (item: T) => string): T[] {
    const groups = new Map<string, T[]>()
    for (const item of items) {
        const key = typeOf(item)
        const group = groups.get(key)
        if (group) group.push(item)
        else groups.set(key, [item])
    }
    const shuffled: T[] = []
    for (const group of groups.values()) {
        for (let i = group.length - 1; i > 0; i--) {
            const j = Math.floor(Math.random() * (i + 1))
            const a = group[i]
            const b = group[j]
            if (a === undefined || b === undefined) continue
            group[i] = b
            group[j] = a
        }
        shuffled.push(...group)
    }
    return shuffled
}

function rewriteQuestionSlots(body: string, order: string[]): string {
    let slot = 0
    return body.replace(/::question\{item="[^"]+"\}/g, (matched) => {
        const id = order[slot++]
        return id ? `::question{item="${id}"}` : matched
    })
}

const canCreateSelfTest = computed(() => items.value.some(({ item }) => item.question_revision_id))

let fullQuestionRequest: AbortController | undefined
watch(revision, () => fullQuestionRequest?.abort(), { flush: 'sync' })
onBeforeUnmount(() => fullQuestionRequest?.abort())

async function loadAllQuestions(signal: AbortSignal) {
    const cache = questionCache.value
    if (!cache || !revision.value) return
    const ids = revision.value.items.flatMap(({ question_revision_id }) =>
        question_revision_id ? [question_revision_id] : [],
    )
    await loadQuestionContents(ids, cache, signal)
}

async function startSelfTest(shuffleByType = false) {
    const current = revision.value
    if (!current || creating.value || copying.value || !canCreateSelfTest.value) return
    if (!userId.value) {
        await router.push({ name: 'account', query: { redirect: route.fullPath } })
        return
    }
    creating.value = true
    const request = new AbortController()
    fullQuestionRequest = request
    try {
        await loadAllQuestions(request.signal)
        if (request.signal.aborted || current !== revision.value) return
        let testItems = selfTestItems()
        if (!testItems.length) {
            message.info('没有可用于自测的题目。')
            return
        }
        const ids = new Set(testItems.map((item) => item.id))
        let body = blocks.value
            .map((block) =>
                'markdown' in block
                    ? block.markdown
                    : ids.has(block.entry.item.id)
                      ? `::question{item="${block.entry.item.id}"}\n\n`
                      : '',
            )
            .join('')
        if (shuffleByType) {
            const shuffled = shuffleGroupedBy(testItems, (item) =>
                questionTypeKey(questionNode(item.question_revision_id)),
            )
            testItems = shuffled.map((item, index) => ({ ...item, number: String(index + 1) }))
            body = rewriteQuestionSlots(
                body,
                testItems.map((item) => item.id),
            )
        }
        const test = await createSelfTest({
            name: current.name,
            course_id: current.course_id,
            items: testItems,
            body,
        })
        if (!request.signal.aborted && current === revision.value)
            await router.push({ name: 'self-test', params: { selfTestId: test.id } })
    } catch {
        if (!request.signal.aborted && current === revision.value)
            message.error('未能创建自测，请先到「我的自测」确认后重试。')
    } finally {
        fullQuestionRequest = undefined
        creating.value = false
    }
}

function toggleShuffleMenu() {
    const rect = shuffleGroup.value?.getBoundingClientRect()
    if (rect) {
        shuffleMenuPos.value = { top: rect.bottom + 6, left: rect.left, width: rect.width }
    }
    shuffleMenuOpen.value = !shuffleMenuOpen.value
}

async function startShuffledSelfTest() {
    shuffleMenuOpen.value = false
    await startSelfTest(true)
}

async function copyPaper() {
    const current = revision.value
    if (!current || copying.value || creating.value) return
    const markdown = () =>
        paperMarkdown(
            current,
            blocks.value.map((block) =>
                'entry' in block
                    ? {
                          ...block,
                          entry: {
                              ...block.entry,
                              node: questionNode(block.entry.item.question_revision_id),
                          },
                      }
                    : block,
            ),
            { isAssignment: isAssignment.value },
        )
    copying.value = true
    const request = new AbortController()
    fullQuestionRequest = request
    try {
        await copy(
            loadAllQuestions(request.signal).then(() => {
                request.signal.throwIfAborted()
                return markdown()
            }),
        )
    } catch {
        if (!request.signal.aborted) message.error(`无法加载整份${label.value}，请重试。`)
    } finally {
        fullQuestionRequest = undefined
        copying.value = false
    }
}

function scrollToAnchor(id: string, smooth: boolean) {
    const reduced = window.matchMedia('(prefers-reduced-motion: reduce)').matches
    document
        .getElementById(id)
        ?.scrollIntoView({ behavior: smooth && !reduced ? 'smooth' : 'instant' })
}

function jump(id: string) {
    outlineOpen.value = false
    if (route.hash === `#${id}`) scrollToAnchor(id, true)
    else {
        const target = pagination.value.pageByAnchor.get(id) ?? 1
        void router.push({
            query: { ...route.query, page: target > 1 ? String(target) : undefined },
            hash: `#${id}`,
        })
    }
}

async function changePage(value: number, size = pageSize.value) {
    if (value === page.value && size === pageSize.value) return
    outlineOpen.value = false
    await router.push({
        query: {
            ...route.query,
            page: value > 1 ? String(value) : undefined,
            pageSize: size !== defaultPageSize ? String(size) : undefined,
        },
        hash: '',
    })
    await nextTick()
    scrollToAnchor('paper-body-start', false)
}

function changePageSize(size: number) {
    const firstQuestion = (page.value - 1) * pageSize.value
    return changePage(Math.floor(firstQuestion / size) + 1, size)
}

function showSources() {
    tab.value = 'sources'
    void router.replace({ query: route.query, hash: '' })
}

watch(
    () => revision.value?.id,
    () => {
        tab.value = 'body'
    },
)
watch(
    [() => revision.value?.id, () => route.hash, tab, page, pageQuestionsPending],
    async (
        [id, hash, currentTab, currentPage, pending],
        [previous, , , previousPage, wasPending],
    ) => {
        await nextTick()
        if (id && !pending && currentTab === 'body' && hash.startsWith('#item-')) {
            scrollToAnchor(
                hash.slice(1),
                !wasPending && id === previous && currentPage === previousPage,
            )
        }
    },
    { flush: 'post' },
)
</script>

<template>
    <div class="reading">
        <n-skeleton v-if="loading" text :repeat="5" />
        <access-result-view v-else-if="error" :kind="error" :retry="retry" />
        <reading-detail-layout
            v-else-if="revision && context && record"
            :key="`${revision.id}:${userId ?? ''}`"
            v-model:tab="tab"
            :body-label="label + '正文'"
            :sidebar-label="label + '目录'"
            class="paper-detail"
        >
            <template #breadcrumbs>
                <reading-breadcrumbs
                    :label="label"
                    :archive-route="archiveRoute"
                    :courses="course ? [course] : []"
                />
            </template>
            <template #title><h1>{{ revision.name }}</h1></template>
            <template #metadata>
                <contributor-link v-if="creator" :contributor="creator" />
                <n-tag v-if="paper" size="small">版本 {{ paper.version }}</n-tag>
                <publication-tag v-if="paper" :status="record.status" />
                <n-tag v-else size="small">{{
                    record.status === 'PUBLISHED' ? '公开' : '仅自己可见'
                }}</n-tag>
                <span v-if="paper">{{ paperKindLabels[paper.kind] }}</span>
                <span v-if="paper && context.statistics?.total_score != null"
                    >总分 {{ context.statistics.total_score }}</span
                >
            </template>
            <template #actions>
                <paper-viewed-button v-if="userId && paper" :paper-id="record.id" />
                <template v-if="ownAssignment">
                    <reading-icon-button
                        :label="record.status === 'PUBLISHED' ? '设为仅自己可见' : '公开作业'"
                        :icon="record.status === 'PUBLISHED' ? 'private' : 'public'"
                        size="medium"
                        :disabled="!!pending"
                        :loading="pending === 'visibility'"
                        @click="manageAssignment('visibility')"
                    />
                    <n-popconfirm
                        positive-text="确认删除"
                        negative-text="取消"
                        :positive-button-props="{ type: 'error' }"
                        @positive-click="manageAssignment('delete')"
                    >
                        <template #trigger>
                            <span
                                ><reading-icon-button
                                    label="删除作业"
                                    icon="trash"
                                    size="medium"
                                    type="error"
                                    :disabled="!!pending"
                                    :loading="pending === 'delete'"
                            /></span>
                        </template>
                        确认删除这份作业？删除后无法恢复。
                    </n-popconfirm>
                </template>
                <reading-icon-button
                    :label="isAssignment ? '复制整份作业为 Markdown' : '复制全卷为 Markdown'"
                    icon="copy"
                    size="medium"
                    :loading="copying"
                    :disabled="creating"
                    @click="copyPaper"
                />
                <div v-if="canCreateSelfTest" ref="shuffleGroup" class="shuffle-group">
                    <n-button
                        type="primary"
                        :loading="creating"
                        :disabled="copying"
                        @click="startSelfTest()"
                        >{{ isAssignment ? '用此作业创建自测' : '用此卷创建自测' }}</n-button
                    >
                    <n-button
                        type="primary"
                        class="shuffle-btn"
                        aria-label="按题型随机出题"
                        aria-haspopup="menu"
                        :aria-expanded="shuffleMenuOpen"
                        :disabled="copying"
                        @click="toggleShuffleMenu"
                        ><svg
                            class="shuffle-icon"
                            viewBox="0 0 24 24"
                            fill="none"
                            stroke="currentColor"
                            stroke-width="2"
                            width="18"
                            height="18"
                        >
                            <rect x="3" y="3" width="18" height="18" rx="4"></rect>
                            <circle
                                cx="8.5"
                                cy="8.5"
                                r="1.3"
                                fill="currentColor"
                                stroke="none"
                            ></circle>
                            <circle
                                cx="15.5"
                                cy="15.5"
                                r="1.3"
                                fill="currentColor"
                                stroke="none"
                            ></circle>
                            <circle
                                cx="12"
                                cy="12"
                                r="1.3"
                                fill="currentColor"
                                stroke="none"
                            ></circle></svg
                    ></n-button>
                </div>
                <div v-if="shuffleMenuOpen" class="shuffle-menu">
                    <div class="shuffle-menu-backdrop" @click="shuffleMenuOpen = false"></div>
                    <div
                        class="shuffle-menu-list"
                        :style="{
                            top: shuffleMenuPos.top + 'px',
                            left: shuffleMenuPos.left + 'px',
                            minWidth: Math.max(170, shuffleMenuPos.width) + 'px',
                        }"
                    >
                        <button
                            type="button"
                            class="shuffle-menu-item"
                            @click="startShuffledSelfTest"
                        >
                            用该卷依据类型随机
                        </button>
                    </div>
                </div>
            </template>
            <div id="paper-body-start" class="paper-body">
                <app-pagination
                    v-if="pagination.questions > 10"
                    :aria-label="label + '正文分页'"
                    :item-count="pagination.questions"
                    count-unit="道题"
                    :page="page"
                    :page-count="pageCount"
                    :page-size="pageSize"
                    @update:page="changePage"
                    @update:page-size="changePageSize"
                />
                <markdown-content v-if="page === 1 && revision.notes" :text="revision.notes" />
                <n-empty v-if="!items.length" description="暂无收录题目" />
                <n-alert
                    v-if="pageQuestionsPending && pageQuestionsError"
                    type="error"
                    title="本页题目加载失败"
                >
                    <n-button size="small" @click="pageQuestionsRetry++">重试</n-button>
                </n-alert>
                <template
                    v-for="(block, index) in pageBlocks"
                    :key="'entry' in block ? block.entry.key : pageStart + index"
                >
                    <markdown-content
                        v-if="'markdown' in block"
                        :text="block.renderSource"
                        paper-body
                    />
                    <article v-else :id="block.entry.key" class="paper-item">
                        <template
                            v-for="{ entry, node } in [
                                {
                                    entry: block.entry,
                                    node: questionNode(block.entry.item.question_revision_id),
                                },
                            ]"
                            :key="entry.key"
                        >
                            <paper-question
                                v-if="node && entry.item.question_revision_id"
                                :node="node"
                                :item="entry.item"
                                :revision-id="entry.item.question_revision_id"
                                :label="entry.label"
                                :points="paper ? (entry.score ?? null) : undefined"
                                :preserve-option-labels="isAssignment"
                            />
                            <template
                                v-else-if="
                                    entry.item.question_revision_id &&
                                    questionCache &&
                                    !questionCache.has(entry.item.question_revision_id)
                                "
                            >
                                <n-skeleton v-if="!pageQuestionsError" text :repeat="3" />
                            </template>
                            <paper-missing-card
                                v-else
                                :label="/^\d+$/.test(entry.label) ? entry.label + '.' : entry.label"
                                :points="paper ? (entry.score ?? null) : undefined"
                                :notes="entry.item.notes"
                                :unavailable="!!entry.item.question_revision_id"
                            >
                                <template #actions>
                                    <n-button
                                        v-if="!entry.item.question_revision_id"
                                        size="small"
                                        @click="showSources"
                                        >查看来源页</n-button
                                    >
                                </template>
                            </paper-missing-card>
                        </template>
                    </article>
                </template>
                <app-pagination
                    v-if="pagination.questions > 10"
                    :aria-label="label + '正文底部分页'"
                    :item-count="pagination.questions"
                    count-unit="道题"
                    :page="page"
                    :page-count="pageCount"
                    :page-size="pageSize"
                    @update:page="changePage"
                    @update:page-size="changePageSize"
                />
            </div>
            <template v-if="items.length" #sidebar>
                <n-button
                    class="outline-toggle"
                    text
                    :aria-expanded="outlineOpen"
                    aria-controls="paper-outline"
                    @click="outlineOpen = !outlineOpen"
                    >题号目录 {{ outlineOpen ? '▴' : '▾' }}</n-button
                >
                <nav
                    id="paper-outline"
                    class="outline-content"
                    :class="{ 'outline-open': outlineOpen }"
                    :aria-label="label + '题号'"
                >
                    <question-outline
                        :groups="outlineGroups"
                        :current="currentItem"
                        :state="(entry) => (entry.item.question_revision_id ? '未作答' : '缺题')"
                        mode="reading"
                        @jump="jump"
                    />
                </nav>
            </template>
            <template v-if="paper || record.status === 'PUBLISHED'" #sources
                ><revision-sources :context="context"
            /></template>
            <template v-if="paper" #history
                ><revision-history kind="papers" :id="record.id" :selected="paper.id"
            /></template>
        </reading-detail-layout>
    </div>
</template>

<style scoped>
.reading {
    padding-block: 32px;
}
.paper-detail {
    --reading-mobile-sidebar-order: -1;
}
.paper-detail :deep(.reading-sidebar) {
    max-height: none;
    overflow: visible;
}
.outline-content {
    --question-outline-height: min(75vh, calc(100dvh - var(--reading-bar-height, 68px) - 12px));
}
.paper-body {
    display: grid;
    gap: 28px;
}
.paper-item,
.paper-body {
    scroll-margin-top: calc(var(--reading-bar-height, 68px) + 12px);
}
.outline-toggle {
    display: none;
}
@media (max-width: 760px) {
    .outline-content {
        --question-outline-height: none;
    }
    .outline-content:not(.outline-open) {
        display: none;
    }
    .outline-toggle {
        display: inline-flex;
    }
}

.shuffle-group {
    position: relative;
    display: inline-flex;
    align-items: stretch;
    gap: 0;
    vertical-align: middle;
}
.shuffle-group > .n-button:first-child {
    border-top-right-radius: 0 !important;
    border-bottom-right-radius: 0 !important;
}
.shuffle-btn {
    border-radius: 0 !important;
    margin-left: -1px;
    position: relative;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding-inline: 11px;
}
.shuffle-btn::before {
    content: '';
    position: absolute;
    left: 0;
    top: 0;
    bottom: 0;
    width: 2px;
    background: rgba(255, 255, 255, 0.85);
    pointer-events: none;
}
.shuffle-icon {
    display: block;
}
.shuffle-menu {
    position: fixed;
    z-index: 2000;
}
.shuffle-menu-backdrop {
    position: fixed;
    inset: 0;
    background: transparent;
}
.shuffle-menu-list {
    background: #fff;
    color: #333;
    border-radius: 8px;
    box-shadow:
        0 6px 24px rgba(0, 0, 0, 0.14),
        0 2px 8px rgba(0, 0, 0, 0.1);
    padding: 6px;
    display: flex;
    flex-direction: column;
    animation: shuffle-menu-in 200ms cubic-bezier(0.4, 0, 0.2, 1);
}
.shuffle-menu-item {
    display: block;
    width: 100%;
    text-align: left;
    border: 0;
    background: transparent;
    padding: 8px 12px;
    border-radius: 6px;
    font-size: 14px;
    line-height: 1.4;
    cursor: pointer;
    color: inherit;
    white-space: nowrap;
    transition: background-color 150ms;
}
.shuffle-menu-item:hover {
    background: rgba(46, 160, 67, 0.12);
}
.shuffle-menu-item:active {
    background: rgba(46, 160, 67, 0.2);
}
.shuffle-menu-item:focus-visible {
    outline: 2px solid #36ad6a;
    outline-offset: 1px;
}
@keyframes shuffle-menu-in {
    from {
        opacity: 0;
        transform: scale(0.9) translateY(-4px);
    }
    to {
        opacity: 1;
        transform: none;
    }
}
</style>
