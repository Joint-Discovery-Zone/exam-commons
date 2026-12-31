import type { paths, Profile, SolutionContent } from 'exam-commons-api-client'

import { readerApi } from '../../api/archive'

export interface FixedReferenceSolution {
    id: string
    question_revision_id: string
    question_node_id: string
    current_revision: SolutionContent
}

export type RelationInput =
    paths['/api/v1/question-relations']['post']['requestBody']['content']['application/json']
export type ReviewInput =
    paths['/api/v1/reviews']['post']['requestBody']['content']['application/json']

export const verificationLabels: Record<string, string> = {
    VERIFIED: '核验通过',
    REJECTED: '未通过',
    NEEDS_REVISION: '需修订',
    INCONCLUSIVE: '尚无结论',
    DISPUTED: '结论有分歧',
    APPROVED: '通过',
}

export function verificationSummary(claims?: Record<string, string>) {
    return [...new Set(Object.values(claims ?? {}))]
        .map((value) => verificationLabels[value] ?? value)
        .join('、')
}

export type Contributor = { username: string; name: string; avatarId: string | null }

export async function loadContributors(ids: string[]) {
    const profiles = await Promise.all(
        [...new Set(ids)].map((id) => readerApi.get<Profile>('users/' + id).catch(() => undefined)),
    )
    return new Map<string, Contributor>(
        profiles.flatMap((profile) =>
            profile
                ? [
                      [
                          profile.id,
                          {
                              username: profile.username,
                              name: profile.display_name?.trim() || profile.username,
                              avatarId: profile.avatar_id ?? null,
                          },
                      ],
                  ]
                : [],
        ),
    )
}
