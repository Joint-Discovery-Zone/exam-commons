import {
    isAuthError,
    isAuthRetryableFetchError,
    isAuthSessionMissingError,
    isAuthWeakPasswordError,
} from '@supabase/supabase-js'

export const actionLabels = {
    login: '登录',
    emailLogin: '发送登录邮件',
    emailCode: '验证并登录',
    signup: '注册',
    forgot: '发送重置邮件',
    recover: '保存新密码',
    email: '更改登录邮箱',
    password: '更改密码',
    reauthenticate: '发送验证码',
    otherSessions: '退出其他设备',
}

export function authErrorMessage(cause: unknown, action: keyof typeof actionLabels) {
    const fallback = `${actionLabels[action]}失败，请稍后重试。`
    if (!isAuthError(cause)) return fallback

    if (isAuthWeakPasswordError(cause)) {
        const suggestions = []
        if (cause.reasons.includes('length')) suggestions.push('增加密码长度')
        if (cause.reasons.includes('characters')) suggestions.push('混用大小写字母、数字和符号')
        if (cause.reasons.includes('pwned')) suggestions.push('不要使用已泄露的密码')
        if (suggestions.length) return `密码不符合安全要求，请${suggestions.join('，并')}。`
    }
    if (isAuthSessionMissingError(cause)) {
        return action === 'recover'
            ? '重置会话已失效，请重新申请密码重置邮件。'
            : '登录会话已失效，请重新登录。'
    }
    if (isAuthRetryableFetchError(cause)) {
        return cause.status === 0
            ? '无法连接身份验证服务，请检查网络后重试。'
            : '身份验证服务暂不可用，请稍后重试。'
    }

    switch (cause.code) {
        case 'invalid_credentials':
        case 'user_not_found':
            return action === 'login' ? '邮箱或密码不正确，请检查后重试。' : fallback
        case 'email_not_confirmed':
            return '邮箱尚未验证，请查收确认邮件并打开链接后再登录。'
        case 'user_already_exists':
        case 'email_exists':
            if (action === 'signup') return '此邮箱已注册，请直接登录或找回密码。'
            return action === 'email' ? '此邮箱已被使用，请换一个邮箱地址。' : fallback
        case 'email_address_invalid':
            return '此邮箱地址不可用，请换一个邮箱地址。'
        case 'email_address_not_authorized':
            return '目前无法向此邮箱发送验证或重置邮件，请更换邮箱或联系站点管理员。'
        case 'weak_password':
            return '密码不符合安全要求，请换一个更强的密码。'
        case 'signup_disabled':
            return '目前暂不开放新用户注册。'
        case 'email_provider_disabled':
            return '目前未开放邮箱密码登录或注册。'
        case 'user_banned':
            return '此账户已被停用，如有疑问请联系站点管理员。'
        case 'captcha_failed':
            return '人机验证未通过，请完成新的验证后重试。'
        case 'over_email_send_rate_limit':
            return '邮件发送过于频繁，请稍后再试。'
        case 'over_request_rate_limit':
            return '操作过于频繁，请等待几分钟后再试。'
        case 'validation_failed':
            return '提交的信息格式有误，请检查后重试。'
        case 'request_timeout':
            return '请求超时，请稍后重试。'
        case 'same_password':
            return '新密码不能与旧密码相同。'
        case 'current_password_required':
            return '请输入当前密码。'
        case 'current_password_mismatch':
            return '当前密码不正确，请重试。'
        case 'reauthentication_needed':
        case 'reauth_nonce_missing':
            return '修改密码前需要验证身份，请发送并填写验证码。'
        case 'reauthentication_not_valid':
        case 'otp_expired':
            return '验证码不正确或已过期，请检查或重新发送。'
        case 'session_expired':
            return action === 'recover'
                ? '重置会话已过期，请重新申请密码重置邮件。'
                : '登录会话已过期，请重新登录。'
        default:
            return cause.status === 429 ? '操作过于频繁，请等待几分钟后再试。' : fallback
    }
}
