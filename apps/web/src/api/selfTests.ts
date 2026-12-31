import type { paths, QuestionNode, SolutionContent } from 'exam-commons-api-client'

import { accountApi, readerApi } from './archive'

type SelfTestPage =
    paths['/api/v1/self-tests']['get']['responses'][200]['content']['application/json']
export type SelfTestSummary = SelfTestPage['items'][number]
type SelfTestFilters = NonNullable<paths['/api/v1/self-tests']['get']['parameters']['query']>
export type ResponseAnswer =
    paths['/api/v1/self-tests/{id}/answers']['put']['requestBody']['content']['application/json']
export type ResponseValue = NonNullable<ResponseAnswer['answer']>
export type SelfTestItemMark =
    paths['/api/v1/self-tests/{id}/marks']['put']['requestBody']['content']['application/json']
type SelfTestResponse =
    paths['/api/v1/self-tests/{id}']['get']['responses'][200]['content']['application/json']
export type SelfTest = Omit<SelfTestResponse, 'questions'> & {
    questions: Record<string, QuestionNode>
}
type SelfTestSubmission =
    paths['/api/v1/self-tests/{id}/submission']['put']['responses'][200]['content']['application/json']

type SelfTestInput =
    paths['/api/v1/self-tests']['post']['requestBody']['content']['application/json']
export const createSelfTest = (input: SelfTestInput) =>
    readerApi.post<SelfTest>('self-tests', input)
export async function listSelfTests(query: SelfTestFilters) {
    const { data, response } = await accountApi.GET('/api/v1/self-tests', { params: { query } })
    if (!response.ok || !data) throw new Error('读取自测失败')
    return data
}
export const readSelfTest = (id: string) => readerApi.get<SelfTest>(`self-tests/${id}`)
export const readSelfTestGrading = (id: string) =>
    readerApi.get<SelfTest & { solutions: Record<string, SolutionContent> }>(
        `self-tests/${id}/grading`,
    )
export const saveSelfTestAnswer = (id: string, answer: ResponseAnswer) =>
    readerApi.put<ResponseAnswer>(`self-tests/${id}/answers`, answer)
export const saveSelfTestMark = (id: string, mark: SelfTestItemMark) =>
    readerApi.put<SelfTestItemMark>(`self-tests/${id}/marks`, mark)
export const submitSelfTest = (id: string) =>
    readerApi.put<SelfTestSubmission>(`self-tests/${id}/submission`, undefined)

export async function deleteSelfTest(id: string) {
    const { response } = await accountApi.DELETE('/api/v1/self-tests/{id}', {
        params: { path: { id } },
    })
    if (!response.ok) throw new Error('删除自测失败')
}
