import createOpenApiClient from 'openapi-fetch'

import type { paths } from './schema'

export type { paths } from './schema'
export function createTypedApiClient(
    origin = '',
    accessToken: () => string | undefined = () => undefined,
) {
    const client = createOpenApiClient<paths>({ baseUrl: origin })
    client.use({
        onRequest({ request }) {
            const token = accessToken()
            if (token) request.headers.set('Authorization', `Bearer ${token}`)
            return request
        },
    })
    return client
}

export * from './models'

export class ApiError extends Error {
    constructor(
        public readonly status: number,
        message: string,
    ) {
        super(message)
        this.name = 'ApiError'
    }
}

type QueryValue = string | number | boolean | undefined

export interface Page<T> {
    items: T[]
    next_offset: number | null
}

export interface CountedPage<T> extends Page<T> {
    total_count: number
}

export function createApiClient(
    baseUrl = '/api/v1',
    accessToken: () => string | undefined = () => undefined,
) {
    const base = baseUrl.replace(/\/+$/, '')
    async function request<T>(
        path: string,
        method = 'GET',
        body?: unknown,
        signal?: AbortSignal,
    ): Promise<T> {
        const headers = new Headers({ Accept: 'application/json' })
        const token = accessToken()
        if (token) headers.set('Authorization', `Bearer ${token}`)
        if (body !== undefined) headers.set('Content-Type', 'application/json')
        const response = await fetch(`${base}/${path}`, {
            method,
            headers,
            body: body === undefined ? null : JSON.stringify(body),
            signal: signal ?? null,
        })
        if (!response.ok) {
            const result = (await response.json().catch(() => null)) as { error?: string } | null
            throw new ApiError(response.status, result?.error ?? `请求失败（${response.status}）`)
        }
        return (await response.json()) as T
    }
    function list<T>(
        path: 'papers' | 'questions',
        filters?: Record<string, QueryValue>,
    ): Promise<CountedPage<T>>
    function list<T>(path: string, filters?: Record<string, QueryValue>): Promise<Page<T>>
    function list<T>(path: string, filters: Record<string, QueryValue> = {}) {
        const query = new URLSearchParams()
        for (const [key, value] of Object.entries(filters)) {
            if (value !== undefined && value !== '') query.set(key, String(value))
        }
        return request<Page<T>>(`${path}?${query}`)
    }

    return {
        get: <T>(path: string) => request<T>(path),
        list,
        post: <T>(path: string, input?: unknown, signal?: AbortSignal) =>
            request<T>(path, 'POST', input, signal),
        put: <T>(path: string, input: unknown) => request<T>(path, 'PUT', input),
        getHealth: () => request<{ status: 'ok' }>('health'),
        assetUrl: (id: string) => `${base}/assets/${id}/file`,
        openapiUrl: `${base}/openapi`,
    }
}
