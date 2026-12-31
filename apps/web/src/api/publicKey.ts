export function isPublicSupabaseKey(value: string) {
    if (value.startsWith('sb_publishable_')) return true
    try {
        const payload = value.split('.')[1]
        return (
            !!payload &&
            JSON.parse(atob(payload.replace(/-/g, '+').replace(/_/g, '/'))).role === 'anon'
        )
    } catch {
        return false
    }
}
