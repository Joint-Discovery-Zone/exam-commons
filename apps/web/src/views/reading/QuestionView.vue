<script setup lang="ts">
import { NButton, NCard, NSkeleton, NTag, NTooltip } from 'naive-ui'
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { useRoute } from 'vue-router'

import type { Course, QuestionRevision, Revision } from 'exam-commons-api-client'

import { readerApi } from '../../api/archive'
import MarkdownContent from '../../components/MarkdownContent.vue'
import PublicationTag from '../../components/PublicationTag.vue'
import QuestionContent from '../../components/question/QuestionContent.vue'
import QuestionAnswers from '../../components/reading/QuestionAnswers.vue'
import QuestionRelations from '../../components/reading/QuestionRelations.vue'
import QuestionSidebar from '../../components/reading/QuestionSidebar.vue'
import ReadingBreadcrumbs from '../../components/reading/ReadingBreadcrumbs.vue'
import RevisionHistory from '../../components/reading/RevisionHistory.vue'
import RevisionSources from '../../components/reading/RevisionSources.vue'
import ReadingIconButton from '../../components/ReadingIconButton.vue'
import {
    questionMarkdown,
    questionSolutionParts,
    questionTitle,
    questionTypeLabels,
    questionWithSolutionsMarkdown,
} from '../../features/reading/paperPresentation'
import { verificationLabels } from '../../features/reading/readingDetails'
import { useReadingCopy } from '../../features/reading/useReadingCopy'
import { useRevision } from '../../features/reading/useRevision'
import ReadingDetailLayout from '../../layouts/ReadingDetailLayout.vue'
import AccessResultView from '../system/AccessResultView.vue'

const { revision, record, context, loading, error, retry } = useRevision<QuestionRevision>(
    'questions',
    'questionId',
    (value, id) => value.question_id === id,
)
const route = useRoute()
const tab = ref('body')
const history = ref<Revision[]>([])
watch(
    [() => route.params.questionId, () => route.query.revision, () => route.query.solution],
    () => {
        tab.value = 'body'
    },
)
const requestedSolution = computed(() =>
    typeof route.query.solution === 'string' ? route.query.solution : undefined,
)
const title = computed(() => (revision.value ? questionTitle(revision.value.content) : ''))
const current = computed(() => record.value?.current_revision_id)
const structure = computed(() => {
    const question = revision.value?.content.content
    if (!question) return '题干未收录'
    if (question.kind === 'ATOMIC') return questionTypeLabels[question.data.type]
    return question.data.subquestions.some((child) => child.node.content?.kind === 'COMPOSITE')
        ? '复合题 · 含嵌套子题'
        : '复合题 · 含子题'
})
const verification = computed(() => {
    const statuses = new Set(
        Object.values(context.value?.verification_status ?? {}).flatMap(Object.values),
    )
    if (!statuses.size) return { label: '暂无可见核验', type: 'default' } as const
    if (statuses.size === 1) {
        const status = [...statuses][0] ?? ''
        return status === 'VERIFIED'
            ? ({ label: '社区核验一致', type: 'success' } as const)
            : ({ label: verificationLabels[status] ?? status, type: 'warning' } as const)
    }
    return { label: '核验结果不一', type: 'warning' } as const
})

const courses = ref<Course[]>([])
watch(context, async (value, _, cleanup) => {
    let active = true
    cleanup(() => {
        active = false
    })
    courses.value = []
    const visible = await Promise.all(
        (value?.course_ids ?? []).map((id) =>
            readerApi.get<Course>('courses/' + id).catch(() => undefined),
        ),
    )
    if (active) courses.value = visible.filter((course) => course !== undefined)
})

const copy = useReadingCopy()
const selectedSolutions = ref<Record<string, string>>({})
const copied = ref<'question' | 'detail'>()
let feedback: ReturnType<typeof setTimeout> | undefined
function clearFeedback() {
    clearTimeout(feedback)
    copied.value = undefined
}
watch(
    [revision, requestedSolution],
    ([value], [previous]) => {
        if (value !== previous) history.value = []
        selectedSolutions.value = {}
        clearFeedback()
    },
    { flush: 'sync' },
)
onBeforeUnmount(clearFeedback)

async function copyQuestion(scope: 'question' | 'detail') {
    const value = revision.value
    if (!value) return
    const requested = requestedSolution.value
    const markdown =
        scope === 'question'
            ? questionMarkdown(value.content)
            : questionWithSolutionsMarkdown(
                  value.content,
                  questionSolutionParts(
                      value.content,
                      value.id,
                      context.value?.solutions ?? [],
                      selectedSolutions.value,
                      requested,
                  ),
              )
    if (
        !(await copy(markdown)) ||
        revision.value !== value ||
        requestedSolution.value !== requested
    )
        return
    clearFeedback()
    copied.value = scope
    feedback = setTimeout(clearFeedback, 1600)
}
</script>

<template>
    <div class="question-view">
        <n-skeleton v-if="loading" text :repeat="5" />
        <access-result-view v-else-if="error" :kind="error" :retry="retry" />
        <reading-detail-layout
            v-else-if="revision && context"
            :key="revision.id"
            v-model:tab="tab"
            body-label="题目正文"
            sidebar-label="题目上下文"
            sources-label="审核记录"
            history-eager
            class="question-detail"
        >
            <template #breadcrumbs>
                <reading-breadcrumbs
                    label="题目"
                    archive-route="question-archive"
                    course-archive-route="archive"
                    :courses="courses"
                />
            </template>
            <template #title
                ><markdown-content
                    class="heading-title"
                    role="heading"
                    aria-level="1"
                    :text="title"
            /></template>
            <template #metadata>
                <publication-tag v-if="record" :status="record.status" />
                <n-tag size="small" :bordered="false">{{ structure }}</n-tag>
                <n-tag size="small" :bordered="false" :type="verification.type">{{
                    verification.label
                }}</n-tag>
                <n-tooltip>
                    <template #trigger>
                        <n-button text class="version" @click="copy(revision.id, '已复制版本 ID')">
                            {{
                                current === revision.id
                                    ? '当前修订'
                                    : current
                                      ? '历史修订'
                                      : '指定修订'
                            }}
                            v{{ revision.version }} · {{ revision.id.slice(0, 8) }}
                        </n-button>
                    </template>
                    复制版本 ID：{{ revision.id }}
                </n-tooltip>
            </template>
            <template #actions>
                <reading-icon-button
                    label="复制题目、答案与解析为 Markdown"
                    :icon="copied === 'detail' ? 'check' : 'copy'"
                    size="medium"
                    @click="copyQuestion('detail')"
                />
            </template>
            <section aria-label="题目与解答">
                <n-card size="small" class="stem-card">
                    <reading-icon-button
                        class="copy-question"
                        label="复制题目为 Markdown"
                        :icon="copied === 'question' ? 'check' : 'copy'"
                        :class="{ copied: copied === 'question' }"
                        @click="copyQuestion('question')"
                    />
                    <question-content :node="revision.content" />
                </n-card>
                <question-answers
                    :key="revision.id + ':' + (requestedSolution ?? '')"
                    v-model:selected="selectedSolutions"
                    :node="revision.content"
                    :revision-id="revision.id"
                    :question-label="title"
                    :solutions="context.solutions ?? []"
                    :requested-solution="requestedSolution"
                />
                <question-relations
                    :revision="revision"
                    :relations="context.relations"
                    @saved="retry"
                />
            </section>
            <template #sidebar>
                <question-sidebar
                    :revision="revision"
                    :context="context"
                    :history="history"
                    v-bind="current ? { current } : {}"
                />
            </template>
            <template #sources>
                <revision-sources :context="context" show-audit-details />
            </template>
            <template #history>
                <revision-history
                    kind="questions"
                    :id="revision.question_id"
                    :selected="revision.id"
                    v-bind="current ? { current } : {}"
                    @loaded="history = $event"
                />
            </template>
        </reading-detail-layout>
    </div>
</template>

<style scoped>
.question-view {
    padding-block: 32px;
}
.question-detail {
    --reading-columns: minmax(0, 2fr) minmax(0, 1fr);
    --reading-column-gap: 20px;
}
.heading-title.markdown-content {
    line-height: inherit;
}
.version {
    color: var(--archive-muted);
    font:
        12px/1.5 ui-monospace,
        monospace;
}
.stem-card {
    position: relative;
}
.stem-card :deep(.n-card__content) {
    padding-block: 20px;
    padding-inline-end: 36px;
}
.stem-card :deep(.copy-question) {
    position: absolute;
    top: 6px;
    right: 6px;
    z-index: 1;
    opacity: 0;
    transition: opacity 120ms ease;
}
.stem-card:hover :deep(.copy-question),
.stem-card :deep(.copy-question:focus-visible),
.stem-card :deep(.copy-question.copied) {
    opacity: 1;
}
@media (hover: none) {
    .stem-card :deep(.copy-question) {
        opacity: 1;
    }
}
</style>
