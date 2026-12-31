import type { PaperItem, QuestionNode, SolutionContent } from 'exam-commons-api-client'

import type { ResponseAnswer, ResponseValue, SelfTest } from '../../api/selfTests'
import {
    trueFalseOption,
    displayedOptions,
    questionParts,
    type ReviewedOptions,
} from '../reading/paperPresentation'

export const answerKey = ({
    item_id,
    question_node_id,
}: Pick<ResponseAnswer, 'item_id' | 'question_node_id'>) => `${item_id}:${question_node_id}`

export function examItems(test: SelfTest) {
    return test.items.map((entry, index) => {
        // Supply the display fields used by the original question card.
        const item: PaperItem = {
            ...entry,
            notes: null,
            option_layouts: entry.option_layouts.map((layout) => ({
                ...layout,
                options: layout.options.map((option) => ({
                    ...option,
                    label: option.label ?? null,
                })),
            })),
        }
        const node = test.questions[entry.question_revision_id]
        const targets = node
            ? questionParts(node).filter((part) => part.node.content?.kind === 'ATOMIC')
            : []
        return { item, node, targets, label: item.number ?? String(index + 1), key: item.id }
    })
}

export type ExamEntry = ReturnType<typeof examItems>[number]

export function weightedGrade(
    entry: ExamEntry,
    percent: (nodeId: string) => number | null | undefined,
) {
    const limits = new Map(
        entry.item.node_scores.map((node) => [node.question_node_id, node.score]),
    )
    function sum(
        node: QuestionNode,
        max: string | null | undefined,
    ): { earned: number; total: number } | null {
        if (node.content?.kind === 'ATOMIC') {
            const grade = percent(node.id)
            return max == null || grade == null
                ? null
                : { earned: (Number(max) * grade) / 100, total: Number(max) }
        }
        if (!node.content) return max != null && Number(max) === 0 ? { earned: 0, total: 0 } : null
        let earned = 0
        let total = 0
        for (const { node: child } of node.content.data.subquestions) {
            const points = sum(child, limits.get(child.id))
            if (!points) return null
            earned += points.earned
            total += points.total
        }
        if (max != null && Math.abs(total - Number(max)) > Number.EPSILON * Math.max(1, total) * 8)
            return null
        return { earned, total: max == null ? total : Number(max) }
    }
    return entry.node ? sum(entry.node, entry.item.score) : null
}

export function itemState(entry: ExamEntry, answers: ReadonlyMap<string, ResponseValue>) {
    if (!entry.targets.length) return '缺题'
    const done = entry.targets.filter(({ node }) => answers.has(entry.key + ':' + node.id)).length
    if (!done) return '未作答'
    return done === entry.targets.length ? '已作答' : '部分已答'
}

export function reviewChoiceOptions(
    node: QuestionNode,
    answer: ResponseValue | undefined,
    grade: SelfTest['grades'][number] | undefined,
    solutions: Readonly<Record<string, SolutionContent>> | undefined,
): ReviewedOptions | undefined {
    const type = node.content?.kind === 'ATOMIC' ? node.content.data.type : undefined
    if (type !== 'SINGLE_CHOICE' && type !== 'TRUE_FALSE' && type !== 'MULTIPLE_CHOICE')
        return undefined

    const selected =
        typeof answer === 'boolean'
            ? [trueFalseOption(answer).id]
            : typeof answer === 'string'
              ? [answer]
              : Array.isArray(answer)
                ? answer
                : []
    if (!grade || grade.status === 'PENDING' || !solutions) return { selected }

    // Auto grading already checked agreement; an Agent score alone does not resolve conflicting references.
    let correct: string[] | undefined
    for (const id of grade.reference_revision_ids) {
        const solution = solutions[id]
        if (!solution && grade.status === 'AGENT_GRADED') return { selected }
        const reference = solution?.answer
        if (!reference) continue
        if (reference.type !== type) return { selected }

        const ids =
            reference.type === 'TRUE_FALSE'
                ? [trueFalseOption(reference.data.correct).id]
                : reference.type === 'SINGLE_CHOICE'
                  ? [reference.data.correct_option_id]
                  : reference.data.correct_option_ids
        if (correct && (correct.length !== ids.length || correct.some((id) => !ids.includes(id))))
            return { selected }
        correct = ids
    }
    return correct ? { selected, correct } : { selected }
}

export function selectedOptionLabels(
    answer: string | string[],
    node: QuestionNode,
    item: PaperItem,
) {
    const options = displayedOptions(node, item)
    const label = (id: string) => options.find((option) => option.id === id)?.label ?? id
    return Array.isArray(answer) ? answer.map(label).join('、') : label(answer)
}
