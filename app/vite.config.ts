import { defineConfig } from 'vite'

// 表示用データ（JSON）は Rust の preview で test-output/ に書き出したものを読む
export default defineConfig({
  publicDir: '../test-output',
})
