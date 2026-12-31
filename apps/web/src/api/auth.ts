import { createClient } from '@supabase/supabase-js'
import type { Session } from '@supabase/supabase-js'
import { computed, shallowRef } from 'vue'

import { isPublicSupabaseKey } from './publicKey'

const url = import.meta.env.SUPABASE_URL as string | undefined
const key = import.meta.env.SUPABASE_PUBLISHABLE_KEY as string | undefined

export const auth = url && key && isPublicSupabaseKey(key) ? createClient(url, key).auth : null
const currentSession = shallowRef<Session | null>(null)
export const userId = computed(() => currentSession.value?.user.id)
export const userEmail = computed(() => currentSession.value?.user.email)
export const accessToken = () => currentSession.value?.access_token
export const recovery = shallowRef(false)
export const authReady = auth
    ? new Promise<void>((resolve) => {
          auth.onAuthStateChange((event, session) => {
              currentSession.value = session
              if (event === 'PASSWORD_RECOVERY') recovery.value = true
              if (!session) recovery.value = false
              resolve()
          })
      })
    : Promise.resolve()
