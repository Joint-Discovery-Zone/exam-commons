<script setup lang="ts">
import { Bookmark } from '@vicons/ionicons5'
import {
    NAlert,
    NButton,
    NCard,
    NCheckbox,
    NCollapse,
    NCollapseItem,
    NDescriptions,
    NDescriptionsItem,
    NEmpty,
    NIcon,
    NModal,
    NTag,
    NTime,
    NTooltip,
} from 'naive-ui'
import { computed, onBeforeUnmount, ref, shallowRef, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'

import { ApiError } from 'exam-commons-api-client'
import type { QuestionNode } from 'exam-commons-api-client'

import { userId } from '../../api/auth'
import { createSelfTest, readSelfTest, readSelfTestGrading } from '../../api/selfTests'
import type { ResponseValue, SelfTest } from '../../api/selfTests'
import ExamTaskBar from '../../components/exam/ExamTaskBar.vue'
import MarkdownContent from '../../components/MarkdownContent.vue'
import PaperMissingCard from '../../components/paper/PaperMissingCard.vue'
import PaperQuestion from '../../components/paper/PaperQuestion.vue'
import BlankAnswers from '../../components/question/BlankAnswers.vue'
import QuestionOutline from '../../components/QuestionOutline.vue'
import {
    answerKey,
    examItems,
    itemState,
    reviewChoiceOptions,
    selectedOptionLabels,
    weightedGrade,
} from '../../features/exam/examPresentation'
import type { ExamEntry } from '../../features/exam/examPresentation'
import { useExamLoadingMessage } from '../../features/exam/useExamLoadingMessage'
import {
    trueFalseOption,
    displayedOptions,
    paperBlocks,
    paperOutlineGroups,
} from '../../features/reading/paperPresentation'
import type { FixedReferenceSolution } from '../../features/reading/readingDetails'
import { useVisibleQuestion } from '../../features/reading/useVisibleQuestion'
import AccessResultView from '../system/AccessResultView.vue'

const route = useRoute()
const router = useRouter()
const id = String(route.params.selfTestId)
const owner = userId.value
let active = true
onBeforeUnmount(() => {
    active = false
})
const isCurrent = () => active && owner === userId.value

function personalBlanks(answer: ResponseValue | undefined) {
    if (!answer || typeof answer !== 'object' || Array.isArray(answer)) return {}
    return Object.fromEntries(
        Object.entries(answer).map(([index, value]) => [
            index,
            { values: value.trim() ? [value] : [] },
        ]),
    )
}

const attempt = shallowRef<SelfTest>()
const references = shallowRef<Awaited<ReturnType<typeof readSelfTestGrading>>['solutions']>()
const attemptError = ref<'login-required' | 'service-error' | 'not-found'>()
const solutionsError = ref(false)
const retakeOpen = ref(false)
const creating = ref(false)
const retakeError = ref(false)
const hideFullScore = ref(false)
const listLink = { name: 'my-self-tests' }
const loadingAttempt = computed(() => !attempt.value && !attemptError.value)
const loadingReferences = computed(
    () => !!attempt.value && !references.value && !solutionsError.value,
)

useExamLoadingMessage(() => {
    if (creating.value) return '正在创建自测…'
    if (loadingAttempt.value) return '正在查找已交答卷…'
    if (loadingReferences.value) return '正在读取参考解答…'
    return ''
})

const answers = computed(() => {
    const values = new Map<string, ResponseValue>()
    for (const row of attempt.value?.answers ?? []) {
        if (row.answer !== null) values.set(answerKey(row), row.answer)
    }
    return values
})
const items = computed(() => (attempt.value ? examItems(attempt.value) : []))
const markedItems = computed(() => new Set(attempt.value?.marked_item_ids))
const isMarked = (entry: ExamEntry) => markedItems.value.has(entry.key)
const grades = computed(
    () => new Map(attempt.value?.grades.map((grade) => [answerKey(grade), grade])),
)

function reviewedOptions(itemKey: string, node: QuestionNode) {
    const key = itemKey + ':' + node.id
    return reviewChoiceOptions(
        node,
        answers.value.get(key),
        grades.value.get(key),
        references.value,
    )
}

const hiddenItemKeys = computed(() => {
    const hidden = new Set<string>()
    if (hideFullScore.value) {
        for (const entry of items.value) {
            if (outlineState(entry) === '满分') hidden.add(entry.key)
        }
    }
    return hidden
})
const hasVisibleItems = computed(() => items.value.length > hiddenItemKeys.value.size)
const blocks = computed(() => paperBlocks(attempt.value?.body ?? '', items.value))
const outlineGroups = computed(() =>
    hasVisibleItems.value
        ? paperOutlineGroups(
              blocks.value.filter(
                  (block) => !('entry' in block) || !hiddenItemKeys.value.has(block.entry.key),
              ),
          )
        : [],
)
const pending = computed(
    () => attempt.value?.grades.filter((grade) => grade.score === null).length ?? 0,
)
function rate(entry: ExamEntry) {
    const scores = entry.targets.map(
        ({ node }) => grades.value.get(entry.key + ':' + node.id)?.score,
    )
    if (!scores.length || scores.some((score) => score == null)) return null
    return scores.reduce<number>((total, score) => total + (score ?? 0), 0) / scores.length
}

function displayedGrade(percent: number, maxScore: string | null) {
    return maxScore === null
        ? `${Number(percent.toFixed(2))}%`
        : `${Number(((percent * Number(maxScore)) / 100).toFixed(3))} / ${maxScore} 分`
}

function pointsLabel(earned: number, total: number) {
    return `${Number(earned.toFixed(3))} / ${Number(total.toFixed(3))} 分`
}

const weightedResults = computed(
    () =>
        new Map(
            items.value.map((entry) => [
                entry.key,
                weightedGrade(entry, (node) => grades.value.get(entry.key + ':' + node)?.score),
            ]),
        ),
)

function outlineState(entry: ExamEntry) {
    const percent = rate(entry)
    if (percent === null) return '暂未评分'
    const points = weightedResults.value.get(entry.key)
    const score = points && points.total > 0 ? (points.earned / points.total) * 100 : percent
    if (percent === 100 || score >= 100) return '满分'
    return score === 0 ? '不得分' : '部分得分'
}

function itemGrade(entry: ExamEntry) {
    const weighted = weightedResults.value.get(entry.key)
    if (weighted) return pointsLabel(weighted.earned, weighted.total)
    const percent = rate(entry)
    return percent === null ? null : displayedGrade(percent, null)
}

const result = computed(() => {
    const summary = attempt.value?.score_summary
    if (!summary) return null
    if (summary.earned !== null && summary.total !== null)
        return pointsLabel(summary.earned, summary.total)
    return summary.rate === null ? null : displayedGrade(summary.rate, null)
})
const anchors = computed(() =>
    items.value
        .filter((entry) => !hiddenItemKeys.value.has(entry.key))
        .map((entry) => 'review-' + entry.key),
)
const requestedAnchor = ref('')
const currentAnchor = useVisibleQuestion(
    () => anchors.value,
    () => 96,
    () => requestedAnchor.value,
)
const currentItem = computed(() => currentAnchor.value.slice('review-'.length))

function jump(key: string) {
    requestedAnchor.value = 'review-' + key
    document.getElementById(requestedAnchor.value)?.scrollIntoView()
}

watch(
    [attempt, () => route.hash],
    ([loaded, hash]) => {
        if (loaded && hash.startsWith('#review-')) jump(hash.slice('#review-'.length))
    },
    { flush: 'post' },
)

const state = (entry: ExamEntry) => itemState(entry, answers.value)
const totalItems = computed(() => items.value.filter((entry) => entry.targets.length).length)
const answeredItems = computed(
    () => items.value.filter((entry) => state(entry) === '已作答').length,
)
const unansweredItems = computed(
    () => items.value.filter((entry) => state(entry) === '未作答').length,
)
const partialItems = computed(() => totalItems.value - answeredItems.value - unansweredItems.value)

const solutionsByItem = computed(() => {
    const result = new Map<string, FixedReferenceSolution[]>()
    if (!references.value) return result
    for (const entry of items.value) {
        const solutions: FixedReferenceSolution[] = []
        for (const { node } of entry.targets) {
            for (const ref of grades.value.get(entry.key + ':' + node.id)?.reference_revision_ids ??
                []) {
                const solution = references.value[ref]
                if (solution && entry.item.question_revision_id)
                    solutions.push({
                        id: ref,
                        question_node_id: node.id,
                        question_revision_id: entry.item.question_revision_id,
                        current_revision: solution,
                    })
            }
        }
        result.set(entry.key, solutions)
    }
    return result
})

async function loadSolutions() {
    solutionsError.value = false
    try {
        const data = await readSelfTestGrading(id)
        if (isCurrent()) {
            attempt.value = data
            references.value = data.solutions
        }
    } catch {
        if (isCurrent()) solutionsError.value = true
    }
}

async function load() {
    attemptError.value = undefined
    try {
        const data = await readSelfTest(id)
        if (!isCurrent()) return
        if (!data.submitted_at) {
            await router.replace({ name: 'self-test', params: { selfTestId: id } })
            return
        }
        attempt.value = data
        await loadSolutions()
    } catch (cause) {
        if (!isCurrent()) return
        const status = cause instanceof ApiError ? cause.status : 0
        attemptError.value =
            status === 401
                ? 'login-required'
                : [400, 403, 404, 422].includes(status)
                  ? 'not-found'
                  : 'service-error'
    }
}

async function retake() {
    if (!attempt.value || creating.value || !isCurrent()) return
    creating.value = true
    retakeError.value = false
    try {
        const { name, body, course_id } = attempt.value
        const items = attempt.value.items.map(
            ({ id, number, question_revision_id, score, node_scores }) => ({
                id,
                number,
                question_revision_id,
                score,
                node_scores,
            }),
        )
        const next = await createSelfTest({ name, course_id, items, body })
        if (isCurrent()) await router.push({ name: 'self-test', params: { selfTestId: next.id } })
    } catch {
        if (isCurrent()) retakeError.value = true
    } finally {
        creating.value = false
    }
}
void load()
</script>

<template>
    <exam-task-bar :back="listLink" :title="attempt?.name" review>
        <n-checkbox v-if="attempt" v-model:checked="hideFullScore">隐藏已得满分的题目</n-checkbox>
        <n-button v-if="attempt" type="primary" :disabled="creating" @click="retakeOpen = true"
            >再次自测</n-button
        >
    </exam-task-bar>
    <main class="archive-container workspace" :aria-busy="loadingAttempt">
        <access-result-view v-if="attemptError" :kind="attemptError" :retry="load" />
        <template v-else-if="attempt">
            <n-alert v-if="retakeError" type="error"
                >未能确认是否已创建，请先查看「我的自测」。</n-alert
            >
            <n-descriptions
                class="workspace-summary review-summary"
                :column="4"
                label-placement="top"
                bordered
            >
                <n-descriptions-item label="答卷记录">
                    <n-tooltip>
                        <template #trigger><span>自测 {{ attempt.id.slice(0, 8) }}</span></template>
                        {{ attempt.id }}
                    </n-tooltip>
                </n-descriptions-item>
                <n-descriptions-item label="提交时间"
                    ><n-time :time="new Date(attempt.submitted_at!)" format="yyyy-MM-dd HH:mm:ss"
                /></n-descriptions-item>
                <n-descriptions-item label="得分">
                    {{ pending ? `${pending} 小问待批改` : (result ?? '—') }}
                </n-descriptions-item>
                <n-descriptions-item label="作答完成情况">
                    已答 {{ answeredItems }} / {{ totalItems }} 题 · {{ unansweredItems }} 题未作答
                    <template v-if="partialItems"> · {{ partialItems }} 题部分已答</template>
                </n-descriptions-item>
            </n-descriptions>

            <div class="workspace-columns">
                <div :aria-busy="loadingReferences">
                    <n-alert v-if="solutionsError" type="error">
                        参考解答加载失败；已提交的作答不受影响。<n-button
                            text
                            @click="loadSolutions"
                            >重试读取解答</n-button
                        >
                    </n-alert>
                    <n-empty v-if="!items.length" description="该答卷没有题目" />
                    <n-empty v-else-if="!hasVisibleItems" description="已隐藏所有题目" />
                    <template
                        v-for="(block, index) in blocks"
                        :key="'entry' in block ? block.entry.key : index"
                    >
                        <markdown-content
                            v-if="'markdown' in block && items.length"
                            v-show="hasVisibleItems"
                            :text="block.renderSource"
                            paper-body
                        />
                        <article
                            v-for="entry in 'entry' in block ? [block.entry] : []"
                            v-show="!hiddenItemKeys.has(entry.key)"
                            :id="'review-' + entry.key"
                            :key="entry.key"
                            class="review-item"
                        >
                            <n-tag v-if="isMarked(entry)" size="small" class="review-mark">
                                <template #icon
                                    ><n-icon
                                        :component="Bookmark"
                                        color="var(--exam-mark-color)"
                                        aria-hidden="true"
                                /></template>
                                已标记
                            </n-tag>
                            <paper-question
                                v-if="
                                    entry.node &&
                                    entry.targets.length &&
                                    entry.item.question_revision_id
                                "
                                :node="entry.node"
                                :item="entry.item"
                                :revision-id="entry.item.question_revision_id"
                                :points="entry.item.score"
                                :label="entry.label"
                                :review-solutions="solutionsByItem.get(entry.key)"
                                review
                                :review-options="(node) => reviewedOptions(entry.key, node)"
                            >
                                <template #beforeSolutions>
                                    <n-card size="small" class="review-grading">
                                        <n-collapse :default-expanded-names="['grading']">
                                            <n-collapse-item name="grading" title="作答与批改信息">
                                                <section
                                                    v-for="{ node, label } in entry.targets"
                                                    :key="node.id"
                                                    class="review-part"
                                                >
                                                    <h3 v-if="label">第 {{ label }} 问</h3>
                                                    <dl class="review-fields">
                                                        <dt>我的答案</dt>
                                                        <dd
                                                            v-for="answer in [
                                                                answers.get(
                                                                    entry.key + ':' + node.id,
                                                                ),
                                                            ]"
                                                            :key="node.id"
                                                        >
                                                            <blank-answers
                                                                v-if="
                                                                    node.content?.kind ===
                                                                        'ATOMIC' &&
                                                                    node.content.data.type ===
                                                                        'FILL_BLANK'
                                                                "
                                                                :stem="node.content.data.stem ?? ''"
                                                                :answers="personalBlanks(answer)"
                                                                missing="未作答"
                                                            />
                                                            <span
                                                                v-else-if="answer === undefined"
                                                                class="review-hint"
                                                                >未作答</span
                                                            >
                                                            <span
                                                                v-else-if="
                                                                    typeof answer === 'boolean'
                                                                "
                                                                >{{
                                                                    trueFalseOption(answer).label
                                                                }}.
                                                                {{
                                                                    trueFalseOption(answer).content
                                                                }}</span
                                                            >
                                                            <div
                                                                v-else-if="
                                                                    typeof answer === 'string' &&
                                                                    node.content?.kind ===
                                                                        'ATOMIC' &&
                                                                    node.content.data.type ===
                                                                        'SINGLE_CHOICE'
                                                                "
                                                                class="review-choice"
                                                            >
                                                                <span
                                                                    >{{
                                                                        selectedOptionLabels(
                                                                            answer,
                                                                            node,
                                                                            entry.item,
                                                                        )
                                                                    }}.</span
                                                                >
                                                                <markdown-content
                                                                    v-for="option in displayedOptions(
                                                                        node,
                                                                        entry.item,
                                                                    ).filter(
                                                                        (option) =>
                                                                            option.id === answer &&
                                                                            option.content,
                                                                    )"
                                                                    :key="option.id"
                                                                    :text="option.content ?? ''"
                                                                />
                                                            </div>
                                                            <span
                                                                v-else-if="Array.isArray(answer)"
                                                                >{{
                                                                    selectedOptionLabels(
                                                                        answer,
                                                                        node,
                                                                        entry.item,
                                                                    )
                                                                }}</span
                                                            >
                                                            <markdown-content
                                                                v-else-if="
                                                                    typeof answer === 'string'
                                                                "
                                                                class="review-personal-answer"
                                                                :text="answer"
                                                            />
                                                        </dd>
                                                        <template
                                                            v-for="grade in [
                                                                grades.get(
                                                                    entry.key + ':' + node.id,
                                                                ),
                                                            ]"
                                                            :key="node.id"
                                                        >
                                                            <dt>得分</dt>
                                                            <dd>
                                                                <span
                                                                    v-if="grade?.score == null"
                                                                    class="review-hint"
                                                                    >待批改</span
                                                                >
                                                                <template v-else>{{
                                                                    displayedGrade(
                                                                        grade.score,
                                                                        entry.node === node
                                                                            ? entry.item.score
                                                                            : (entry.item.node_scores.find(
                                                                                  (score) =>
                                                                                      score.question_node_id ===
                                                                                      node.id,
                                                                              )?.score ?? null),
                                                                    )
                                                                }}</template>
                                                            </dd>
                                                            <template v-if="grade?.feedback">
                                                                <dt>评语</dt>
                                                                <dd
                                                                    ><markdown-content
                                                                        :text="grade.feedback"
                                                                /></dd>
                                                            </template>
                                                        </template>
                                                    </dl>
                                                </section>
                                                <dl
                                                    v-if="
                                                        entry.node?.content?.kind === 'COMPOSITE' &&
                                                        itemGrade(entry) !== null
                                                    "
                                                    class="review-fields review-total"
                                                >
                                                    <dt>整题得分</dt>
                                                    <dd>{{ itemGrade(entry) }}</dd>
                                                </dl>
                                            </n-collapse-item>
                                        </n-collapse>
                                    </n-card>
                                </template>
                            </paper-question>
                            <paper-missing-card v-else :label="entry.label + '.'">
                                此题位交卷时未生成作答控件，不计入未答统计。
                            </paper-missing-card>
                        </article>
                    </template>
                </div>
                <question-outline
                    class="workspace-outline"
                    :groups="outlineGroups"
                    :state="outlineState"
                    :is-marked="isMarked"
                    :current="currentItem"
                    :answered="answeredItems"
                    :total="totalItems"
                    mode="review"
                    @jump="jump"
                />
            </div>
        </template>
        <n-modal
            v-model:show="retakeOpen"
            preset="dialog"
            title="再次自测"
            positive-text="确认"
            negative-text="取消"
            @positive-click="retake"
        >
            保留这份已交答卷，并使用相同的题目新建一份自测。
        </n-modal>
    </main>
</template>

<style scoped>
.review-summary {
    background: var(--archive-surface);
    font-variant-numeric: tabular-nums;
    overflow-x: auto;
}
.review-summary :deep(table) {
    table-layout: fixed;
    min-width: 650px;
}
.review-item {
    margin: 12px 0 20px;
    scroll-margin-top: 96px;
}
.review-mark {
    margin-bottom: 8px;
}
.review-grading {
    margin-top: 8px;
}
.review-part + .review-part,
.review-total {
    border-top: 1px solid var(--archive-border);
    margin-top: 12px;
    padding-top: 12px;
}
.review-part h3 {
    margin: 0 0 8px;
    font-size: inherit;
}
.review-fields {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    gap: 8px 16px;
    margin: 0;
}
.review-fields dt,
.review-hint {
    color: var(--archive-muted);
}
.review-fields dd {
    margin: 0;
    overflow-wrap: anywhere;
}
.review-fields.review-total {
    margin-top: 12px;
}
.review-choice {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    align-items: baseline;
}
.review-choice {
    column-gap: 4px;
}
.review-personal-answer :deep(p) {
    white-space: pre-wrap;
}
@media (prefers-reduced-motion: no-preference) {
    :global(html:has(.review-item)) {
        scroll-behavior: smooth;
    }
}
</style>
