<script setup lang="ts">
import { CloudDoneOutline } from '@vicons/ionicons5'
import { NAlert, NButton, NEmpty, NIcon, NModal, NProgress, NSpace, NTime } from 'naive-ui'
import { computed, nextTick, onBeforeUnmount, onMounted, ref, shallowRef } from 'vue'
import { onBeforeRouteLeave, onBeforeRouteUpdate, useRoute, useRouter } from 'vue-router'
import type { RouteLocationRaw } from 'vue-router'

import { ApiError } from 'exam-commons-api-client'

import { userId } from '../../api/auth'
import {
    readSelfTest,
    saveSelfTestAnswer,
    saveSelfTestMark,
    submitSelfTest,
} from '../../api/selfTests'
import type { ResponseAnswer, ResponseValue, SelfTest, SelfTestItemMark } from '../../api/selfTests'
import ExamAnswerInput from '../../components/exam/ExamAnswerInput.vue'
import ExamTaskBar from '../../components/exam/ExamTaskBar.vue'
import MarkdownContent from '../../components/MarkdownContent.vue'
import PaperMissingCard from '../../components/paper/PaperMissingCard.vue'
import PaperStemCard from '../../components/paper/PaperStemCard.vue'
import QuestionContent from '../../components/question/QuestionContent.vue'
import QuestionOutline from '../../components/QuestionOutline.vue'
import ReadingIconButton from '../../components/ReadingIconButton.vue'
import { answerKey, examItems, itemState } from '../../features/exam/examPresentation'
import type { ExamEntry } from '../../features/exam/examPresentation'
import { acquireExam, examScope, readSession, writeSession } from '../../features/exam/examSession'
import { useExamLoadingMessage } from '../../features/exam/useExamLoadingMessage'
import {
    paperBlocks,
    paperItemHeadings,
    paperOutlineGroups,
    questionMarkdown,
} from '../../features/reading/paperPresentation'
import { useReadingCopy } from '../../features/reading/useReadingCopy'

type DraftWrite = ResponseAnswer | SelfTestItemMark

interface Draft {
    write: DraftWrite
    base: ResponseValue | null
    sent?: ResponseValue | null
    conflict?: boolean
}

// Marks use the item ID; answers use the item + node key.
const draftKey = (write: DraftWrite) => ('marked' in write ? write.item_id : answerKey(write))
const draftValue = (write: DraftWrite) => ('marked' in write ? write.marked : write.answer)

const route = useRoute()
const router = useRouter()
const copy = useReadingCopy()
const selfTestId = String(route.params.selfTestId)
const owner = userId.value!
const key = examScope(owner, selfTestId)
const review = { name: 'self-test-review', params: { selfTestId } }
const listLink = { name: 'my-self-tests' }
const accountLink = { name: 'account', query: { redirect: route.fullPath } }

let release: (() => void) | undefined
let active = true
let saveTask: Promise<void> | undefined
let allowLeave = false
const closed = ref(false)
const isCurrent = () => active && userId.value === owner

const snapshot = shallowRef<SelfTest>()
const loading = ref(false)
const loadError = ref('')
const loginRequired = ref(false)
const local = ref(new Map<string, ResponseValue>())
const saved = new Map<string, ResponseValue>()
const drafts = ref(new Map<string, Draft>())
const saveError = ref('')
const storageOk = ref(true)
const saving = ref(false)
const submitting = ref(false)
const submitted = ref(false)
const submissionPending = ref(readSession(key + ':submit') === 'pending')
const submitError = ref('')
const confirmOpen = ref(false)
const currentKey = ref(readSession(key + ':item') ?? '')
const savedAt = ref(Number(readSession(key + ':saved-at')) || undefined)
const questionRegion = ref<HTMLElement>()
const items = computed(() => (snapshot.value ? examItems(snapshot.value) : []))
const current = computed(
    () => items.value.find((entry) => entry.key === currentKey.value) ?? items.value[0],
)
const blocks = computed(() => paperBlocks(snapshot.value?.body ?? '', items.value))
const outlineGroups = computed(() => paperOutlineGroups(blocks.value))
const instructions = computed(() => {
    const position = blocks.value.findIndex(
        (block) => 'entry' in block && block.entry === current.value,
    )
    const before = blocks.value[position - 1]
    return before && 'markdown' in before ? before : undefined
})
const inheritedHeadings = computed(() =>
    paperItemHeadings(outlineGroups.value, current.value).filter(
        (heading) => !instructions.value?.headings.includes(heading),
    ),
)
const index = computed(() => (current.value ? items.value.indexOf(current.value) : -1))
const total = computed(() => items.value.reduce((sum, entry) => sum + entry.targets.length, 0))
const answered = computed(() => items.value.reduce((sum, entry) => sum + count(entry), 0))
const totalItems = computed(() => items.value.filter((entry) => entry.targets.length).length)
const answeredItems = computed(
    () => items.value.filter((entry) => state(entry) === '已作答').length,
)
const conflicts = computed(() => [...drafts.value.values()].some((draft) => draft.conflict))
const inputDisabled = computed(
    () => submitting.value || submissionPending.value || submitted.value || closed.value,
)
const activity = computed(() => {
    if (submitting.value) return '正在交卷…'
    if (loading.value) return '正在恢复答卷…'
    if (saving.value) return '正在保存…'
    return ''
})

useExamLoadingMessage(() => activity.value)

function count(entry: (typeof items.value)[number]) {
    return entry.targets.filter(({ node }) => local.value.has(entry.key + ':' + node.id)).length
}

const state = (entry: ExamEntry) => itemState(entry, local.value)
const isMarked = (entry: ExamEntry) => local.value.get(entry.key) === true

function copyQuestion(entry: ExamEntry) {
    if (!entry.node || !entry.targets.length) return
    void copy(questionMarkdown(entry.node))
}

async function select(item: (typeof items.value)[number] | undefined) {
    if (!item || current.value === item) return
    currentKey.value = item.key
    writeSession(key + ':item', item.key)
    await nextTick()
    questionRegion.value?.focus({ preventScroll: true })
    questionRegion.value?.scrollIntoView({ block: 'nearest' })
}

function persistDrafts() {
    storageOk.value = writeSession(
        key + ':drafts',
        drafts.value.size ? JSON.stringify([...drafts.value.values()]) : null,
    )
}

function showValue(id: string, value: ResponseValue | null) {
    if (value === null) local.value.delete(id)
    else local.value.set(id, value)
}

function sameValue(left: Draft['base'] | undefined, right: Draft['base'] | undefined) {
    return JSON.stringify(left) === JSON.stringify(right)
}

function restore(data: SelfTest) {
    saved.clear()
    local.value.clear()
    drafts.value.clear()
    for (const row of data.answers) {
        if (row.answer !== null) saved.set(answerKey(row), row.answer)
        showValue(answerKey(row), row.answer)
    }
    const markedItems = new Set(data.marked_item_ids)
    for (const item of data.items) {
        const marked = markedItems.has(item.id)
        saved.set(item.id, marked)
        showValue(item.id, marked)
    }
    const stored = readSession(key + ':drafts')
    if (stored) {
        const targets = new Set(
            examItems(data).flatMap((entry) => [
                entry.key,
                ...entry.targets.map(({ node }) => entry.key + ':' + node.id),
            ]),
        )
        for (const draft of JSON.parse(stored) as Draft[]) {
            const id = draftKey(draft.write)
            if (!targets.has(id)) continue
            const remote = saved.get(id) ?? null
            const desired = draftValue(draft.write)
            if (sameValue(remote, desired)) continue
            draft.conflict = !sameValue(remote, draft.base) && !sameValue(remote, draft.sent)
            drafts.value.set(id, draft)
            showValue(id, desired)
        }
    }
    snapshot.value = data
    persistDrafts()
    // Recovered edits are visible immediately but aren't sent without an explicit retry.
    if (drafts.value.size) saveError.value = '已恢复此标签页尚未确认的更改。请确认后保存。'
}

async function resume() {
    if (loading.value || closed.value) return
    loading.value = true
    loadError.value = ''
    loginRequired.value = false
    try {
        release = (await acquireExam(key)) ?? undefined
        if (!isCurrent()) return
        if (!release) {
            loadError.value = '此自测已在另一个标签页作答。请关闭该页面后重试。'
            return
        }
        const data = await readSelfTest(selfTestId)
        if (!isCurrent()) return
        if (data.submitted_at) {
            await router.replace(review)
            return
        }
        restore(data)
    } catch (cause) {
        if (!isCurrent()) return
        if (cause instanceof ApiError && cause.status === 409) {
            closed.value = true
            await router.replace(review)
        } else {
            loginRequired.value = cause instanceof ApiError && cause.status === 401
            loadError.value = '未能恢复答卷，请重试。'
        }
    } finally {
        loading.value = false
        if (!snapshot.value || !isCurrent()) {
            release?.()
            release = undefined
        }
    }
}

function setDraft(write: DraftWrite) {
    if (inputDisabled.value || conflicts.value || !isCurrent()) return
    const id = draftKey(write)
    const value = draftValue(write)
    const existing = drafts.value.get(id)
    if (sameValue(value, local.value.get(id) ?? null)) return
    showValue(id, value)
    drafts.value.delete(id)
    drafts.value.set(id, {
        write,
        base: existing?.base ?? saved.get(id) ?? null,
        ...(existing?.sent !== undefined ? { sent: existing.sent } : {}),
    })
    persistDrafts()
    if (!saveError.value) void flush()
}

async function drain() {
    saving.value = true
    saveError.value = ''
    try {
        while (drafts.value.size && isCurrent()) {
            const [id, draft] = drafts.value.entries().next().value!
            // Both endpoints replace the value, so retries are idempotent.
            const sent = draft.write
            const value = draftValue(sent)
            draft.sent = value
            persistDrafts()
            if ('marked' in sent) await saveSelfTestMark(selfTestId, sent)
            else await saveSelfTestAnswer(selfTestId, sent)
            savedAt.value = Date.now()
            writeSession(key + ':saved-at', String(savedAt.value))
            if (value === null) saved.delete(id)
            else saved.set(id, value)
            const latest = drafts.value.get(id)
            if (latest && sameValue(draftValue(latest.write), value)) {
                drafts.value.delete(id)
            } else if (latest) {
                drafts.value.set(id, { write: latest.write, base: value })
            }
            persistDrafts()
        }
    } catch (cause) {
        loginRequired.value = cause instanceof ApiError && cause.status === 401
        closed.value = cause instanceof ApiError && cause.status === 409
        saveError.value = closed.value
            ? '此答卷已提交，未保存的内容不会覆盖历史答卷。'
            : '保存未确认。你的更改仍保留在本页，请重试。'
    } finally {
        saving.value = false
    }
}

function flush() {
    if (saveTask) return saveTask
    if (closed.value || conflicts.value || !drafts.value.size) return Promise.resolve()
    saveTask = drain().finally(() => {
        saveTask = undefined
    })
    return saveTask
}

function resolveConflicts(useLocal: boolean) {
    for (const [id, draft] of drafts.value) {
        if (!draft.conflict) continue
        const remote = saved.get(id) ?? null
        if (useLocal) drafts.value.set(id, { write: draft.write, base: remote })
        else {
            drafts.value.delete(id)
            showValue(id, remote)
        }
    }
    persistDrafts()
    if (!drafts.value.size) saveError.value = ''
    void flush()
}

async function submit() {
    if (submitting.value || submitted.value || closed.value || conflicts.value) return
    confirmOpen.value = false
    submitting.value = true
    submitError.value = ''
    try {
        await flush()
        if (drafts.value.size || !isCurrent()) return
        submissionPending.value = true
        writeSession(key + ':submit', 'pending')
        const result = await submitSelfTest(selfTestId)
        submitted.value = true
        submissionPending.value = false
        writeSession(key + ':submit', null)
        if (isCurrent() && result.id === selfTestId) await router.replace(review)
    } catch (cause) {
        loginRequired.value = cause instanceof ApiError && cause.status === 401
        submitError.value = '交卷结果尚未确认。重试只会确认或提交当前这份答卷，不会创建新答卷。'
    } finally {
        submitting.value = false
        if (!isCurrent()) release?.()
    }
}

async function leave() {
    if (submitted.value || allowLeave || !isCurrent()) return true
    if (submitting.value) return false
    // Never silently drop a rejected or conflicting draft on ordinary navigation.
    if (drafts.value.size && !saveError.value) await flush()
    return !drafts.value.size
}

async function leaveWithDraft(destination: RouteLocationRaw = closed.value ? review : listLink) {
    allowLeave = true
    try {
        await router.push(destination)
    } finally {
        allowLeave = false
    }
}

function beforeUnload(event: BeforeUnloadEvent) {
    if (!drafts.value.size && !submitting.value) return
    event.preventDefault()
    event.returnValue = ''
}

onBeforeRouteLeave(leave)
onBeforeRouteUpdate(leave)
onMounted(() => {
    window.addEventListener('beforeunload', beforeUnload)
    if (!readSession(key + ':drafts')) void resume()
})
onBeforeUnmount(() => {
    active = false
    window.removeEventListener('beforeunload', beforeUnload)
    // A pending PUT may still settle after the session changes. Don't let another editor
    // take a snapshot until that request has settled.
    if (!loading.value && !submitting.value) {
        const unlock = release
        if (saveTask) void saveTask.finally(() => unlock?.())
        else unlock?.()
    }
})
</script>

<template>
    <exam-task-bar :back="listLink" :title="snapshot?.name">
        <n-space v-if="snapshot" align="center">
            <span
                v-if="!activity"
                role="status"
                :class="{ 'exam-badge': !saveError && !submissionPending }"
            >
                <n-icon
                    v-if="!saveError && !submissionPending"
                    :component="CloudDoneOutline"
                    :size="16"
                    aria-hidden="true"
                />
                {{
                    submitted
                        ? '已提交'
                        : submissionPending
                          ? '待确认交卷结果'
                          : saveError
                            ? '有更改尚未确认'
                            : '已保存'
                }}
                <n-time
                    v-if="savedAt && !saveError && !submissionPending && !submitted"
                    :time="savedAt"
                    format="HH:mm"
                />
            </span>
            <n-button v-if="submitted" type="primary" @click="router.replace(review)"
                >回顾答卷</n-button
            >
            <n-button
                v-else
                type="primary"
                :disabled="submitting || closed || conflicts"
                @click="submissionPending ? submit() : (confirmOpen = true)"
                >{{ submissionPending ? '重试交卷' : '交卷' }}</n-button
            >
        </n-space>
        <template v-if="!loading && total > 0" #progress>
            <n-progress
                type="line"
                :percentage="(answered / total) * 100"
                :height="2"
                :border-radius="0"
                :show-indicator="false"
                color="var(--archive-primary)"
                rail-color="transparent"
                aria-label="作答进度"
                :aria-valuetext="`已填写 ${answered} / ${total} 个作答项`"
            />
        </template>
    </exam-task-bar>
    <main class="archive-container workspace" :aria-busy="loading">
        <template v-if="!loading && !snapshot">
            <h1>自测作答</h1>
            <n-alert v-if="loadError" type="error">{{ loadError }}</n-alert>
            <router-link v-if="loginRequired" :to="accountLink">重新登录</router-link>
            <n-button v-else type="primary" @click="resume">{{
                loadError ? '重试恢复' : '继续这份答卷'
            }}</n-button>
        </template>

        <template v-else-if="!loading && snapshot">
            <n-alert v-if="saveError || submitError" type="error" class="exam-alert">
                {{ saveError || submitError }}
                <n-space v-if="conflicts" vertical>
                    <span>同一小问的服务器答案已变化。以下选择只影响发生冲突的答案。</span>
                    <n-space>
                        <n-button size="small" @click="resolveConflicts(false)"
                            >保留服务器答案</n-button
                        >
                        <n-button size="small" type="warning" @click="resolveConflicts(true)"
                            >用本页草稿覆盖冲突答案</n-button
                        >
                    </n-space>
                </n-space>
                <n-space v-else>
                    <n-button
                        v-if="loginRequired && (!drafts.size || storageOk)"
                        size="small"
                        @click="leaveWithDraft(accountLink)"
                        >重新登录</n-button
                    >
                    <n-button
                        v-if="saveError && !closed"
                        size="small"
                        :disabled="submitting"
                        @click="flush"
                        >重试保存</n-button
                    >
                </n-space>
                <n-button
                    v-if="drafts.size && storageOk && !submitting"
                    text
                    @click="leaveWithDraft()"
                >
                    {{ closed ? '回顾已交答卷' : '保留草稿并返回我的自测' }}
                </n-button>
            </n-alert>
            <n-alert v-if="!storageOk && drafts.size" type="warning" class="exam-alert"
                >浏览器无法暂存草稿，请在保存成功后再关闭或刷新。</n-alert
            >

            <div class="workspace-columns">
                <section
                    ref="questionRegion"
                    class="exam-question"
                    tabindex="-1"
                    aria-label="当前题目"
                >
                    <component
                        v-for="heading in inheritedHeadings"
                        :key="heading.depth"
                        :is="'h' + heading.depth"
                        >{{ heading.label }}</component
                    >
                    <markdown-content
                        v-if="instructions"
                        :text="instructions.renderSource"
                        paper-body
                    />
                    <div v-if="current" class="exam-question-actions">
                        <reading-icon-button
                            label="标记本题"
                            :icon="isMarked(current) ? 'bookmark' : 'bookmark-outline'"
                            :aria-pressed="isMarked(current)"
                            :disabled="inputDisabled || conflicts"
                            @click="setDraft({ item_id: current.key, marked: !isMarked(current) })"
                        />
                        <reading-icon-button
                            v-if="current.node && current.targets.length"
                            label="复制题目为 Markdown"
                            @click="copyQuestion(current)"
                        />
                    </div>
                    <paper-stem-card
                        v-if="current?.node && current.targets.length"
                        :key="current.key"
                    >
                        <question-content
                            :node="current.node"
                            :item="current.item"
                            :points="current.item.score"
                            :label="
                                /^\d+$/.test(current.label) ? current.label + '.' : current.label
                            "
                            mode="exam"
                        >
                            <template #atomic="{ node, label }">
                                <exam-answer-input
                                    v-if="
                                        current.targets.some((target) => target.node.id === node.id)
                                    "
                                    :node="node"
                                    :item="current.item"
                                    :label="
                                        node === current.node ? '作答' : '第 ' + label + ' 问作答'
                                    "
                                    :answer="local.get(current.key + ':' + node.id) ?? null"
                                    :disabled="inputDisabled || conflicts"
                                    @change="
                                        setDraft({
                                            item_id: current.key,
                                            question_node_id: node.id,
                                            answer: $event,
                                        })
                                    "
                                />
                            </template>
                        </question-content>
                    </paper-stem-card>
                    <paper-missing-card v-else-if="current" :label="current.label + '.'">
                        此题位暂无可作答题目，不计入未答统计。
                    </paper-missing-card>
                    <n-empty v-else description="没有收录题目，仍可交白卷" />
                    <div v-if="current" class="exam-navigation">
                        <n-button :disabled="index <= 0" @click="select(items[index - 1])"
                            >上一题</n-button
                        >
                        <span>第 {{ index + 1 }} 题，共 {{ items.length }} 题</span>
                        <n-button
                            :disabled="index >= items.length - 1"
                            @click="select(items[index + 1])"
                            >下一题</n-button
                        >
                    </div>
                </section>

                <aside class="workspace-outline">
                    <question-outline
                        :groups="outlineGroups"
                        :state="state"
                        :is-marked="isMarked"
                        :current="current?.key ?? ''"
                        :answered="answeredItems"
                        :total="totalItems"
                        @select="select"
                    />
                </aside>
            </div>
        </template>

        <n-modal
            v-model:show="confirmOpen"
            preset="dialog"
            title="确认交卷"
            positive-text="确认交卷"
            negative-text="继续作答"
            @positive-click="submit"
        >
            <p>{{
                total === 0
                    ? '本卷无可作答节点，可交白卷。'
                    : answered < total
                      ? `当前尚有 ${total - answered} 个可作答节点未填写，支持交白卷或部分作答。`
                      : '所有可作答节点均已填写完毕。'
            }}</p>
            <p>交卷后不可修改或撤回，提交后将进入已交答卷回顾。</p>
            <p v-if="drafts.size">交卷前将先保存未同步的作答和标记。</p>
        </n-modal>
    </main>
</template>

<style scoped>
.exam-alert {
    margin-bottom: 16px;
}
.exam-question-actions {
    display: flex;
    justify-content: flex-end;
    gap: 4px;
    margin-bottom: 8px;
}
.exam-navigation {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin-top: 16px;
    font-variant-numeric: tabular-nums;
}
.exam-question {
    scroll-margin-top: 96px;
}
.exam-question :deep(h1),
.exam-question :deep(h2) {
    border-bottom: 1px solid var(--archive-border);
    padding-bottom: 0.3em;
}
</style>
