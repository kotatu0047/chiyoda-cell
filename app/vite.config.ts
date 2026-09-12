import { defineConfig } from 'vite'

// 画面用データは `sier app` / `sier view` が data/ に書き出したものを読む
export default defineConfig({
  publicDir: 'data',
})
