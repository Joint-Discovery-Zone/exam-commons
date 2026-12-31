import type {
    Answer,
    ArchiveRecord,
    OptionLayout,
    PaperItem,
    PaperKind,
    QuestionNode,
    QuestionType,
    SolutionContent,
    SolutionRevision,
} from 'exam-commons-api-client'
import { countBlanks, splitPaperBody } from 'exam-commons-markdown'
import type { PaperHeading } from 'exam-commons-markdown'

import type { FixedReferenceSolution } from './readingDetails'

export const paperKindLabels: Record<PaperKind, string> = {
    MIDTERM: '期中考试',
    FINAL: '期末考试',
    OTHER: '其他考试',
}

export const questionTypeLabels: Record<QuestionType, string> = {
    SINGLE_CHOICE: '单选题',
    MULTIPLE_CHOICE: '多选题',
    TRUE_FALSE: '判断题',
    FILL_BLANK: '填空题',
    SUBJECTIVE: '主观题',
}

type PaperBlock<Entry> =
    | { markdown: string; renderSource: string; headings: PaperHeading[] }
    | { entry: Entry; number: number }

export interface ReviewedOptions {
    selected: readonly string[]
    correct?: readonly string[]
}

export function paperBlocks<Entry extends { item: Pick<PaperItem, 'id'> }>(
    body: string,
    entries: Entry[],
) {
    const byId = new Map(entries.map((entry) => [entry.item.id.toLowerCase(), entry]))
    const blocks: PaperBlock<Entry>[] = []
    let number = 0
    for (const part of splitPaperBody(body)) {
        if ('markdown' in part) {
            blocks.push(part)
        } else {
            const entry = byId.get(part.itemId)
            if (entry) blocks.push({ entry, number: ++number })
        }
    }
    return blocks
}

export interface PaperOutlineGroup<Entry> {
    heading?: PaperHeading
    items: Entry[]
}

export function paperOutlineGroups<Entry>(blocks: PaperBlock<Entry>[]) {
    const groups: PaperOutlineGroup<Entry>[] = []
    let group: PaperOutlineGroup<Entry> = { items: [] }
    for (const block of blocks) {
        if ('entry' in block) {
            group.items.push(block.entry)
            continue
        }
        for (const heading of block.headings) {
            if (group.heading || group.items.length) groups.push(group)
            group = { heading, items: [] }
        }
    }
    if (group.heading || group.items.length) groups.push(group)
    return groups
}

export function paperItemHeadings<Entry>(
    groups: PaperOutlineGroup<Entry>[],
    entry: Entry | undefined,
) {
    let headings: PaperHeading[] = []
    for (const group of groups) {
        const heading = group.heading
        if (heading)
            headings = [...headings.filter((parent) => parent.depth < heading.depth), heading]
        if (group.items.some((item) => item === entry)) return headings
    }
    return []
}

function optionLetter(index: number) {
    let label = ''
    for (let position = index + 1; position > 0; position = Math.floor((position - 1) / 26)) {
        label = String.fromCharCode(65 + ((position - 1) % 26)) + label
    }
    return label
}

export function subquestionLabel(index: number, depth: number) {
    if (depth === 2) {
        if (index < 20) return String.fromCodePoint(0x2460 + index)
        if (index < 35) return String.fromCodePoint(0x3251 + index - 20)
        if (index < 50) return String.fromCodePoint(0x32b1 + index - 35)
    }
    return `(${index + 1})`
}

export function questionParts(
    node: QuestionNode,
    label = '',
    depth = 0,
): { node: QuestionNode; label: string }[] {
    const content = node.content
    if (content?.kind !== 'COMPOSITE') return [{ node, label }]
    return [
        { node, label },
        ...content.data.subquestions.flatMap((child, index) =>
            questionParts(child.node, label + subquestionLabel(index, depth + 1), depth + 1),
        ),
    ]
}

export type DisplaySolution = ArchiveRecord<SolutionRevision> | FixedReferenceSolution

interface QuestionSolutionPart {
    node: QuestionNode
    label: string
    solutions: DisplaySolution[]
    current: DisplaySolution | undefined
}

export function questionSolutionParts(
    node: QuestionNode,
    revisionId: string,
    solutions: readonly DisplaySolution[],
    selected: Readonly<Record<string, string>>,
    requestedSolution?: string,
): QuestionSolutionPart[] {
    const byNode = new Map<string, DisplaySolution[]>()
    for (const solution of solutions) {
        if (!solution.question_node_id || solution.question_revision_id !== revisionId) continue
        const value = solution.current_revision
        if (!value.answer && !value.explanation && !value.notes) continue
        const group = byNode.get(solution.question_node_id) ?? []
        group.push(solution)
        byNode.set(solution.question_node_id, group)
    }
    return questionParts(node)
        .filter((part) => part.node.content?.kind === 'ATOMIC')
        .map((part) => {
            const group = byNode.get(part.node.id) ?? []
            const id = selected[part.node.id] ?? requestedSolution
            return {
                ...part,
                solutions: group,
                current: group.find((solution) => solution.id === id) ?? group[0],
            }
        })
}

// Question revisions have no separate title; use a preview of the first recorded stem.
export function questionTitle(node: QuestionNode): string {
    const stem = questionParts(node)
        .find((part) => part.node.content?.data.stem?.trim())
        ?.node.content?.data.stem?.trim()
        .replace(/\s+/g, ' ')
    return stem ? (stem.length > 85 ? stem.slice(0, 85) + '…' : stem) : '未收录题干'
}

const trueFalseOptions = [
    { id: 'A', label: 'A', content: '对' },
    { id: 'B', label: 'B', content: '错' },
]

export const trueFalseOption = (value: boolean) => trueFalseOptions[value ? 0 : 1]!

export function displayedOptions(
    node: QuestionNode,
    item?: { option_layouts?: OptionLayout[] },
    preserveLabels = false,
) {
    const content = node.content
    if (content?.kind !== 'ATOMIC') return []
    if (content.data.type === 'TRUE_FALSE') return trueFalseOptions
    if (!('options' in content.data)) return []
    const byId = new Map(content.data.options.map((option) => [option.id, option]))
    const layout = item?.option_layouts?.find((entry) => entry.question_node_id === node.id)
    const ordered =
        layout?.options.flatMap((entry) => {
            const option = byId.get(entry.option_id)
            if (!option) return []
            byId.delete(option.id)
            return [{ ...option, label: entry.label ?? option.label }]
        }) ?? []
    return [...ordered, ...byId.values()].map((option, index) => ({
        ...option,
        label: (preserveLabels ? option.label : null) ?? optionLetter(index),
    }))
}

interface OptionMarkdownContext {
    item?: Pick<PaperItem, 'option_layouts'> | undefined
    preserveOptionLabels?: boolean | undefined
}

interface QuestionMarkdownOptions extends OptionMarkdownContext {
    item?: Pick<PaperItem, 'option_layouts' | 'node_scores' | 'question_revision_id'> | undefined
    label?: string
    score?: string | null | undefined
    itemNotes?: string | null
}

function questionHeading(
    level: number,
    node: QuestionNode | undefined,
    label: string,
    score?: string | null,
): string {
    const content = node?.content
    const type =
        content?.kind === 'COMPOSITE'
            ? ''
            : `（${content ? questionTypeLabels[content.data.type] : '题型未知'}）`
    const points = label && score != null ? `（${score} 分）` : ''
    const heading = label + type + points
    return heading ? `${'#'.repeat(level)} ${heading}` : ''
}

export function questionMarkdown(
    node: QuestionNode | undefined,
    options: QuestionMarkdownOptions = {},
): string {
    const { label, score, itemNotes } = options
    const heading = questionHeading(3, node, label ?? '', score)
    const body = node
        ? questionBodyMarkdown(node, options)
        : options.item?.question_revision_id
          ? '题目暂不可读取。'
          : '该题位尚未收录。'
    return [heading, body, itemNotes].filter(Boolean).join('\n\n')
}

function questionBodyMarkdown(
    node: QuestionNode,
    options: QuestionMarkdownOptions,
    depth = 0,
): string {
    const content = node.content
    if (!content) return '此处尚未收录。'
    const parts = [content.data.stem]
    for (const option of displayedOptions(node, options.item, options.preserveOptionLabels)) {
        parts.push(`**${option.label}.** ${option.content || '选项内容尚未收录'}`)
    }
    if (content.kind === 'COMPOSITE') {
        content.data.subquestions.forEach((child, index) => {
            const score = options.item?.node_scores?.find(
                (entry) => entry.question_node_id === child.node.id,
            )?.score
            parts.push(
                questionHeading(
                    Math.min(4 + depth, 6),
                    child.node,
                    subquestionLabel(index, depth + 1),
                    score,
                ),
                questionBodyMarkdown(child.node, options, depth + 1),
            )
        })
    }
    parts.push(content.data.notes)
    return parts.filter(Boolean).join('\n\n')
}

export function paperMarkdown(
    revision: { name: string; notes?: string | null },
    blocks: readonly PaperBlock<{
        label: string
        item: PaperItem
        node?: QuestionNode | undefined
        score?: string | null | undefined
    }>[],
    { isAssignment }: { isAssignment: boolean },
): string {
    const body = blocks.map((block) => {
        if ('markdown' in block) return block.markdown.replace(/^[\r\n]+|[\r\n]+$/g, '')
        const { label, item, node, score } = block.entry
        return questionMarkdown(node, {
            label,
            score: isAssignment ? undefined : score,
            item,
            itemNotes: item.notes,
            preserveOptionLabels: isAssignment,
        })
    })
    return [`# ${revision.name}`, revision.notes, ...body].filter(Boolean).join('\n\n')
}

export function answerMarkdown(
    answer: Answer,
    node: QuestionNode,
    { item, preserveOptionLabels }: OptionMarkdownContext = {},
): string {
    switch (answer.type) {
        case 'SUBJECTIVE':
            return answer.data.content
        case 'FILL_BLANK': {
            const count =
                node.content?.kind === 'ATOMIC' ? countBlanks(node.content.data.stem ?? '') : 0
            const byIndex = new Map(answer.data.blanks.map((blank) => [blank.index, blank]))
            return Array.from({ length: count }, (_, index) => {
                const blank = byIndex.get(index + 1)
                if (!blank) return '未提供'
                // Encode Markdown punctuation so the exported Markdown still shows literal answers.
                const text = blank.accepted_answers
                    .map((value) =>
                        value.replace(/[!-~]/g, (character) =>
                            /[a-z0-9]/i.test(character)
                                ? character
                                : `&#${character.charCodeAt(0)};`,
                        ),
                    )
                    .join(' 或 ')
                return blank.notes ? `${text}（${blank.notes}）` : text
            }).join('；')
        }
        case 'TRUE_FALSE':
            return trueFalseOption(answer.data.correct).label
        case 'SINGLE_CHOICE':
        case 'MULTIPLE_CHOICE': {
            const ids =
                answer.type === 'SINGLE_CHOICE'
                    ? [answer.data.correct_option_id]
                    : answer.data.correct_option_ids
            const labels = displayedOptions(node, item, preserveOptionLabels)
                .filter((option) => ids.includes(option.id))
                .map((option) => option.label)
            return labels.length === ids.length ? labels.join('、') : '答案选项与此版本不匹配'
        }
    }
}

export function solutionMarkdown(
    solution: Pick<SolutionContent, 'answer' | 'explanation' | 'notes'>,
    node: QuestionNode,
    context: OptionMarkdownContext = {},
) {
    return [
        solution.answer && `### 参考答案\n\n${answerMarkdown(solution.answer, node, context)}`,
        solution.explanation && `### 解析\n\n${solution.explanation}`,
        solution.notes,
    ]
        .filter(Boolean)
        .join('\n\n')
}

export function questionWithSolutionsMarkdown(
    node: QuestionNode,
    parts: readonly QuestionSolutionPart[],
): string {
    const sections = [questionMarkdown(node)]
    for (const part of parts) {
        if (!part.current) continue
        if (part.label) sections.push(`## 第 ${part.label} 问`)
        sections.push(solutionMarkdown(part.current.current_revision, part.node))
    }
    return sections.join('\n\n')
}
