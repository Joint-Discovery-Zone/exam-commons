import { ref, shallowRef, watch } from 'vue'
import { useRoute } from 'vue-router'

import { ApiError } from 'exam-commons-api-client'
import type { ArchiveRecord, Revision, RevisionContext } from 'exam-commons-api-client'

import { readerApi } from '../../api/archive'
import { userId } from '../../api/auth'

export function useReadingData<T, R>(
    param: () => string,
    load: (
        id: string,
        requested: string | undefined,
        active: () => boolean,
    ) => Promise<
        | {
              revision: T
              record: R | undefined
              context: RevisionContext
          }
        | undefined
    >,
) {
    const route = useRoute()
    const revision = shallowRef<T>()
    const record = shallowRef<R>()
    const context = shallowRef<RevisionContext>()
    const loading = ref(true)
    const error = ref<'not-found' | 'login-required' | 'service-error'>()
    const retries = ref(0)
    watch(
        [() => route.params[param()], param, () => route.query.revision, userId, retries],
        async ([id, , requested], _, cleanup) => {
            let active = true
            cleanup(() => {
                active = false
            })
            loading.value = true
            error.value = undefined
            revision.value = undefined
            record.value = undefined
            context.value = undefined
            try {
                if (typeof id !== 'string') throw new ApiError(404, '')
                if (requested !== undefined && (typeof requested !== 'string' || !requested))
                    throw new ApiError(404, '')
                const data = await load(id, requested, () => active)
                if (!active || !data) return
                revision.value = data.revision
                record.value = data.record
                context.value = data.context
            } catch (cause) {
                if (active) {
                    const status = cause instanceof ApiError ? cause.status : 0
                    error.value =
                        status === 401
                            ? 'login-required'
                            : [400, 403, 404].includes(status)
                              ? 'not-found'
                              : 'service-error'
                }
            } finally {
                if (active) loading.value = false
            }
        },
        { immediate: true, flush: 'sync' },
    )
    return {
        revision,
        record,
        context,
        loading,
        error,
        retry: () => {
            retries.value++
        },
    }
}

export async function loadRevision<T extends Revision>(
    kind: 'papers' | 'questions',
    id: string,
    requested: string | undefined,
    belongsTo: (revision: T, id: string) => boolean,
    active: () => boolean,
) {
    const record = await readerApi
        .get<ArchiveRecord<T>>(`${kind}/${encodeURIComponent(id)}`)
        .catch((cause) => {
            // A pinned question revision can remain visible even if the current snapshot is not.
            if (
                kind === 'questions' &&
                requested &&
                cause instanceof ApiError &&
                [403, 404].includes(cause.status)
            )
                return undefined
            throw cause
        })
    if (!active()) return
    const revision =
        requested && requested !== record?.current_revision_id
            ? await readerApi.get<T>(`revisions/${encodeURIComponent(requested)}`)
            : record?.current_revision
    if (!revision || !belongsTo(revision, id)) throw new ApiError(404, '')
    if (!active()) return
    const context = await readerApi.get<RevisionContext>(`revisions/${revision.id}/context`)
    return { revision, record, context }
}

export function useRevision<T extends Revision>(
    kind: 'papers' | 'questions',
    param: string,
    belongsTo: (revision: T, id: string) => boolean,
) {
    return useReadingData(
        () => param,
        (id, requested, active) => loadRevision(kind, id, requested, belongsTo, active),
    )
}
