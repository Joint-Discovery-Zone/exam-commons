<script setup lang="ts">
import {
    NCard,
    NCollapse,
    NCollapseItem,
    NDescriptions,
    NDescriptionsItem,
    NModal,
    NTabPane,
    NTabs,
    NTime,
    useMessage,
} from 'naive-ui'
import { computed, onBeforeUnmount, ref, shallowRef, watch } from 'vue'

import type {
    PaperItem,
    PublicationStatus,
    QuestionNode,
    RevisionContext,
    SolutionRevision,
} from 'exam-commons-api-client'

import { readerApi } from '../../api/archive'
import {
    answerMarkdown,
    questionSolutionParts,
    solutionMarkdown,
    type DisplaySolution,
} from '../../features/reading/paperPresentation'
import {
    loadContributors,
    verificationSummary,
    type Contributor,
} from '../../features/reading/readingDetails'
import { useReadingCopy } from '../../features/reading/useReadingCopy'
import MarkdownContent from '../MarkdownContent.vue'
import PublicationTag from '../PublicationTag.vue'
import BlankAnswers from '../question/BlankAnswers.vue'
import ReadingIconButton from '../ReadingIconButton.vue'
import ContributorLink from './ContributorLink.vue'

const props = defineProps<{
    preserveOptionLabels?: boolean
    node: QuestionNode
    revisionId: string
    questionLabel: string
    solutions: DisplaySolution[]
    item?: PaperItem
    review?: boolean
    requestedSolution?: string | undefined
}>()
defineSlots<{ unavailable?: () => unknown }>()

const selected = defineModel<Record<string, string>>('selected', { default: () => ({}) })
function selectSolution(nodeId: string, solutionId: string | number) {
    selected.value = { ...selected.value, [nodeId]: String(solutionId) }
}

const parts = computed(() =>
    questionSolutionParts(
        props.node,
        props.revisionId,
        props.solutions,
        selected.value,
        props.requestedSolution,
    ),
)
// Read selection inside the collapse content so it updates even when the slot is retained.
const currentByNode = computed(
    () => new Map(parts.value.map(({ node, current }) => [node.id, current])),
)
const copy = useReadingCopy()
const optionContext = computed(() => ({
    item: props.item,
    preserveOptionLabels: props.preserveOptionLabels,
}))
const copied = ref('')
const message = useMessage()
let copyTimer: number | undefined
let active = true
onBeforeUnmount(() => {
    active = false
    window.clearTimeout(copyTimer)
})
const metadataOpen = ref(false)
const metadata = shallowRef<{
    solution: SolutionRevision
    nodeLabel: string
    status: PublicationStatus | undefined
}>()
const details = shallowRef<RevisionContext>()
const author = shallowRef<Contributor>()
const loading = ref(false)
const loadingRevision = ref(false)

watch(
    [metadataOpen, metadata],
    async ([open, entry], _, cleanup) => {
        if (!open || !entry) return
        let active = true
        cleanup(() => {
            active = false
        })
        details.value = undefined
        author.value = undefined
        loading.value = true
        const [contributors, context] = await Promise.all([
            loadContributors([entry.solution.created_by]),
            readerApi
                .get<RevisionContext>('revisions/' + entry.solution.id + '/context')
                .catch(() => undefined),
        ])
        if (!active) return
        author.value = contributors.get(entry.solution.created_by)
        details.value = context
        loading.value = false
    },
    { flush: 'sync' },
)

async function showMetadata(record: DisplaySolution, nodeLabel: string) {
    if (loadingRevision.value) return
    loadingRevision.value = true
    try {
        const solution =
            'status' in record
                ? record.current_revision
                : await readerApi.get<SolutionRevision>('revisions/' + record.id)
        if (!active) return
        metadata.value = {
            solution,
            nodeLabel,
            status: 'status' in record ? record.status : undefined,
        }
        metadataOpen.value = true
    } catch {
        if (active) message.error('暂时无法读取解答元信息。')
    } finally {
        loadingRevision.value = false
    }
}

async function copySolution(record: DisplaySolution, node: QuestionNode) {
    if (
        !(await copy(solutionMarkdown(record.current_revision, node, optionContext.value))) ||
        !active
    )
        return
    copied.value = record.id
    window.clearTimeout(copyTimer)
    copyTimer = window.setTimeout(() => {
        copied.value = ''
    }, 1500)
}
</script>

<template>
    <n-card v-for="part in parts" :key="part.node.id" size="small" class="answer-card">
        <div v-if="!part.current" class="empty unavailable-answer">
            <span
                ><template v-if="part.label">第 {{ part.label }} 问 · </template
                >{{
                    review ? '当前版本暂无可见参考解答（不代表作答有误）' : '暂无答案与解析。'
                }}</span
            >
            <slot v-if="review" name="unavailable" />
        </div>
        <n-collapse
            v-else
            :default-expanded-names="
                review ||
                (requestedSolution &&
                    part.solutions.some((solution) => solution.id === requestedSolution))
                    ? [part.node.id]
                    : []
            "
        >
            <n-collapse-item :name="part.node.id">
                <template #header
                    >{{ part.label ? '第 ' + part.label + ' 问 · ' : ''
                    }}{{ review ? '参考解答与解析' : '答案与解析' }}</template
                >
                <n-tabs
                    v-if="part.solutions.length > 1"
                    type="line"
                    :value="currentByNode.get(part.node.id)?.id ?? part.current.id"
                    @update:value="selectSolution(part.node.id, $event)"
                >
                    <n-tab-pane
                        v-for="(solution, index) in part.solutions"
                        :key="solution.id"
                        :name="solution.id"
                    >
                        <template #tab>{{
                            solution.current_revision.title || '解法 ' + (index + 1)
                        }}</template>
                    </n-tab-pane>
                </n-tabs>
                <template v-for="record in [currentByNode.get(part.node.id)]" :key="record?.id">
                    <template
                        v-for="solution in [record?.current_revision]"
                        :key="record?.id ?? ''"
                    >
                        <template v-if="record && solution">
                            <dl
                                v-if="solution.answer || solution.explanation"
                                class="solution-fields"
                            >
                                <template v-if="solution.answer">
                                    <dt>参考答案</dt>
                                    <dd>
                                        <blank-answers
                                            v-if="solution.answer.type === 'FILL_BLANK'"
                                            :stem="
                                                part.node.content?.kind === 'ATOMIC'
                                                    ? (part.node.content.data.stem ?? '')
                                                    : ''
                                            "
                                            :answers="
                                                Object.fromEntries(
                                                    solution.answer.data.blanks.map((blank) => [
                                                        blank.index,
                                                        {
                                                            values: blank.accepted_answers,
                                                            notes: blank.notes,
                                                        },
                                                    ]),
                                                )
                                            "
                                            missing="未提供"
                                        />
                                        <markdown-content
                                            v-else
                                            :text="
                                                answerMarkdown(
                                                    solution.answer,
                                                    part.node,
                                                    optionContext,
                                                )
                                            "
                                        />
                                    </dd>
                                </template>
                                <template v-if="solution.explanation">
                                    <dt class="solution-explanation">参考解析</dt>
                                    <dd class="solution-explanation"
                                        ><markdown-content :text="solution.explanation"
                                    /></dd>
                                </template>
                            </dl>
                            <markdown-content
                                v-if="solution.notes"
                                class="muted"
                                :text="solution.notes"
                            />
                            <div class="answer-actions">
                                <reading-icon-button
                                    :icon="copied === record.id ? 'check' : 'copy'"
                                    :label="
                                        copied === record.id
                                            ? '已复制 Markdown'
                                            : '复制当前答案与解析为 Markdown'
                                    "
                                    @click="copySolution(record, part.node)"
                                />
                                <reading-icon-button
                                    icon="info"
                                    label="查看元信息"
                                    @click="showMetadata(record, part.label)"
                                />
                            </div>
                        </template>
                    </template>
                </template>
            </n-collapse-item>
        </n-collapse>
    </n-card>
    <p v-if="!parts.length" class="empty no-parts">暂无答案与解析。</p>
    <n-modal
        v-model:show="metadataOpen"
        :preset="review ? 'dialog' : 'card'"
        :title="review ? '答案与解析元信息' : '解答元信息'"
        style="width: min(520px, 92vw)"
    >
        <n-descriptions v-if="metadata" :column="1" label-placement="left">
            <n-descriptions-item label="所属题目">{{ questionLabel }}</n-descriptions-item>
            <n-descriptions-item label="题目版本 ID"
                ><code>{{ revisionId }}</code></n-descriptions-item
            >
            <n-descriptions-item label="原子节点">{{
                metadata.nodeLabel ? '第 ' + metadata.nodeLabel + ' 问' : '整题'
            }}</n-descriptions-item>
            <n-descriptions-item label="解答版本 ID"
                ><code>{{ metadata.solution.id }}</code> · v{{
                    metadata.solution.version
                }}</n-descriptions-item
            >
            <n-descriptions-item v-if="metadata.status" label="发布状态"
                ><publication-tag :status="metadata.status"
            /></n-descriptions-item>
            <n-descriptions-item label="贡献者">
                <contributor-link :contributor="author">
                    <template #fallback>{{ loading ? '加载中…' : '署名不可用' }}</template>
                </contributor-link>
            </n-descriptions-item>
            <n-descriptions-item label="提交时间"
                ><n-time :time="new Date(metadata.solution.created_at)"
            /></n-descriptions-item>
            <n-descriptions-item label="来源">
                {{
                    loading
                        ? '加载中…'
                        : details
                          ? details.sources
                                ?.map((source) => source.name)
                                .filter(Boolean)
                                .join('、') || '暂无可见来源'
                          : '暂不可读取'
                }}
            </n-descriptions-item>
            <n-descriptions-item label="核验状态">
                {{
                    loading
                        ? '加载中…'
                        : details
                          ? verificationSummary(
                                details.verification_status[metadata.solution.id],
                            ) || '暂无可见核验结论'
                          : '暂不可读取'
                }}
            </n-descriptions-item>
        </n-descriptions>
    </n-modal>
</template>

<style scoped>
.answer-card {
    margin-top: 8px;
}
.solution-fields {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    gap: 8px 16px;
    margin-block: 8px;
}
.solution-fields dt {
    color: var(--archive-muted);
}
.solution-fields dd {
    margin: 0;
    overflow-wrap: anywhere;
}
.solution-explanation {
    grid-column: 1 / -1;
}
.answer-actions {
    display: flex;
    gap: 6px;
    margin-top: 8px;
}
.muted,
.empty {
    color: var(--archive-muted);
}
.unavailable-answer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 8px;
}
.empty {
    margin: 0;
}
.no-parts {
    margin-top: 8px;
}
code {
    overflow-wrap: anywhere;
}
</style>
