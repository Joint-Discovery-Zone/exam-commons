export const examScope = (owner: string, selfTest: string) =>
    `exam-commons:self-test:${owner}:${selfTest}`

export function readSession(key: string) {
    try {
        return sessionStorage.getItem(key)
    } catch {
        return null
    }
}

export function writeSession(key: string, value: string | null) {
    try {
        if (value === null) sessionStorage.removeItem(key)
        else sessionStorage.setItem(key, value)
        return true
    } catch {
        return false
    }
}

// Hold from snapshot read through the last write, not just during a particular PUT.
export function acquireExam(scope: string): Promise<(() => void) | null> {
    if (!navigator.locks) return Promise.resolve(() => {})
    return new Promise((resolve, reject) => {
        void navigator.locks
            .request(scope, { ifAvailable: true }, (lock) => {
                if (!lock) return resolve(null)
                return new Promise<void>((release) => resolve(release))
            })
            .catch(reject)
    })
}
