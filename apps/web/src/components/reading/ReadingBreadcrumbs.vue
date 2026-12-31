<script setup lang="ts">
import { NBreadcrumb, NBreadcrumbItem } from 'naive-ui'

import type { Course } from 'exam-commons-api-client'

import { termLabels } from '../../features/course'

defineProps<{
    label: string
    archiveRoute: string
    courseArchiveRoute?: string
    courses: readonly Course[]
}>()
</script>

<template>
    <div>
        <n-breadcrumb
            v-for="course in courses.length ? courses : [undefined]"
            :key="course?.id ?? 'no-course'"
            class="reading-breadcrumb"
            :aria-label="courses.length > 1 ? '课程路径：' + course?.name : '档案路径'"
        >
            <n-breadcrumb-item>
                <router-link :to="{ name: archiveRoute }">{{ label }}档案</router-link>
            </n-breadcrumb-item>
            <template v-if="course">
                <n-breadcrumb-item :clickable="false">
                    {{ course.institution_name }}
                </n-breadcrumb-item>
                <n-breadcrumb-item :clickable="false">
                    {{ course.department_name }}
                </n-breadcrumb-item>
                <n-breadcrumb-item>
                    <router-link
                        :to="{
                            name: courseArchiveRoute ?? archiveRoute,
                            query: { course_id: course.id },
                        }"
                    >
                        {{ course.name }}
                    </router-link>
                </n-breadcrumb-item>
                <n-breadcrumb-item v-if="course.year != null" :clickable="false">
                    {{ course.year }} 学年
                </n-breadcrumb-item>
                <n-breadcrumb-item v-if="course.term" :clickable="false">
                    {{ termLabels[course.term] }}
                </n-breadcrumb-item>
            </template>
            <n-breadcrumb-item v-else :clickable="false">{{ label }}阅读</n-breadcrumb-item>
        </n-breadcrumb>
    </div>
</template>

<style scoped>
.reading-breadcrumb {
    white-space: normal;
}
</style>
