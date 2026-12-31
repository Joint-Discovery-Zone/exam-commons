<script setup lang="ts">
import {
    NAlert,
    NButton,
    NCard,
    NForm,
    NFormItem,
    NInput,
    NList,
    NListItem,
    NModal,
    NSelect,
    NTag,
    NTime,
    useMessage,
} from 'naive-ui'
import { computed, ref, shallowRef, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'

import { ApiError } from 'exam-commons-api-client'
import type { QuestionRelation, QuestionRevision, RevisionContext } from 'exam-commons-api-client'

import { accountApi, readerApi } from '../../api/archive'
import { userId } from '../../api/auth'
import { questionParts, questionTitle } from '../../features/reading/paperPresentation'
import {
    loadContributors,
    verificationLabels,
    type Contributor,
    type RelationInput,
} from '../../features/reading/readingDetails'
import MarkdownContent from '../MarkdownContent.vue'
import ContributorLink from './ContributorLink.vue'

const props = defineProps<{ revision: QuestionRevision; relations: QuestionRelation[] }>()
const emit = defineEmits<{ saved: [] }>()
const route = useRoute()
const router = useRouter()
const message = useMessage()

const relationLabels: Record<RelationInput['type'], string> = {
    VARIANT: '变式题',
    SAME_METHOD: '同法题',
    DUPLICATE: '重复收录',
    EQUIVALENT: '等价题',
    GENERALIZATION: '推广',
    SPECIALIZATION: '特例',
    RELATED: '相关题',
}
const relationOptions = Object.entries(relationLabels).map(([value, label]) => ({ label, value }))
const uuid = /^[\da-f]{8}(?:-[\da-f]{4}){3}-[\da-f]{12}$/i

const authors = shallowRef(new Map<string, Contributor>())
const endpoints = shallowRef(new Map<string, QuestionRevision>())
const audits = shallowRef(new Map<string, string>())
const loading = ref(false)
watch(
    () => props.relations,
    async (relations, _, cleanup) => {
        let active = true
        cleanup(() => {
            active = false
        })
        loading.value = true
        const ids = [...new Set(relations.map(otherId))]
        const [contributors, related, statuses] = await Promise.all([
            loadContributors(relations.map((relation) => relation.created_by)),
            Promise.all(
                ids.map((id) =>
                    readerApi.get<QuestionRevision>('revisions/' + id).catch(() => undefined),
                ),
            ),
            Promise.all(
                relations.map(async (relation) => {
                    const details = await readerApi
                        .get<RevisionContext>('question-relations/' + relation.id + '/context')
                        .catch(() => undefined)
                    return [
                        relation.id,
                        details
                            ? (details.verification_status[relation.id]?.QUESTION_RELATION ??
                              'UNREVIEWED')
                            : 'UNAVAILABLE',
                    ] as const
                }),
            ),
        ])
        if (!active) return
        authors.value = contributors
        endpoints.value = new Map(
            related.flatMap((item) => (item?.question_id ? [[item.id, item]] : [])),
        )
        audits.value = new Map(statuses)
        loading.value = false
    },
    { immediate: true },
)

function otherId(relation: QuestionRelation) {
    return relation.source_question_revision_id === props.revision.id
        ? relation.target_question_revision_id
        : relation.source_question_revision_id
}
function granularity(revisionId: string, nodeId?: string | null) {
    if (!nodeId) return '整道题目'
    const revision =
        revisionId === props.revision.id ? props.revision : endpoints.value.get(revisionId)
    const part = revision && questionParts(revision.content).find((item) => item.node.id === nodeId)
    const kind = part?.node.content?.kind === 'ATOMIC' ? '原子节点' : '节点'
    return kind + ' ' + (part?.label || (part ? '（根节点）' : nodeId.slice(0, 8)))
}
function auditLabel(id: string) {
    const status = audits.value.get(id)
    if (!status) return '读取审核状态…'
    if (status === 'UNREVIEWED') return '暂无可见审核'
    if (status === 'UNAVAILABLE') return '审核状态暂不可读取'
    return status === 'VERIFIED' ? '审核通过' : (verificationLabels[status] ?? status)
}

const open = ref(false)
const sourceNode = ref<string | null>(null)
const targetNode = ref<string | null>(null)
const targetId = ref('')
const targetRevision = shallowRef<QuestionRevision>()
const type = ref<RelationInput['type']>('VARIANT')
const description = ref('')
const pendingTarget = ref(false)
const saving = ref(false)
const error = ref('')

function nodeOptions(revision: QuestionRevision) {
    return questionParts(revision.content)
        .filter((part) => part.node.content?.kind === 'ATOMIC')
        .map((part) => ({
            label: part.label ? '原子节点 ' + part.label : '原子节点（根节点）',
            value: part.node.id,
        }))
}
const sourceOptions = computed(() => nodeOptions(props.revision))
const targetOptions = computed(() =>
    targetRevision.value ? nodeOptions(targetRevision.value) : [],
)

function showForm() {
    if (!userId.value) {
        void router.push({ name: 'account', query: { redirect: route.fullPath } })
        return
    }
    open.value = true
}

function editTarget(value: string) {
    targetId.value = value
    targetRevision.value = undefined
    targetNode.value = null
    error.value = ''
}

async function checkTarget() {
    const id = targetId.value.trim()
    error.value = ''
    if (!uuid.test(id)) {
        error.value = '请输入完整的目标题目版本 UUID。'
        return
    }
    pendingTarget.value = true
    try {
        const candidate = await readerApi.get<QuestionRevision>('revisions/' + id)
        if (!candidate.question_id) throw new Error()
        targetRevision.value = candidate
    } catch {
        error.value = '该题目版本不存在、不可见或暂时无法读取。'
    } finally {
        pendingTarget.value = false
    }
}

async function save() {
    const target = targetRevision.value
    if (!target || saving.value) return
    if (target.id === props.revision.id && sourceNode.value === targetNode.value) {
        error.value = '请选择与来源不同的目标题目版本或节点。'
        return
    }
    error.value = ''
    saving.value = true
    try {
        const { response } = await accountApi.POST('/api/v1/question-relations', {
            body: {
                source_question_revision_id: props.revision.id,
                source_question_node_id: sourceNode.value,
                target_question_revision_id: target.id,
                target_question_node_id: targetNode.value,
                type: type.value,
                description: description.value.trim() || null,
            },
        })
        if (!response.ok) throw new ApiError(response.status, '')
        open.value = false
        message.success('已添加题目关联')
        emit('saved')
    } catch (cause) {
        const status = cause instanceof ApiError ? cause.status : 0
        error.value =
            status === 403 || status === 401
                ? '当前账户无权添加该关联。'
                : [400, 404, 422].includes(status)
                  ? '请重新核对两个可见版本和对应节点。'
                  : '暂时无法添加关联，表单内容已保留。'
    } finally {
        saving.value = false
    }
}
</script>

<template>
    <n-card class="relation-card" size="small" title="题目关联">
        <template #header-extra
            ><n-button size="small" @click="showForm">添加题目关联</n-button></template
        >
        <p class="muted count">{{ relations.length }} 条关联</p>
        <n-list v-if="relations.length" size="small">
            <n-list-item v-for="relation in relations" :key="relation.id">
                <div class="relation-tags">
                    <n-tag size="small" :bordered="false"
                        >{{ relation.type }} · {{ relationLabels[relation.type] }}</n-tag
                    >
                    <n-tag
                        size="small"
                        :bordered="false"
                        :type="audits.get(relation.id) === 'VERIFIED' ? 'success' : 'default'"
                        >{{ auditLabel(relation.id) }}</n-tag
                    >
                </div>
                <p class="muted"
                    >源：{{
                        granularity(
                            relation.source_question_revision_id,
                            relation.source_question_node_id,
                        )
                    }}
                    → 目标：{{
                        granularity(
                            relation.target_question_revision_id,
                            relation.target_question_node_id,
                        )
                    }}</p
                >
                <template
                    v-for="related in [endpoints.get(otherId(relation))]"
                    :key="otherId(relation)"
                >
                    <router-link
                        v-if="related"
                        :to="{
                            name: 'question',
                            params: { questionId: related.question_id },
                            query: { revision: related.id },
                        }"
                    >
                        {{ questionTitle(related.content) }} · v{{ related.version }}
                    </router-link>
                    <span v-else class="muted">{{
                        loading ? '加载关联题目…' : '关联版本暂不可读取'
                    }}</span>
                </template>
                <markdown-content v-if="relation.description" :text="relation.description" />
                <div class="muted credit">
                    <contributor-link :contributor="authors.get(relation.created_by)">
                        <template #fallback>
                            <span>{{ loading ? '加载署名…' : '署名不可用' }}</span>
                        </template>
                    </contributor-link>
                    <n-time :time="new Date(relation.created_at)" />
                </div>
            </n-list-item>
        </n-list>
        <p v-else class="muted">暂无可见关联</p>
    </n-card>

    <n-modal
        v-model:show="open"
        preset="card"
        title="添加题目关联"
        style="width: min(560px, 94vw)"
        :mask-closable="!saving && !pendingTarget"
        :close-on-esc="!saving && !pendingTarget"
        :closable="!saving && !pendingTarget"
    >
        <p class="muted">关联只记录两个固定版本的关系，不会合并题目或改动历史试卷的引用。</p>
        <n-form :disabled="saving" @submit.prevent="save">
            <n-form-item label="来源节点">
                <n-select
                    v-model:value="sourceNode"
                    :options="sourceOptions"
                    clearable
                    placeholder="整道题目"
                />
            </n-form-item>
            <n-form-item label="目标题目版本 ID">
                <div class="target-input">
                    <n-input
                        :value="targetId"
                        :disabled="pendingTarget"
                        placeholder="粘贴题目版本的完整 UUID"
                        @update:value="editTarget"
                        @keydown.enter.prevent="checkTarget"
                    />
                    <n-button
                        :loading="pendingTarget"
                        :disabled="!targetId.trim() || pendingTarget"
                        @click="checkTarget"
                        >读取版本</n-button
                    >
                </div>
            </n-form-item>
            <n-alert v-if="targetRevision" type="success" class="target-summary"
                >{{ questionTitle(targetRevision.content) }} · v{{
                    targetRevision.version
                }}</n-alert
            >
            <n-form-item v-if="targetRevision" label="目标节点">
                <n-select
                    v-model:value="targetNode"
                    :options="targetOptions"
                    clearable
                    placeholder="整道题目"
                />
            </n-form-item>
            <n-form-item label="关联类型">
                <n-select v-model:value="type" :options="relationOptions" />
            </n-form-item>
            <n-form-item label="关联说明（可选）">
                <n-input v-model:value="description" type="textarea" placeholder="支持 Markdown" />
            </n-form-item>
            <n-alert v-if="error" type="error" class="target-summary">{{ error }}</n-alert>
            <n-button
                type="primary"
                attr-type="submit"
                :loading="saving"
                :disabled="!targetRevision || saving || pendingTarget"
                >添加关联</n-button
            >
        </n-form>
    </n-modal>
</template>

<style scoped>
.relation-card {
    margin-top: 16px;
}
.relation-tags,
.target-input {
    display: flex;
    align-items: center;
    gap: 8px;
    justify-content: space-between;
    flex-wrap: wrap;
}
.target-input {
    width: 100%;
    flex-wrap: nowrap;
}
.target-summary {
    margin-bottom: 12px;
}
.muted {
    color: var(--archive-muted);
    font-size: 13px;
}
.count {
    margin-top: 0;
}
.credit {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 8px;
    margin-top: 6px;
    font-variant-numeric: tabular-nums;
}
a {
    color: var(--archive-primary);
    overflow-wrap: anywhere;
}
</style>
