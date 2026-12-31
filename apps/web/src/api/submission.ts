import type { paths } from 'exam-commons-api-client'

import { readerApi } from './archive'

export type SubmissionSource =
    paths['/api/v1/sources']['get']['responses'][200]['content']['application/json']['items'][number]
export type SourceAccess = SubmissionSource['access_level']
export type SubmissionAsset =
    paths['/api/v1/assets']['get']['responses'][200]['content']['application/json']['items'][number]
type UploadTicket =
    paths['/api/v1/assets/upload']['post']['responses'][200]['content']['application/json']

export const sourceAccessLabels: Record<SourceAccess, string> = {
    PUBLIC: '公开访问',
    REGISTERED: '仅注册用户',
    REVIEWER: '仅授权审核人员',
    PRIVATE: '仅所有者及授权人',
}

export const allowedSourceMime = [
    'image/jpeg',
    'image/png',
    'image/gif',
    'image/webp',
    'application/pdf',
    'application/msword',
    'application/vnd.openxmlformats-officedocument.wordprocessingml.document',
]

export type FileUpload = { file: File; uploaded?: { id: string; sha256: string } }

export type SourceResource =
    | { key: number; url: string; registered?: SubmissionAsset }
    | ({ key: number; registered?: SubmissionAsset } & FileUpload)

export async function registerResource(
    resource: SourceResource,
    access: SourceAccess,
    authorized: boolean,
    isActive: () => boolean,
) {
    if (!isActive()) throw new Error('当前会话已变更')
    if (resource.registered) return resource.registered
    if ('url' in resource)
        return readerApi.post<SubmissionAsset>('assets', {
            url: resource.url,
            access_level: access,
        })
    return registerFile(resource, access, authorized, isActive)
}

export async function registerFile(
    resource: FileUpload,
    access: SourceAccess,
    authorized: boolean,
    isActive: () => boolean,
) {
    if (!isActive()) throw new Error('当前会话已变更')
    const file = resource.file
    if (!resource.uploaded) {
        const digest = await crypto.subtle.digest('SHA-256', await file.arrayBuffer())
        const sha256 = Array.from(new Uint8Array(digest), (byte) =>
            byte.toString(16).padStart(2, '0'),
        ).join('')
        if (!isActive()) throw new Error('当前会话已变更')
        const ticket = await readerApi.post<UploadTicket>('assets/upload')
        if (!isActive()) throw new Error('当前会话已变更')
        const response = await fetch(ticket.signed_url, {
            method: 'PUT',
            body: file,
            headers: { 'Content-Type': file.type },
            credentials: 'omit',
        })
        if (!response.ok) throw new Error(`文件直传失败（${response.status}）：${file.name}`)
        resource.uploaded = { id: ticket.upload_id, sha256 }
    }
    if (!isActive()) throw new Error('当前会话已变更')
    return readerApi.post<SubmissionAsset>('assets', {
        upload_id: resource.uploaded.id,
        share_authorized: authorized,
        access_level: access,
        filename: file.name,
        mime_type: file.type,
        size: file.size,
        sha256: resource.uploaded.sha256,
    })
}
