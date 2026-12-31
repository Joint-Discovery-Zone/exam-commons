interface TurnstileOptions {
    sitekey: string
    action: string
    size: 'flexible' | 'compact'
    appearance: 'interaction-only'
    retry: 'never'
    'response-field': false
    'refresh-expired': 'auto'
    'refresh-timeout': 'manual'
    callback: (token: string) => void
    'error-callback': () => boolean
    'expired-callback': () => void
    'timeout-callback': () => void
}

interface Turnstile {
    ready(callback: () => void): void
    render(container: HTMLElement, options: TurnstileOptions): string
    reset(widgetId: string): void
    remove(widgetId: string): void
}

let loading: Promise<Turnstile> | undefined

export function loadTurnstile() {
    return (loading ??= new Promise<Turnstile>((resolve, reject) => {
        const script = document.createElement('script')
        script.src = 'https://challenges.cloudflare.com/turnstile/v0/api.js?render=explicit'
        // The script is injected on demand; turnstile.ready() requires no async/defer attributes.
        script.async = false

        function fail() {
            window.clearTimeout(timeout)
            script.onload = null
            script.onerror = null
            script.remove()
            loading = undefined
            reject(new Error('Turnstile could not be loaded.'))
        }

        const timeout = window.setTimeout(fail, 15_000)
        script.onerror = fail
        script.onload = () => {
            const turnstile = (window as Window & { turnstile?: Turnstile }).turnstile
            if (!turnstile) return fail()
            turnstile.ready(() => {
                window.clearTimeout(timeout)
                resolve(turnstile)
            })
        }
        document.head.append(script)
    }))
}
