import { fileURLToPath } from 'node:url'

import vue from '@vitejs/plugin-vue'
import { defineConfig, loadEnv } from 'vite'

import { isPublicSupabaseKey } from './src/api/publicKey.ts'

export default defineConfig({
    plugins: [
        vue(),
        {
            name: 'public-supabase-env',
            config(_, { command, mode, isPreview }) {
                const env = loadEnv(mode, fileURLToPath(new URL('../..', import.meta.url)), [
                    'SUPABASE_URL',
                    'SUPABASE_PUBLISHABLE_KEY',
                ])
                const localUrl = command === 'serve' && !isPreview ? 'http://127.0.0.1:54321' : ''
                const url = env.SUPABASE_URL || localUrl
                const key = env.SUPABASE_PUBLISHABLE_KEY || ''
                if (key && !isPublicSupabaseKey(key)) {
                    throw new Error(
                        'The frontend Supabase key must be a publishable or legacy anon key.',
                    )
                }
                return {
                    define: {
                        'import.meta.env.SUPABASE_URL': JSON.stringify(url),
                        'import.meta.env.SUPABASE_PUBLISHABLE_KEY': JSON.stringify(key),
                    },
                }
            },
        },
    ],
    server: {
        host: '127.0.0.1',
        port: 5173,
        strictPort: true,
        proxy: {
            '/api/v1': 'http://127.0.0.1:3000',
            '/.well-known/oauth-protected-resource/mcp': 'http://127.0.0.1:3000',
            '^/api/daily-picture(?:\\?|$)': {
                target: 'https://tide-api.moreless.io',
                changeOrigin: true,
                rewrite: (path) => path.replace('/api/daily-picture', '/v1/dailypics'),
            },
        },
    },
})
