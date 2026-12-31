import type {
    AtomicQuestion,
    PaperContent,
    PaperRevision,
    QuestionNode,
    QuestionRevision,
    SolutionContent,
    SolutionRevision,
} from 'exam-commons-api-client'
import { countBlanks, splitPaperBody } from 'exam-commons-markdown'

import { paperKindLabels } from '../reading/paperPresentation'

export type SubmissionMode =
    | 'paper-new'
    | 'paper-edit'
    | 'question-edit'
    | 'solution-new'
    | 'solution-edit'
export type SubmissionDraft =
    | {
          kind: 'papers'
          content: PaperContent
          newQuestions: NewQuestion[]
          changeSummary?: string
          publish: boolean
      }
    | { kind: 'questions'; content: QuestionNode; changeSummary?: string }
    | { kind: 'solutions'; content: SolutionContent; changeSummary?: string; publish: boolean }
type NewQuestion = { revision_id: string; content: QuestionNode }

export const submissionTitles: Record<SubmissionMode, string> = {
    'paper-new': '新建试卷',
    'paper-edit': '修订试卷',
    'question-edit': '修订题目',
    'solution-new': '新增解答',
    'solution-edit': '修订解答',
}

const paperTemplate: Omit<PaperContent, 'course_id'> & { course_id: string | null } = {
    name: '',
    course_id: null,
    kind: 'FINAL',
    duration: null,
    body: '',
    items: [],
    notes: null,
}
const solutionTemplate: SolutionContent = {
    title: null,
    answer: null,
    explanation: '',
    notes: null,
}

export function submissionTemplate(mode: 'paper-new' | 'solution-new', courseId?: string) {
    const content =
        mode === 'paper-new' ? { ...paperTemplate, course_id: courseId ?? null } : solutionTemplate
    return {
        content,
        change_summary: null,
        status: 'DRAFT',
        ...(mode === 'paper-new' ? { new_questions: [] } : {}),
    }
}

export function currentSubmission(revision: PaperRevision | QuestionRevision | SolutionRevision) {
    if ('question_id' in revision) return { content: revision.content, change_summary: null }
    const fields = 'paper_id' in revision ? paperTemplate : solutionTemplate
    const snapshot = revision as unknown as Record<string, unknown>
    return {
        content: Object.fromEntries(Object.keys(fields).map((key) => [key, snapshot[key]])),
        change_summary: null,
    }
}

type Check = (value: unknown, path: string) => void

function invalid(path: string, reason: string): never {
    throw new Error(`${path}：${reason}`)
}

function object(value: unknown, path: string): Record<string, unknown> {
    if (!value || typeof value !== 'object' || Array.isArray(value)) invalid(path, '应为对象')
    return value as Record<string, unknown>
}

function fields(value: unknown, path: string, shape: Record<string, Check>) {
    const row = object(value, path)
    for (const key of Object.keys(row)) {
        if (!Object.hasOwn(shape, key)) invalid(`${path}.${key}`, '不支持的字段')
    }
    for (const [key, check] of Object.entries(shape)) check(row[key], `${path}.${key}`)
    return row
}

const text: Check = (value, path) => {
    if (typeof value !== 'string') invalid(path, '应为字符串')
}
const requiredText: Check = (value, path) => {
    if (typeof value !== 'string' || !value.trim()) invalid(path, '不能为空')
}
const bool: Check = (value, path) => {
    if (typeof value !== 'boolean') invalid(path, '应为布尔值')
}
export function isUuid(value: unknown): value is string {
    return typeof value === 'string' && /^[\da-f]{8}(?:-[\da-f]{4}){3}-[\da-f]{12}$/i.test(value)
}
const uuid: Check = (value, path) => {
    if (!isUuid(value)) invalid(path, '应为 UUID')
}
const optional =
    (check: Check): Check =>
    (value, path) => {
        if (value != null) check(value, path)
    }
const defaulted =
    (check: Check): Check =>
    (value, path) => {
        if (value !== undefined) check(value, path)
    }
const NullableText = optional(text)
const list =
    (check: Check): Check =>
    (value, path) => {
        if (!Array.isArray(value)) invalid(path, '应为数组')
        value.forEach((entry, index) => check(entry, `${path}[${index}]`))
    }
const enumOf =
    (...values: string[]): Check =>
    (value, path) => {
        if (typeof value !== 'string' || !values.includes(value))
            invalid(path, `应为 ${values.join(' / ')}`)
    }
const integer =
    (min = 0, max = Number.MAX_SAFE_INTEGER): Check =>
    (value, path) => {
        if (typeof value !== 'number' || !Number.isSafeInteger(value) || value < min || value > max)
            invalid(path, `应为 ${min} 至 ${max} 的整数`)
    }
const paperKind = enumOf(...Object.keys(paperKindLabels))
const questionType = enumOf(
    'SINGLE_CHOICE',
    'TRUE_FALSE',
    'MULTIPLE_CHOICE',
    'FILL_BLANK',
    'SUBJECTIVE',
)
const uuidList = list(uuid)
const shape =
    (spec: Record<string, Check>): Check =>
    (value, path) => {
        fields(value, path, spec)
    }
const decimal: Check = (value, path) => {
    if (
        (typeof value !== 'string' && typeof value !== 'number') ||
        !/^\d+(?:\.\d{1,12})?$/.test(String(value)) ||
        Number(value) > 4294967295
    ) {
        invalid(path, '应为非负分值，最多 12 位小数')
    }
}

function checkQuestion(value: unknown, path: string) {
    const nodes = new Set<string>()
    const options = new Set<string>()
    function node(input: unknown, at: string) {
        const row = fields(input, at, { id: uuid, content: optional(object) })
        const id = String(row.id).toLowerCase()
        if (nodes.has(id)) invalid(at + '.id', '重复的题目节点 ID')
        nodes.add(id)
        if (row.content == null) return
        const wrapped = fields(row.content, at + '.content', {
            kind: enumOf('ATOMIC', 'COMPOSITE'),
            data: object,
        })
        const dataPath = at + '.content.data'
        if (wrapped.kind === 'COMPOSITE') {
            const data = fields(wrapped.data, dataPath, {
                stem: NullableText,
                notes: NullableText,
                subquestions: list(shape({ label: NullableText, node })),
            })
            const size = (data.subquestions as unknown[]).length
            if (!size)
                invalid(
                    dataPath + '.subquestions',
                    '复合题至少需要一个子题位置，缺失的子题也要保留位置',
                )
            return
        }
        const data = object(wrapped.data, dataPath)
        const choice = data.type === 'SINGLE_CHOICE' || data.type === 'MULTIPLE_CHOICE'
        const labels = new Set<string>()
        fields(data, dataPath, {
            type: questionType,
            stem: NullableText,
            notes: NullableText,
            tag_ids: defaulted(uuidList),
            ...(choice
                ? {
                      options: list((entry, entryPath) => {
                          const option = fields(entry, entryPath, {
                              id: uuid,
                              label: NullableText,
                              content: NullableText,
                          })
                          const optionId = String(option.id).toLowerCase()
                          if (options.has(optionId)) invalid(entryPath + '.id', '重复的选项 ID')
                          if (typeof option.label === 'string') {
                              if (labels.has(option.label))
                                  invalid(entryPath + '.label', '重复的选项标签')
                              labels.add(option.label)
                          }
                          options.add(optionId)
                      }),
                  }
                : {}),
        })
        const tags = (data.tag_ids as string[] | undefined) ?? []
        if (new Set(tags.map((tag) => tag.toLowerCase())).size !== tags.length)
            invalid(dataPath + '.tag_ids', '有重复的知识点')
    }
    node(value, path)
    if (object(value, path).content == null) invalid(path + '.content', '根题目不能为空')
}

function checkSolution(value: unknown, path: string, target: AtomicQuestion | undefined) {
    const content = fields(value, path, {
        title: NullableText,
        answer: optional(object),
        explanation: NullableText,
        notes: NullableText,
    })
    if (content.answer == null) {
        if (typeof content.explanation !== 'string' || !content.explanation.trim())
            invalid(path + '.explanation', '没有参考答案时，解析不能为空')
        return
    }
    const answerPath = path + '.answer'
    const answer = fields(content.answer, answerPath, { type: questionType, data: object })
    if (target && answer.type !== target.type) invalid(answerPath + '.type', '必须与目标题型相同')
    const dataPath = answerPath + '.data'
    const checkOption: Check = (id, at) => {
        uuid(id, at)
        if (
            target &&
            'options' in target &&
            !target.options.some((option) => option.id.toLowerCase() === String(id).toLowerCase())
        )
            invalid(at, '目标题目中没有该选项 ID')
    }
    if (answer.type === 'TRUE_FALSE') fields(answer.data, dataPath, { correct: bool })
    else if (answer.type === 'SINGLE_CHOICE')
        fields(answer.data, dataPath, { correct_option_id: checkOption })
    else if (answer.type === 'MULTIPLE_CHOICE') {
        const data = fields(answer.data, dataPath, { correct_option_ids: list(checkOption) })
        const ids = data.correct_option_ids as string[]
        if (!ids.length || new Set(ids.map((id) => id.toLowerCase())).size !== ids.length)
            invalid(dataPath + '.correct_option_ids', '请选择至少一个不重复的选项')
    } else if (answer.type === 'SUBJECTIVE')
        fields(answer.data, dataPath, { content: requiredText })
    else {
        const count = target ? countBlanks(target.stem ?? '') : undefined
        const seen = new Set<number>()
        fields(answer.data, dataPath, {
            blanks: list((entry, at) => {
                const blank = fields(entry, at, {
                    index: integer(1),
                    accepted_answers: list(requiredText),
                    notes: NullableText,
                })
                if (!(blank.accepted_answers as string[]).length)
                    invalid(at + '.accepted_answers', '至少填写一个可接受答案')
                const index = blank.index as number
                if (count !== undefined && index > count) invalid(at + '.index', '题干中没有该空位')
                if (seen.has(index)) invalid(at + '.index', '重复的空位编号')
                seen.add(index)
            }),
        })
    }
}

function checkPaper(value: unknown, path: string) {
    const item = shape({
        id: uuid,
        number: NullableText,
        question_revision_id: optional(uuid),
        score: optional(decimal),
        notes: NullableText,
        node_scores: defaulted(list(shape({ question_node_id: uuid, score: decimal }))),
        option_layouts: defaulted(
            list(
                shape({
                    question_node_id: uuid,
                    options: list(shape({ option_id: uuid, label: NullableText })),
                }),
            ),
        ),
    })
    const paper = fields(value, path, {
        name: requiredText,
        kind: paperKind,
        course_id: uuid,
        duration: optional(integer(1, 65535)),
        body: text,
        items: list(item),
        notes: NullableText,
    }) as unknown as PaperContent
    if (!paper.items.length) invalid(path + '.items', '至少填写一个题位，缺题也要保留题位')
    const ids = new Set(paper.items.map((item) => item.id.toLowerCase()))
    if (ids.size !== paper.items.length) invalid(path + '.items', '题位 ID 不可重复')
    for (const part of splitPaperBody(paper.body)) {
        if ('itemId' in part && !ids.delete(part.itemId))
            invalid(path + '.body', '引用了不存在或已嵌入的题位：' + part.itemId)
    }
    if (ids.size) invalid(path + '.body', '每个题位都须以独立段落嵌入正文')
}

export function validateSubmission(input: string, mode: SubmissionMode, target?: AtomicQuestion) {
    try {
        const parsed: unknown = JSON.parse(input)
        const isNew = mode === 'paper-new' || mode === 'solution-new'
        const row = fields(parsed, '$', {
            content: object,
            change_summary: NullableText,
            ...(isNew ? { status: defaulted(enumOf('DRAFT', 'PUBLISHED')) } : {}),
            ...(mode === 'paper-new'
                ? {
                      new_questions: defaulted(
                          list(shape({ revision_id: uuid, content: checkQuestion })),
                      ),
                  }
                : {}),
        })
        const common =
            typeof row.change_summary === 'string' ? { changeSummary: row.change_summary } : {}
        const publish = row.status === 'PUBLISHED'
        let draft: SubmissionDraft
        if (mode === 'question-edit') {
            checkQuestion(row.content, '$.content')
            draft = { kind: 'questions', content: row.content as QuestionNode, ...common }
        } else if (mode.startsWith('solution')) {
            checkSolution(row.content, '$.content', target)
            draft = {
                kind: 'solutions',
                content: row.content as SolutionContent,
                publish,
                ...common,
            }
        } else {
            checkPaper(row.content, '$.content')
            const content = row.content as PaperContent
            const newQuestions = (row.new_questions as NewQuestion[] | undefined) ?? []
            const used = new Set(
                content.items.map((item) => item.question_revision_id?.toLowerCase()),
            )
            const imported = new Set<string>()
            newQuestions.forEach((question, index) => {
                const id = question.revision_id.toLowerCase()
                const path = `$.new_questions[${index}].revision_id`
                if (imported.has(id)) invalid(path, '重复的新题版本 ID')
                if (!used.has(id)) invalid(path, '必须被至少一个题位引用')
                imported.add(id)
            })
            draft = { kind: 'papers', content, newQuestions, publish, ...common }
        }
        return { draft, keys: Object.keys(row), error: '' }
    } catch (error) {
        return {
            draft: undefined,
            keys: [],
            error:
                error instanceof SyntaxError
                    ? '$：JSON 语法错误 · ' + error.message
                    : error instanceof Error
                      ? error.message
                      : '$：无法校验 JSON',
        }
    }
}
