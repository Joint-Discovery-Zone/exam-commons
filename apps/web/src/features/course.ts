import { shallowRef, watch } from 'vue'

import type { Course, CourseTerm } from 'exam-commons-api-client'

import { readerApi } from '../api/archive'

export const termLabels: Record<CourseTerm, string> = { Spring: '春季学期', Fall: '秋季学期' }

export function coursePeriod(course: Course) {
    return [course.year && `${course.year} 学年`, course.term && termLabels[course.term]]
        .filter(Boolean)
        .join('')
}

export function courseLabel(course: Course) {
    return [course.name, course.code, coursePeriod(course)].filter(Boolean).join(' · ')
}

export function useCourse(id: () => string | null | undefined) {
    const course = shallowRef<Course>()
    watch(
        id,
        async (value, _, cleanup) => {
            course.value = undefined
            if (!value) return
            let active = true
            cleanup(() => {
                active = false
            })
            const found = await readerApi
                .get<Course>('courses/' + encodeURIComponent(value))
                .catch(() => undefined)
            if (active) course.value = found
        },
        { immediate: true },
    )
    return course
}
