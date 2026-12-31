<script lang="ts">
// Scrolling can make several cards visible in the same frame. Limit shared
// request concurrency instead of opening every card's request at once.
const solutionQueue: (() => Promise<void>)[] = []
let activeSolutionRequests = 0

function runNextSolutionRequest() {
    if (activeSolutionRequests >= 2) return
    const next = solutionQueue.shift()
    if (!next) return
    activeSolutionRequests++
    void next().finally(() => {
        activeSolutionRequests--
        runNextSolutionRequest()
    })
}
</script>

<script setup lang="ts">
import { NAlert, NButton, NCard, NSkeleton, useMessage } from 'naive-ui'
import { computed, onBeforeUnmount, onMounted, ref, shallowRef } from 'vue'
import { useRouter } from 'vue-router'

import type {
    ArchiveRecord,
    PaperItem,
    QuestionNode,
    QuestionRevision,
    RevisionContext,
    SolutionRevision,
} from 'exam-commons-api-client'

import { readerApi } from '../../api/archive'
import { questionMarkdown, type ReviewedOptions } from '../../features/reading/paperPresentation'
import type { FixedReferenceSolution } from '../../features/reading/readingDetails'
import { useReadingCopy } from '../../features/reading/useReadingCopy'
import MarkdownContent from '../MarkdownContent.vue'
import QuestionContent from '../question/QuestionContent.vue'
import QuestionAnswers from '../reading/QuestionAnswers.vue'
import ReadingIconButton from '../ReadingIconButton.vue'
import PaperStemCard from './PaperStemCard.vue'

const props = defineProps<{
    node: QuestionNode
    item: PaperItem
    revisionId: string
    label: string
    points?: string | null | undefined
    review?: boolean
    preserveOptionLabels?: boolean
    reviewSolutions?: FixedReferenceSolution[] | undefined
    reviewOptions?: ((node: QuestionNode) => ReviewedOptions | undefined) | undefined
}>()
defineSlots<{
    atomic?: (props: { node: QuestionNode; label?: string | undefined }) => unknown
    beforeSolutions?: () => unknown
}>()
const router = useRouter()
const message = useMessage()
const copy = useReadingCopy()
const displayLabel = computed(() =>
    props.review || /^\d+$/.test(props.label) ? props.label + '.' : props.label,
)
const stem = ref<HTMLElement>()
const solutions = shallowRef<ArchiveRecord<SolutionRevision>[]>()
const visibleSolutions = computed(() => (props.review ? props.reviewSolutions : solutions.value))
const error = ref(false)
const navigating = ref(false)
let active = true
let observer: IntersectionObserver | undefined

function loadSolutions() {
    error.value = false
    solutionQueue.push(async () => {
        if (!active) return
        try {
            const details = await readerApi.get<RevisionContext>(
                'revisions/' + props.revisionId + '/context',
            )
            if (active) solutions.value = details.solutions ?? []
        } catch {
            if (active) error.value = true
        }
    })
    runNextSolutionRequest()
}

// Determine empty answer cards before expansion, without fetching every offscreen question up front.
onMounted(() => {
    if (props.review) return
    if (!stem.value || typeof IntersectionObserver === 'undefined') {
        void loadSolutions()
        return
    }
    observer = new IntersectionObserver(
        (entries) => {
            if (!entries.some((entry) => entry.isIntersecting)) return
            observer?.disconnect()
            void loadSolutions()
        },
        { rootMargin: '350px' },
    )
    observer.observe(stem.value)
})
onBeforeUnmount(() => {
    active = false
    observer?.disconnect()
})

async function openQuestion(event?: MouseEvent) {
    if (navigating.value || event?.defaultPrevented) return
    if (event) {
        if (event.target instanceof Element && event.target.closest('a, button, input')) return
        if (window.getSelection()?.toString()) return
    }
    navigating.value = true
    try {
        const value = await readerApi.get<QuestionRevision>('revisions/' + props.revisionId)
        await router.push({
            name: 'question',
            params: { questionId: value.question_id },
            query: { revision: value.id },
        })
    } catch {
        message.error('无法打开该版本题目。')
    } finally {
        navigating.value = false
    }
}

function copyPaperItem() {
    void copy(
        questionMarkdown(props.node, {
            label: props.label,
            score: props.points,
            item: props.item,
            itemNotes: props.item.notes,
            preserveOptionLabels: props.preserveOptionLabels,
        }),
    )
}
</script>

<template>
    <div ref="stem">
        <paper-stem-card interactive @click="openQuestion">
            <button
                class="question-link"
                type="button"
                :aria-label="'查看 ' + displayLabel + ' 的固定版本题目'"
                @click.stop="openQuestion()"
            />
            <reading-icon-button
                class="copy-question"
                label="复制题位为 Markdown"
                @click.stop="copyPaperItem"
            />
            <question-content
                :node="node"
                :item="item"
                :label="displayLabel"
                :points="points"
                :review-options="reviewOptions"
                :preserve-option-labels="preserveOptionLabels"
            >
                <template #atomic="slotProps"><slot name="atomic" v-bind="slotProps" /></template>
            </question-content>
            <markdown-content v-if="item.notes" class="item-notes" :text="item.notes" />
        </paper-stem-card>
    </div>
    <slot name="beforeSolutions" />
    <n-alert v-if="error" class="answer-state" type="error"
        >暂时无法加载解析。<n-button text @click="loadSolutions">重试</n-button></n-alert
    >
    <question-answers
        v-else-if="visibleSolutions"
        :node="node"
        :revision-id="revisionId"
        :question-label="'第 ' + displayLabel + ' 题'"
        :solutions="visibleSolutions"
        :item="item"
        :review="review"
        :preserve-option-labels="preserveOptionLabels"
    >
        <template v-if="review" #unavailable>
            <n-button text type="primary" :loading="navigating" @click="openQuestion()"
                >查看题目详情</n-button
            >
        </template>
    </question-answers>
    <n-card v-else-if="!review" class="answer-state" size="small"
        ><n-skeleton text width="9em"
    /></n-card>
</template>

<style scoped>
.question-link {
    position: absolute;
    top: 12px;
    left: 12px;
    width: 1px;
    height: 1px;
    opacity: 0;
}
.stem-card :deep(.copy-question) {
    position: absolute;
    z-index: 1;
    right: 6px;
    top: 6px;
    opacity: 0;
}
.stem-card:hover :deep(.copy-question),
.stem-card:focus-within :deep(.copy-question),
.stem-card :deep(.copy-question:focus-visible) {
    opacity: 1;
}
.answer-state,
.item-notes {
    margin-top: 8px;
}
.item-notes {
    color: var(--archive-muted);
}
@media (hover: none) {
    .stem-card :deep(.copy-question) {
        opacity: 1;
    }
}
</style>
