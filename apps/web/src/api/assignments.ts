import type { PaperItem, RevisionContext, paths } from 'exam-commons-api-client'

import { accountApi, readerApi } from './archive'

type Collection = paths['/api/v1/assignments']
type Detail = paths['/api/v1/assignments/{id}']
export type AssignmentSummary =
    Collection['get']['responses'][200]['content']['application/json']['items'][number]
export type Assignment = Detail['get']['responses'][200]['content']['application/json']

export async function searchAssignments(
    q: string,
    mine: boolean,
    filters: { course_id: string | undefined; periods: string | undefined },
    active: () => boolean,
) {
    const matches: AssignmentSummary[] = []
    let offset = 0
    while (active()) {
        const page = await readerApi.list<AssignmentSummary>('assignments', {
            q,
            mine,
            ...filters,
            limit: 100,
            offset,
        })
        matches.push(...page.items)
        if (page.next_offset == null || page.next_offset <= offset) break
        offset = page.next_offset
    }
    return matches
}

export async function setAssignmentVisibility(id: string, isPublic: boolean) {
    const { response } = await accountApi.PUT('/api/v1/assignments/{id}/visibility', {
        params: { path: { id } },
        body: { is_public: isPublic },
    })
    if (!response.ok) throw new Error('修改作业可见性失败')
}

export async function deleteAssignment(id: string) {
    const { response } = await accountApi.DELETE('/api/v1/assignments/{id}', {
        params: { path: { id } },
    })
    if (!response.ok) throw new Error('删除作业失败')
}

export async function loadAssignment(id: string, active: () => boolean) {
    const assignment = await readerApi.get<Assignment>('assignments/' + encodeURIComponent(id))
    const context: RevisionContext =
        assignment.is_public && active()
            ? await readerApi.get<RevisionContext>(
                  'assignments/' + encodeURIComponent(id) + '/context',
              )
            : { reviews: [], relations: [], verification_status: {} }
    const items: PaperItem[] = assignment.items.map((item) => ({
        ...item,
        number: item.number ?? null,
        notes: item.notes ?? null,
        score: null,
        node_scores: [],
        option_layouts: (item.option_layouts ?? []).map((layout) => ({
            ...layout,
            options: layout.options.map((option) => ({ ...option, label: option.label ?? null })),
        })),
    }))
    return {
        revision: {
            id: assignment.id,
            name: assignment.name,
            body: assignment.body,
            items,
            notes: null,
            course_id: assignment.course_id,
        },
        record: {
            id: assignment.id,
            created_by: assignment.created_by,
            status: assignment.is_public ? ('PUBLISHED' as const) : ('DRAFT' as const),
        },
        context,
    }
}
