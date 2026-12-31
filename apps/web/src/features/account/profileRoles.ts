import type { Profile } from 'exam-commons-api-client'

export const profileRoles: Record<Profile['role'], string> = {
    MEMBER: '成员',
    REVIEWER: '审核员',
    ADMIN: '管理员',
}
