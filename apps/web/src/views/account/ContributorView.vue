<script setup lang="ts">
import {
    NAlert,
    NAvatar,
    NButton,
    NCard,
    NDescriptions,
    NDescriptionsItem,
    NPopover,
    NSkeleton,
    NTime,
    useMessage,
} from 'naive-ui'
import { computed, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'

import { ApiError } from 'exam-commons-api-client'
import type { Contributions, Profile } from 'exam-commons-api-client'

import { archiveApi } from '../../api/archive'
import { auth, userId } from '../../api/auth'
import { ownProfile } from '../../api/ownProfile'
import ContributionList from '../../components/account/ContributionList.vue'
import PublicContributionHeatmap from '../../components/account/PublicContributionHeatmap.vue'
import { profileRoles } from '../../features/account/profileRoles'
import AccessResultView from '../system/AccessResultView.vue'

const route = useRoute()
const router = useRouter()
const message = useMessage()
const target = computed(() => String(route.params.username ?? '').toLowerCase())
const showingProfile = ref(false)
const signingOut = ref(false)
const profile = ref<Profile>()
const viewingSelf = computed(() => !!userId.value && userId.value === profile.value?.id)
const contributions = ref<Contributions>()
const profileError = ref<'not-found' | 'service-error'>()
const contributionsFailed = ref(false)
const retry = ref(0)
const name = computed(() => profile.value?.display_name || profile.value?.username || '')
const profileSync = computed(() =>
    ownProfile.value?.username === target.value ? ownProfile.value : undefined,
)

watch(
    [target, userId],
    () => {
        showingProfile.value = false
    },
    { flush: 'sync' },
)

async function signOut() {
    if (!viewingSelf.value || !auth || signingOut.value) return
    signingOut.value = true
    try {
        const { error } = await auth.signOut({ scope: 'local' })
        if (error) throw error
        await router.replace({ name: 'archive' })
    } catch {
        message.error('暂时无法退出，请重试。')
    } finally {
        signingOut.value = false
    }
}

watch(
    [target, retry, profileSync],
    async ([username], _, cleanup) => {
        let active = true
        cleanup(() => {
            active = false
        })
        if (profile.value?.username !== username) profile.value = undefined
        profileError.value = undefined
        if (!username) return
        try {
            const result = await archiveApi.get<Profile>(
                'users/by-username/' + encodeURIComponent(username),
            )
            if (active) profile.value = result
        } catch (cause) {
            if (active) {
                profileError.value =
                    cause instanceof ApiError && [400, 403, 404, 422].includes(cause.status)
                        ? 'not-found'
                        : 'service-error'
            }
        }
    },
    { immediate: true, flush: 'sync' },
)

watch(
    [() => profile.value?.id, retry],
    async ([id], _, cleanup) => {
        let active = true
        cleanup(() => {
            active = false
        })
        contributions.value = undefined
        contributionsFailed.value = false
        if (!id) return
        try {
            const timezone = Intl.DateTimeFormat().resolvedOptions().timeZone
            const query = new URLSearchParams({ timezone })
            const result = await archiveApi.get<Contributions>(
                `users/${encodeURIComponent(id)}/contributions?${query}`,
            )
            if (active) contributions.value = result
        } catch {
            if (active) contributionsFailed.value = true
        }
    },
    { immediate: true, flush: 'sync' },
)
</script>

<template>
    <div class="contributor-page">
        <access-result-view v-if="profileError" :kind="profileError" :retry="() => retry++" />
        <n-skeleton v-else-if="!profile" height="132px" />
        <template v-else>
            <n-card tag="header" class="identity-card" aria-label="用户简介">
                <div class="identity">
                    <div class="identity-profile">
                        <n-avatar
                            round
                            class="portrait"
                            :size="72"
                            v-bind="
                                profile.avatar_id
                                    ? { src: archiveApi.assetUrl(profile.avatar_id) }
                                    : {}
                            "
                        >
                            <template v-if="!profile.avatar_id" #default>{{
                                [...name][0]
                            }}</template>
                            <template #fallback>{{ [...name][0] }}</template>
                        </n-avatar>
                        <div>
                            <h1>{{ name }}</h1>
                            <p
                                v-if="
                                    profile.display_name &&
                                    profile.display_name !== profile.username
                                "
                                class="username"
                                >@{{ profile.username }}</p
                            >
                        </div>
                    </div>
                    <div class="identity-actions">
                        <n-popover
                            v-model:show="showingProfile"
                            trigger="click"
                            placement="bottom-end"
                        >
                            <template #trigger>
                                <n-button size="small" :aria-expanded="showingProfile"
                                    >详细信息</n-button
                                >
                            </template>
                            <n-descriptions
                                :column="1"
                                label-placement="left"
                                aria-label="公开资料"
                            >
                                <n-descriptions-item label="用户名">{{
                                    profile.username
                                }}</n-descriptions-item>
                                <n-descriptions-item label="社区角色">{{
                                    profileRoles[profile.role]
                                }}</n-descriptions-item>
                                <n-descriptions-item v-if="profile.created_at" label="注册日期">
                                    <n-time
                                        :time="new Date(profile.created_at)"
                                        format="yyyy-MM-dd"
                                    />
                                </n-descriptions-item>
                            </n-descriptions>
                        </n-popover>
                        <template v-if="viewingSelf">
                            <n-button
                                size="small"
                                :loading="signingOut"
                                :disabled="signingOut"
                                @click="signOut"
                                >退出登录</n-button
                            >
                        </template>
                    </div>
                </div>
            </n-card>

            <div class="activity">
                <public-contribution-heatmap
                    :key="profile.id"
                    :contributions="contributions"
                    :failed="contributionsFailed"
                    @retry="retry++"
                />
                <n-card v-if="profile.bio" title="个人介绍"
                    ><p class="bio">{{ profile.bio }}</p></n-card
                >
                <n-card title="公开贡献记录">
                    <n-alert v-if="contributionsFailed" type="error"
                        >贡献记录暂不可读取。<n-button text @click="retry++"
                            >重试</n-button
                        ></n-alert
                    >
                    <n-skeleton v-else-if="!contributions" text :repeat="3" />
                    <contribution-list v-else :data="contributions" />
                </n-card>
            </div>
        </template>
    </div>
</template>

<style scoped>
.contributor-page {
    padding-block: 32px 48px;
}
.identity-card {
    margin-bottom: 20px;
}
.identity {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: 16px;
}
.identity-profile {
    display: flex;
    align-items: center;
    gap: 16px;
    min-width: 0;
}
.identity-profile > div {
    min-width: 0;
}
.identity-actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 8px;
    align-self: flex-end;
    margin-inline-start: auto;
}
.portrait {
    flex-shrink: 0;
    background: #e4f4eb;
    color: #184e37;
    font-size: 32px;
    font-weight: 700;
}
h1 {
    margin: 0;
    font: 600 26px/1.3 var(--archive-title-font);
    overflow-wrap: anywhere;
}
.username {
    color: var(--archive-muted);
    margin: 4px 0 0;
    overflow-wrap: anywhere;
}
.bio {
    margin: 0;
    color: var(--archive-muted);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
}
.activity {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 16px;
}
</style>
