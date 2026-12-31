<script setup lang="ts">
import { RemoveOutline } from '@vicons/ionicons5'
import {
    NAlert,
    NButton,
    NCard,
    NEmpty,
    NIcon,
    NList,
    NSkeleton,
    NTag,
    NTooltip,
    useMessage,
} from 'naive-ui'
import { computed, ref, watch } from 'vue'
import { useRoute } from 'vue-router'

import type { Course } from 'exam-commons-api-client'

import { accountApi, readerApi } from '../../api/archive'
import { userId } from '../../api/auth'
import AgentAccess from '../../components/account/AgentAccess.vue'
import OwnProfileEditor from '../../components/account/OwnProfileEditor.vue'
import SecuritySettings from '../../components/account/SecuritySettings.vue'
import ArchiveListItem from '../../components/ArchiveListItem.vue'
import { courseLabel } from '../../features/course'
import AccessResultView from '../system/AccessResultView.vue'

const route = useRoute()
const message = useMessage()
const sections = {
    courses: '关注的课程',
    profile: '个人信息',
    security: '安全设置',
    agent: 'Agent 接入',
}
const section = computed(() => {
    const requested = route.query.section
    return requested === 'profile' || requested === 'security' || requested === 'agent'
        ? requested
        : 'courses'
})
const courses = ref<Course[]>()
const failed = ref(false)
const retry = ref(0)
const removing = ref('')

watch(
    [userId, retry],
    async ([id], _, cleanup) => {
        let active = true
        cleanup(() => {
            active = false
        })
        courses.value = undefined
        failed.value = false
        if (!id) return
        try {
            const result = await readerApi.get<{ items: Course[] }>('users/me/followed-courses')
            if (active) courses.value = result.items
        } catch {
            if (active) failed.value = true
        }
    },
    { immediate: true, flush: 'sync' },
)

async function unfollow(id: string) {
    const owner = userId.value
    if (!owner || removing.value) return
    removing.value = id
    try {
        const { response } = await accountApi.DELETE(
            '/api/v1/users/me/followed-courses/{course_id}',
            {
                params: { path: { course_id: id } },
            },
        )
        if (!response.ok) throw new Error()
        if (owner === userId.value && courses.value)
            courses.value = courses.value.filter((course) => course.id !== id)
    } catch {
        if (owner === userId.value) message.error('取消关注失败，请重试。')
    } finally {
        removing.value = ''
    }
}
</script>

<template>
    <access-result-view v-if="!userId" kind="login-required" />
    <section v-else class="personal-page" aria-labelledby="personal-title">
        <h1 id="personal-title">个人中心</h1>
        <div class="personal-layout">
            <n-card size="small" class="personal-menu">
                <nav aria-label="个人中心设置">
                    <router-link
                        v-for="(label, key) in sections"
                        :key="key"
                        v-slot="{ href, navigate }"
                        :to="{ name: 'me', query: key === 'courses' ? {} : { section: key } }"
                        custom
                    >
                        <a
                            :href="href"
                            :aria-current="section === key ? 'page' : undefined"
                            @click="navigate"
                            >{{ label }}</a
                        >
                    </router-link>
                </nav>
            </n-card>
            <section class="personal-content" aria-labelledby="personal-section-title">
                <h2 id="personal-section-title">{{ sections[section] }}</h2>
                <template v-if="section === 'courses'">
                    <n-alert v-if="failed" type="error"
                        >关注课程暂不可读取。<n-button text @click="retry++"
                            >重试</n-button
                        ></n-alert
                    >
                    <n-skeleton v-else-if="!courses" text :repeat="3" />
                    <n-empty v-else-if="!courses.length" description="暂未关注任何课程">
                        <template #extra
                            ><router-link :to="{ name: 'archive' }"
                                >浏览试卷档案</router-link
                            ></template
                        >
                    </n-empty>
                    <n-list v-else bordered hoverable>
                        <archive-list-item
                            v-for="course in courses"
                            :key="course.id"
                            :title="courseLabel(course)"
                            :to="{ name: 'archive', query: { course_id: course.id } }"
                        >
                            <template #tags>
                                <n-tag size="small" :bordered="false">{{
                                    course.department_name
                                }}</n-tag>
                                <n-tag size="small" :bordered="false">{{
                                    course.institution_name
                                }}</n-tag>
                            </template>
                            <template #secondary>
                                <n-tooltip>
                                    <template #trigger>
                                        <n-button
                                            size="small"
                                            circle
                                            aria-label="取消关注"
                                            :loading="removing === course.id"
                                            :disabled="!!removing"
                                            @click="unfollow(course.id)"
                                        >
                                            <template #icon>
                                                <n-icon
                                                    :component="RemoveOutline"
                                                    aria-hidden="true"
                                                />
                                            </template>
                                        </n-button>
                                    </template>
                                    取消关注
                                </n-tooltip>
                            </template>
                        </archive-list-item>
                    </n-list>
                </template>
                <own-profile-editor v-else-if="section === 'profile'" :key="userId" />
                <security-settings v-else-if="section === 'security'" :key="userId" />
                <agent-access v-else :key="userId" />
            </section>
        </div>
    </section>
</template>

<style scoped>
.personal-page {
    display: grid;
    gap: 20px;
    padding-block: 28px 48px;
}
.personal-layout {
    display: grid;
    grid-template-columns: 200px minmax(0, 1fr);
    align-items: start;
    gap: 24px;
}
.personal-menu {
    position: sticky;
    top: 84px;
}
.personal-menu nav {
    display: grid;
    gap: 4px;
}
.personal-menu a {
    padding: 9px 12px;
    border-radius: 6px;
    color: var(--archive-text);
    text-decoration: none;
}
.personal-menu a:hover,
.personal-menu a[aria-current='page'] {
    background: color-mix(in srgb, var(--archive-primary) 10%, transparent);
    color: var(--archive-primary);
}
.personal-menu a[aria-current='page'] {
    font-weight: 600;
}
.personal-content {
    display: grid;
    gap: 16px;
}
h1 {
    margin: 0;
    font: 600 28px/36px var(--archive-title-font);
}
h2 {
    margin: 0;
    font: 600 22px/30px var(--archive-title-font);
}
.personal-content a {
    color: var(--archive-primary);
}
@media (max-width: 760px) {
    .personal-layout {
        grid-template-columns: minmax(0, 1fr);
        gap: 20px;
    }
    .personal-menu {
        position: static;
    }
    .personal-menu nav {
        display: flex;
        flex-wrap: wrap;
    }
}
</style>
