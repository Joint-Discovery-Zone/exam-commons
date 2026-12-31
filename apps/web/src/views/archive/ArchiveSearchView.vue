<script setup lang="ts">
import { SearchOutline } from '@vicons/ionicons5'
import {
    NAlert,
    NButton,
    NCascader,
    NEmpty,
    NForm,
    NFormItem,
    NGradientText,
    NIcon,
    NInput,
    NList,
    NListItem,
    NPopconfirm,
    NSelect,
    NSkeleton,
    NTag,
    useMessage,
} from 'naive-ui'
import { computed, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import type { LocationQueryRaw } from 'vue-router'

import type {
    ArchiveRecord,
    Course,
    DataRecord,
    Department,
    Institution,
    PaperRevision,
    PublicationStatus,
    QuestionNode,
    QuestionRevision,
    QuestionType,
} from 'exam-commons-api-client'

import {
    loadCourses,
    loadDepartments,
    loadInstitutions,
    loadTags,
    readerApi,
} from '../../api/archive'
import { searchAssignments } from '../../api/assignments'
import type { AssignmentSummary } from '../../api/assignments'
import { userId } from '../../api/auth'
import { ownProfile } from '../../api/ownProfile'
import { deleteSelfTest, listSelfTests, type SelfTestSummary } from '../../api/selfTests'
import AppPagination from '../../components/AppPagination.vue'
import ArchiveListItem from '../../components/ArchiveListItem.vue'
import MarkdownContent from '../../components/MarkdownContent.vue'
import { pageSizes } from '../../components/pagination'
import PublicationTag from '../../components/PublicationTag.vue'
import { coursePeriod, termLabels } from '../../features/course'
import { paperKindLabels } from '../../features/reading/paperPresentation'
import AccessResultView from '../system/AccessResultView.vue'

const props = defineProps<{ archiveType: 'papers' | 'questions' | 'assignments' | 'self-tests' }>()
const archiveRoutes = {
    papers: 'archive',
    questions: 'question-archive',
    assignments: 'assignment-archive',
    'self-tests': 'my-self-tests',
}
const isPaperArchive = computed(() => props.archiveType === 'papers')
const isAssignment = computed(() => props.archiveType === 'assignments')
const isSelfTest = computed(() => props.archiveType === 'self-tests')
const hasCourses = computed(() => props.archiveType !== 'questions')
const archiveLabel = computed(() =>
    isSelfTest.value
        ? '自测'
        : isAssignment.value
          ? '作业'
          : isPaperArchive.value
            ? '试卷'
            : '题目',
)

type StemPreview = { text: string; blanks: boolean }

type SearchRow = {
    id: string
    title: string
    status?: PublicationStatus
    paper?: PaperRevision
    assignment?: AssignmentSummary
    selfTest?: SelfTestSummary
    stem?: StemPreview | undefined
    questionType?: QuestionType | 'composite'
}

const defaultPageSize = 10
const questionTypes: Record<QuestionType | 'composite', string> = {
    SINGLE_CHOICE: '单选题',
    TRUE_FALSE: '判断题',
    MULTIPLE_CHOICE: '多选题',
    FILL_BLANK: '填空题',
    SUBJECTIVE: '主观题',
    composite: '复合题',
}
const kindOptions = Object.entries(paperKindLabels).map(([value, label]) => ({ value, label }))
const visibilityOptions = computed(() => [
    { value: 'PUBLISHED', label: '已发布' },
    ...(userId.value ? [{ value: 'DRAFT', label: '草稿' }] : []),
    ...(ownProfile.value?.role === 'ADMIN' ? [{ value: 'WITHDRAWN', label: '已撤回' }] : []),
])

const route = useRoute()
const router = useRouter()
const message = useMessage()

function valueOf(key: string) {
    const value = route.query[key]
    return typeof value === 'string' ? value : ''
}

const keyword = ref('')
const institution = computed(() => valueOf('institution_id') || null)
const department = computed(() => valueOf('department_id') || null)
const course = computed(() => valueOf('course_id') || null)
const submitted = computed(() => {
    const value = valueOf('submitted')
    return value === 'true' || value === 'false' ? value : null
})
const periods = computed(() => [
    ...new Set(
        valueOf('periods')
            .split(',')
            .filter((value) => /^[1-9]\d{3}-(Spring|Fall)$/.test(value)),
    ),
])
const kinds = computed(() => {
    const selected = valueOf('paper_kinds').split(',')
    return kindOptions
        .filter((option) => selected.includes(option.value))
        .map((option) => option.value)
})
const visibility = computed(() => {
    const selected = valueOf('publication_statuses').split(',')
    const allowed = visibilityOptions.value
        .filter((option) => selected.includes(option.value))
        .map((option) => option.value)
    return allowed.length ? allowed : ['PUBLISHED']
})
const mine = computed(() => Boolean(userId.value && valueOf('mine') === 'true'))
const tag = computed(() => valueOf('tag_id') || null)
const pageSize = computed(() => {
    const size = Number(valueOf('limit'))
    return pageSizes.includes(size) ? size : defaultPageSize
})
const offset = computed(() => {
    const value = Number(valueOf('offset'))
    return Number.isSafeInteger(value) && value > 0 && value % pageSize.value === 0 ? value : 0
})

watch(
    () => [route.query, props.archiveType] as const,
    () => {
        keyword.value = valueOf('q')
    },
    { immediate: true },
)

function navigate(query: LocationQueryRaw) {
    void router.push({
        name: archiveRoutes[props.archiveType],
        query,
    })
}

function submitSearch() {
    navigate({ ...route.query, q: keyword.value.trim() || undefined, offset: undefined })
}

function resetKeyword() {
    keyword.value = ''
    submitSearch()
}

function updateFilter(
    key: 'periods' | 'paper_kinds' | 'tag_id' | 'publication_statuses' | 'mine' | 'submitted',
    value: string | number | null,
) {
    navigate({
        ...route.query,
        q: keyword.value.trim() || undefined,
        [key]: value ?? undefined,
        offset: undefined,
    })
}

function updateCourseFilter(value: string | number | null, optionPath: unknown[] | null) {
    const depth = isSelfTest.value ? optionPath?.length : 3
    navigate({
        ...route.query,
        q: keyword.value.trim() || undefined,
        institution_id: depth === 1 ? value : undefined,
        department_id: depth === 2 ? value : undefined,
        course_id: depth === 3 ? value : undefined,
        offset: undefined,
    })
}

function updateMultiFilter(
    key: 'periods' | 'paper_kinds' | 'publication_statuses',
    values: (string | number)[],
) {
    updateFilter(key, values.join(',') || null)
}

function resetSearch() {
    keyword.value = ''
    navigate({ limit: pageSize.value === defaultPageSize ? undefined : pageSize.value })
}

const institutions = ref<Institution[]>([])
const departments = ref<Department[]>([])
const courses = ref<Course[]>([])
const tags = ref<(DataRecord & { name: string })[]>([])
const catalogLoading = ref(false)
const tagLoading = ref(false)
const catalogError = ref(false)
const tagError = ref(false)
let catalogLoaded = false
let tagsLoaded = false

async function refreshCatalog() {
    if (catalogLoading.value) return
    catalogError.value = false
    catalogLoading.value = true
    const [schools, units, subjects] = await Promise.allSettled([
        loadInstitutions(),
        loadDepartments(),
        loadCourses(),
    ])
    if (schools.status === 'fulfilled') institutions.value = schools.value
    if (units.status === 'fulfilled') departments.value = units.value
    if (subjects.status === 'fulfilled') courses.value = subjects.value
    catalogError.value =
        schools.status === 'rejected' ||
        units.status === 'rejected' ||
        subjects.status === 'rejected'
    catalogLoaded = !catalogError.value
    catalogLoading.value = false
}

async function refreshTags() {
    if (tagLoading.value) return
    tagError.value = false
    tagLoading.value = true
    try {
        tags.value = await loadTags()
        tagsLoaded = true
    } catch {
        tagError.value = true
    } finally {
        tagLoading.value = false
    }
}

watch(
    hasCourses,
    (papers) => {
        if (papers && !catalogLoaded) void refreshCatalog()
        if (!papers && !tagsLoaded) void refreshTags()
    },
    { immediate: true },
)

const periodOptions = computed(() => {
    const years = new Map<number, Set<string>>()
    for (const { year, term } of courses.value) {
        if (year == null || !term) continue
        if (!years.has(year)) years.set(year, new Set())
        years.get(year)?.add(term)
    }
    return [...years]
        .sort(([a], [b]) => b - a)
        .map(([year, terms]) => ({
            value: String(year),
            label: `${year} 学年`,
            children: Object.entries(termLabels)
                .filter(([term]) => terms.has(term))
                .map(([term, label]) => ({ value: `${year}-${term}`, label })),
        }))
})
const courseOptions = computed(() => {
    const schools = new Map(institutions.value.map(({ id, name }) => [id, name]))
    const units = new Map(
        departments.value.map(({ id, name, institution_id }) => [id, { name, institution_id }]),
    )
    const coursesByDepartment = new Map<string, Map<string, string>>()
    for (const offering of courses.value) {
        schools.set(
            offering.institution_id,
            schools.get(offering.institution_id) ?? offering.institution_name,
        )
        // Use the course's affiliation if independent catalog requests saw different revisions.
        units.set(offering.department_id, {
            name: offering.department_name,
            institution_id: offering.institution_id,
        })
        const options = coursesByDepartment.get(offering.department_id) ?? new Map<string, string>()
        // Keep links to a specific offering selected even when only one option is shown.
        if (!options.has(offering.name) || offering.id === course.value) {
            options.set(offering.name, offering.id)
        }
        coursesByDepartment.set(offering.department_id, options)
    }
    return [...schools].map(([value, label]) => {
        const children = [...units]
            .filter(([, unit]) => unit.institution_id === value)
            .map(([id, unit]) => {
                const children = Array.from(
                    coursesByDepartment.get(id) ?? [],
                    ([label, value]) => ({
                        value,
                        label,
                    }),
                )
                return {
                    value: id,
                    label: unit.name,
                    children,
                    disabled: !isSelfTest.value && children.length === 0,
                }
            })
        return {
            value,
            label,
            children,
            disabled: !isSelfTest.value && children.every((unit) => unit.disabled),
        }
    })
})
const courseById = computed(() => new Map(courses.value.map((item) => [item.id, item])))
const tagOptions = computed(() => tags.value.map(({ id, name }) => ({ value: id, label: name })))

function documentDetails(document: PaperRevision | AssignmentSummary | SelfTestSummary) {
    const subject = document.course_id ? courseById.value.get(document.course_id) : undefined
    const courseName = subject?.code ? `${subject.name}（${subject.code}）` : subject?.name
    return [
        subject?.institution_name,
        subject?.department_name,
        courseName,
        subject && coursePeriod(subject),
        'kind' in document && paperKindLabels[document.kind],
    ]
        .filter(Boolean)
        .join(' · ')
}

function questionStem(node: QuestionNode): StemPreview | undefined {
    const content = node.content
    if (!content) return
    const text = content.data.stem
    if (text?.trim())
        return { text, blanks: content.kind === 'ATOMIC' && content.data.type === 'FILL_BLANK' }
    if (content.kind === 'COMPOSITE') {
        for (const child of content.data.subquestions) {
            const stem = questionStem(child.node)
            if (stem) return stem
        }
    }
}

function questionRow(record: ArchiveRecord<QuestionRevision>): SearchRow {
    const node = record.current_revision.content
    const content = node.content
    return {
        id: record.id,
        title: '暂无可展示题干',
        stem: questionStem(node),
        status: record.status,
        ...(content && {
            questionType: content.kind === 'ATOMIC' ? content.data.type : 'composite',
        }),
    }
}

const rows = ref<SearchRow[]>([])
const totalCount = ref(0)
const currentPage = computed(() => offset.value / pageSize.value + 1)
const loading = ref(true)
const failed = ref(false)
const retry = ref(0)
const deleting = ref('')

function scoreTone(rate: number | null) {
    if (rate === null) return 'info'
    const percent = Number(rate.toFixed(2))
    if (percent >= 85) return 'success'
    if (percent >= 60) return 'warning'
    return 'error'
}

function scoreLabel({ earned, total, rate }: NonNullable<SelfTestSummary['score_summary']>) {
    const percent = rate === null ? '' : `${Number(rate.toFixed(2))}%`
    if (earned === null || total === null) return percent
    const points = `${Number(earned.toFixed(3))} / ${Number(total.toFixed(3))} 分`
    return percent ? `${points}（${percent}）` : points
}

async function removeSelfTest(id: string) {
    if (deleting.value) return
    const owner = userId.value
    deleting.value = id
    try {
        await deleteSelfTest(id)
        if (owner === userId.value && isSelfTest.value) retry.value++
    } catch {
        if (owner === userId.value && isSelfTest.value) message.error('删除自测失败，请重试。')
    } finally {
        deleting.value = ''
    }
}

const hasFilters = computed(() =>
    Boolean(
        valueOf('q') ||
        (isSelfTest.value
            ? institution.value ||
              department.value ||
              course.value ||
              periods.value.length ||
              submitted.value
            : isAssignment.value
              ? mine.value || course.value || periods.value.length
              : visibility.value.join(',') !== 'PUBLISHED' ||
                (isPaperArchive.value
                    ? course.value || kinds.value.length || periods.value.length
                    : tag.value)),
    ),
)
const filterOptionsFailed = computed(() => (hasCourses.value ? catalogError.value : tagError.value))

watch(
    () =>
        [
            props.archiveType,
            mine.value,
            valueOf('q'),
            course.value,
            kinds.value.join(','),
            tag.value,
            offset.value,
            pageSize.value,
            visibility.value.join(','),
            periods.value.join(','),
            userId.value,
            isSelfTest.value ? institution.value : null,
            isSelfTest.value ? department.value : null,
            isSelfTest.value ? submitted.value : null,
            retry.value,
        ] as const,
    async (
        [
            type,
            own,
            q,
            courseId,
            paperKinds,
            tagId,
            pageOffset,
            limit,
            statuses,
            selectedPeriods,
            user,
            institutionId,
            departmentId,
            submission,
        ],
        _,
        onCleanup,
    ) => {
        let current = true
        onCleanup(() => {
            current = false
        })
        loading.value = true
        failed.value = false
        rows.value = []
        if (type === 'self-tests' && !user) return
        const params = {
            q: q || undefined,
            limit,
            offset: pageOffset,
            publication_statuses: statuses,
        }
        const courseFilters = {
            course_id: courseId ?? undefined,
            periods: selectedPeriods || undefined,
        }
        try {
            let count: number
            if (type === 'self-tests') {
                const page = await listSelfTests({
                    limit,
                    offset: pageOffset,
                    ...(q && { q }),
                    ...(courseId && { course_id: courseId }),
                    ...(selectedPeriods && { periods: selectedPeriods }),
                    ...(institutionId && { institution_id: institutionId }),
                    ...(departmentId && { department_id: departmentId }),
                    ...(submission !== null && { submitted: submission === 'true' }),
                })
                if (!current) return
                rows.value = page.items.map((selfTest) => ({
                    id: selfTest.id,
                    title: selfTest.name,
                    selfTest,
                }))
                count = page.total_count
            } else if (type === 'assignments') {
                const matches = await searchAssignments(q, own, courseFilters, () => current)
                if (!current) return
                rows.value = matches.slice(pageOffset, pageOffset + limit).map((assignment) => ({
                    id: assignment.id,
                    title: assignment.name,
                    status: assignment.is_public ? 'PUBLISHED' : 'DRAFT',
                    assignment,
                }))
                count = matches.length
            } else if (type === 'papers') {
                const page = await readerApi.list<ArchiveRecord<PaperRevision>>('papers', {
                    ...params,
                    ...courseFilters,
                    paper_kinds: paperKinds || undefined,
                    include_history: courseId ? true : undefined,
                })
                if (!current) return
                rows.value = page.items.map((record) => ({
                    id: record.id,
                    title: record.current_revision.name,
                    status: record.status,
                    paper: record.current_revision,
                }))
                count = page.total_count
            } else {
                const page = await readerApi.list<ArchiveRecord<QuestionRevision>>('questions', {
                    ...params,
                    tag_id: tagId ?? undefined,
                })
                if (!current) return
                rows.value = page.items.map(questionRow)
                count = page.total_count
            }
            totalCount.value = count
            const lastOffset = Math.max(0, Math.ceil(count / limit) - 1) * limit
            if (pageOffset > lastOffset) {
                await router.replace({ query: { ...route.query, offset: lastOffset || undefined } })
            }
        } catch {
            if (current) failed.value = true
        } finally {
            if (current) loading.value = false
        }
    },
    { immediate: true },
)

function changePage(page: number) {
    navigate({ ...route.query, offset: (page - 1) * pageSize.value || undefined })
}

function changePageSize(size: number) {
    navigate({
        ...route.query,
        limit: size === defaultPageSize ? undefined : size,
        offset: undefined,
    })
}
</script>

<template>
    <access-result-view v-if="isSelfTest && !userId" kind="login-required" />
    <div v-else class="archive-search">
        <header class="search-heading">
            <h1>{{ isSelfTest ? '我的自测' : `${archiveLabel}档案` }}</h1>
            <p v-if="isPaperArchive">社区维护的高校历史试卷，非校方官方系统。</p>
        </header>

        <section class="filter-panel" aria-labelledby="filter-heading">
            <h2 id="filter-heading">检索条件</h2>
            <n-form
                class="search-form"
                :class="{
                    'search-form--questions': !hasCourses,
                    'search-form--papers': isPaperArchive,
                }"
                @submit.prevent="submitSearch"
            >
                <n-form-item
                    :label="hasCourses ? `关键词 / ${archiveLabel}名称` : '题干关键词'"
                    :show-feedback="false"
                >
                    <n-input
                        v-model:value="keyword"
                        :placeholder="
                            hasCourses
                                ? isAssignment || isSelfTest
                                    ? `${archiveLabel}名称…`
                                    : '试卷名或课程名…'
                                : '输入题干关键词…'
                        "
                        clearable
                        :input-props="{
                            'aria-label': hasCourses ? `关键词或${archiveLabel}名称` : '题干关键词',
                        }"
                        @clear="resetKeyword"
                    >
                        <template #prefix>
                            <n-icon :component="SearchOutline" :size="16" aria-hidden="true" />
                        </template>
                    </n-input>
                </n-form-item>
                <template v-if="hasCourses">
                    <n-form-item label="学校 / 院系 / 课程" :show-feedback="false">
                        <n-cascader
                            :value="course ?? department ?? institution"
                            :options="courseOptions"
                            :loading="catalogLoading"
                            placeholder="选择学校、院系和课程"
                            role="group"
                            aria-label="学校、院系与课程"
                            expand-trigger="click"
                            :check-strategy="isSelfTest ? 'all' : 'child'"
                            filterable
                            clearable
                            @update:value="(value, _, path) => updateCourseFilter(value, path)"
                        />
                    </n-form-item>
                    <n-form-item label="开课学期" :show-feedback="false">
                        <n-cascader
                            :value="periods"
                            :options="periodOptions"
                            :loading="catalogLoading"
                            placeholder="全部学期"
                            aria-label="开课学期"
                            multiple
                            cascade
                            clearable
                            show-path
                            check-strategy="child"
                            max-tag-count="responsive"
                            @update:value="updateMultiFilter('periods', $event)"
                        />
                    </n-form-item>
                </template>
                <n-form-item v-if="isSelfTest" label="交卷状态" :show-feedback="false">
                    <n-select
                        :value="submitted"
                        :options="[
                            { value: 'true', label: '已交卷' },
                            { value: 'false', label: '未交卷' },
                        ]"
                        placeholder="全部状态"
                        aria-label="交卷状态"
                        clearable
                        @update:value="updateFilter('submitted', $event)"
                    />
                </n-form-item>
                <n-form-item v-else-if="isAssignment && userId" label="范围" :show-feedback="false">
                    <n-select
                        :value="mine ? 'true' : 'false'"
                        :options="[
                            { value: 'false', label: '公开作业' },
                            { value: 'true', label: '我的作业' },
                        ]"
                        aria-label="范围"
                        @update:value="updateFilter('mine', $event === 'true' ? 'true' : null)"
                    />
                </n-form-item>
                <n-form-item v-else-if="!isAssignment" label="可见性" :show-feedback="false">
                    <n-select
                        :value="visibility"
                        :options="visibilityOptions"
                        aria-label="可见性"
                        multiple
                        clearable
                        @update:value="updateMultiFilter('publication_statuses', $event)"
                    />
                </n-form-item>
                <n-form-item v-if="isPaperArchive" label="试卷类别" :show-feedback="false">
                    <n-select
                        :value="kinds"
                        :options="kindOptions"
                        placeholder="全部类别"
                        aria-label="试卷类别"
                        multiple
                        clearable
                        @update:value="updateMultiFilter('paper_kinds', $event)"
                    />
                </n-form-item>
                <n-form-item v-else-if="!hasCourses" label="知识点" :show-feedback="false">
                    <n-select
                        :value="tag"
                        :options="tagOptions"
                        :loading="tagLoading"
                        placeholder="全部知识点"
                        aria-label="知识点"
                        filterable
                        clearable
                        @update:value="updateFilter('tag_id', $event)"
                    />
                </n-form-item>
                <div class="filter-actions">
                    <n-button type="primary" attr-type="submit">检索</n-button>
                    <n-button @click="resetSearch">重置</n-button>
                </div>
            </n-form>
            <p
                v-if="hasCourses && !isSelfTest && (institution || department) && !course"
                class="filter-hint"
                >学校和院系用于缩小课程选项。选择具体课程后，才按课程筛选{{ archiveLabel }}。</p
            >
            <n-alert v-if="filterOptionsFailed" type="warning" :show-icon="false">
                筛选选项暂不可用，仍可使用关键词检索。
                <n-button text type="primary" @click="hasCourses ? refreshCatalog() : refreshTags()"
                    >重试加载选项</n-button
                >
            </n-alert>
        </section>

        <section aria-label="检索结果" :aria-busy="loading">
            <div class="result-panel" aria-live="polite">
                <n-list
                    v-if="loading"
                    bordered
                    class="result-list"
                    :aria-label="`正在加载${isSelfTest ? '自测' : '档案'}`"
                >
                    <n-list-item v-for="n in 3" :key="n">
                        <n-skeleton text :width="n === 2 ? '50%' : '62%'" />
                        <n-skeleton text width="40%" />
                    </n-list-item>
                </n-list>
                <n-alert
                    v-else-if="failed"
                    type="error"
                    :title="`${isSelfTest ? '自测' : '档案'}暂时无法加载`"
                >
                    <div class="result-error">
                        <span>检索条件已保留。请稍后重试。</span>
                        <n-button size="small" @click="retry++">重试检索</n-button>
                    </div>
                </n-alert>
                <n-empty
                    v-else-if="!rows.length"
                    class="empty-results"
                    :description="
                        hasFilters
                            ? `没有找到匹配的${isSelfTest ? '自测' : '档案'}`
                            : isSelfTest
                              ? '还没有自测'
                              : `暂无可见${archiveLabel}`
                    "
                >
                    <template v-if="hasFilters || isSelfTest" #extra>
                        <n-button v-if="hasFilters" size="small" @click="resetSearch"
                            >清空筛选</n-button
                        >
                        <router-link v-else :to="{ name: 'archive' }">从试卷创建自测</router-link>
                    </template>
                </n-empty>
                <n-list v-else bordered hoverable>
                    <archive-list-item
                        v-for="row in rows"
                        :key="row.id"
                        :title="row.title"
                        :to="
                            row.selfTest
                                ? {
                                      name: row.selfTest.submitted_at
                                          ? 'self-test-review'
                                          : 'self-test',
                                      params: { selfTestId: row.id },
                                  }
                                : row.assignment
                                  ? { name: 'assignment', params: { assignmentId: row.id } }
                                  : row.paper
                                    ? { name: 'paper', params: { paperId: row.id } }
                                    : { name: 'question', params: { questionId: row.id } }
                        "
                    >
                        <template v-if="row.stem" #title>
                            <markdown-content
                                :text="row.stem.text"
                                :blanks="row.stem.blanks"
                                preview
                                class="stem-preview"
                                role="heading"
                                aria-level="3"
                            />
                        </template>
                        <template #tags>
                            <n-tag v-if="row.selfTest" size="small">{{
                                row.selfTest.submitted_at ? '已交卷' : '未交卷'
                            }}</n-tag>
                            <n-tag v-else-if="row.assignment" size="small">{{
                                row.assignment.is_public ? '公开' : '仅自己可见'
                            }}</n-tag>
                            <publication-tag v-else-if="row.status" :status="row.status" />
                            <n-tag v-if="row.questionType" size="small" :bordered="false">{{
                                questionTypes[row.questionType]
                            }}</n-tag>
                        </template>
                        <template v-if="row.paper ?? row.assignment ?? row.selfTest" #meta>{{
                            documentDetails((row.paper ?? row.assignment ?? row.selfTest)!)
                        }}</template>
                        <template v-if="row.selfTest" #secondary>
                            <div class="self-test-actions">
                                <n-gradient-text
                                    v-if="row.selfTest.score_summary"
                                    class="self-test-score"
                                    :type="scoreTone(row.selfTest.score_summary.rate)"
                                >
                                    {{ scoreLabel(row.selfTest.score_summary) }}
                                </n-gradient-text>
                                <n-popconfirm
                                    positive-text="确认删除"
                                    @positive-click="removeSelfTest(row.id)"
                                >
                                    <template #trigger>
                                        <n-button
                                            size="small"
                                            secondary
                                            type="error"
                                            :disabled="!!deleting"
                                            :loading="deleting === row.id"
                                            >删除自测</n-button
                                        >
                                    </template>
                                    答案和批改结果将一并永久删除。
                                </n-popconfirm>
                            </div>
                        </template>
                    </archive-list-item>
                </n-list>
                <app-pagination
                    v-if="!loading && !failed"
                    aria-label="结果分页"
                    :item-count="totalCount"
                    count-unit="条结果"
                    :page="currentPage"
                    :page-size="pageSize"
                    :page-slot="5"
                    @update:page="changePage"
                    @update:page-size="changePageSize"
                />
            </div>
        </section>
    </div>
</template>

<style scoped>
.archive-search {
    display: grid;
    gap: 24px;
    padding-block: 32px;
}
.search-heading {
    padding-bottom: 16px;
    border-bottom: 1px solid var(--archive-border);
}
.search-heading h1 {
    margin: 0;
    font: 600 28px/36px var(--archive-title-font);
    letter-spacing: -0.3px;
}
.search-heading p {
    margin: 4px 0 0;
    color: var(--archive-muted);
    font-size: 14px;
    line-height: 22px;
}
.search-heading > a {
    flex-shrink: 0;
}
.filter-panel {
    display: grid;
    gap: 12px;
    padding: 16px;
    border: 1px solid var(--archive-border);
    border-radius: 6px;
    background: var(--archive-surface);
}
.filter-panel h2 {
    margin: 0;
    font-size: 13px;
    line-height: 18px;
    font-weight: 600;
}
.filter-hint {
    margin: 0;
    color: var(--archive-muted);
    font-size: 13px;
}
.search-form {
    display: grid;
    grid-template-columns: minmax(0, 1.55fr) minmax(0, 1.55fr) repeat(2, minmax(0, 1fr)) auto;
    align-items: end;
    gap: 12px;
}
.search-form--papers {
    grid-template-columns: repeat(3, minmax(0, 1fr));
}
.search-form--questions {
    grid-template-columns: minmax(0, 1fr) repeat(2, minmax(0, 220px)) auto;
}
.filter-actions {
    display: flex;
    gap: 8px;
}
.result-panel {
    display: grid;
    gap: 16px;
}
.result-list,
.empty-results {
    background: var(--archive-surface);
}
.empty-results {
    padding: 40px 24px;
    border: 1px solid var(--archive-border);
    border-radius: 6px;
}
.stem-preview {
    min-width: 0;
    max-block-size: 6em;
    overflow: hidden;
    font-size: 16px;
    font-weight: 600;
}
.stem-preview :deep(img) {
    max-height: 4em;
}
.stem-preview :deep(.katex-display),
.stem-preview :deep(pre),
.stem-preview :deep(table) {
    overflow: hidden;
}
.result-error {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 12px;
}
.self-test-actions {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    flex-wrap: wrap;
    gap: 8px 12px;
}
.self-test-score {
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
}
@media (max-width: 830px) {
    .search-form {
        grid-template-columns: repeat(2, minmax(0, 1fr));
    }
    .search-form > :first-child,
    .search-form--papers .filter-actions {
        grid-column: 1 / -1;
    }
}
@media (max-width: 540px) {
    .self-test-actions {
        flex-direction: column;
        align-items: flex-end;
    }
}
</style>
