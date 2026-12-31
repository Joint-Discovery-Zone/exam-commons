import { createApiClient, createTypedApiClient } from 'exam-commons-api-client'
import type {
    Course,
    DataRecord,
    Department,
    Institution,
    QuestionNode,
} from 'exam-commons-api-client'

import { accessToken } from './auth'

export const archiveApi = createApiClient('/api/v1')
export const readerApi = createApiClient('/api/v1', accessToken)
export const accountApi = createTypedApiClient('', accessToken)

async function listOptions<T>(path: string) {
    const items: T[] = []
    let offset = 0
    for (;;) {
        const page = await archiveApi.list<T>(path, { offset, limit: 100 })
        items.push(...page.items)
        if (page.next_offset === null || page.next_offset <= offset) return items
        offset = page.next_offset
    }
}

export const loadInstitutions = () => listOptions<Institution>('institutions')
export const loadDepartments = () => listOptions<Department>('departments')
export const loadCourses = () => listOptions<Course>('courses')
export const loadTags = () => listOptions<DataRecord & { name: string }>('tags')

export async function loadQuestionContents(
    ids: readonly string[],
    cache: Map<string, QuestionNode | null>,
    signal: AbortSignal,
) {
    const uniqueIds = [...new Set(ids)]
    for (let start = 0; start < uniqueIds.length; start += 100) {
        signal.throwIfAborted()
        const missing = uniqueIds.slice(start, start + 100).filter((id) => !cache.has(id))
        if (!missing.length) continue
        const questions = await readerApi.post<Record<string, QuestionNode>>(
            'revisions/questions',
            missing,
            signal,
        )
        signal.throwIfAborted()
        for (const id of missing) cache.set(id, questions[id] ?? null)
    }
}
