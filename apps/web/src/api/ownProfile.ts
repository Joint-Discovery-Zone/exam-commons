import { computed, shallowRef, watch } from 'vue'

import type { Profile } from 'exam-commons-api-client'

import { readerApi } from './archive'
import { userId } from './auth'

const profile = shallowRef<Profile>()
let pending: Promise<Profile> | undefined
let generation = 0

watch(
    userId,
    () => {
        generation++
        pending = undefined
        profile.value = undefined
    },
    { flush: 'sync' },
)

export const ownProfile = computed(() => profile.value)

export function loadOwnProfile(): Promise<Profile> {
    if (pending) return pending
    const requestGeneration = generation
    pending = readerApi
        .get<Profile>('users/me')
        .then((value) => {
            if (requestGeneration === generation) setOwnProfile(value)
            return value
        })
        .finally(() => {
            if (requestGeneration === generation) pending = undefined
        })
    return pending
}

export function setOwnProfile(value: Profile) {
    if (value.id === userId.value) profile.value = value
}
