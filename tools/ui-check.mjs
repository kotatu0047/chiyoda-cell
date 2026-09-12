#!/usr/bin/env node
// 画面（app）の点検を、人が触らずに走らせる。
//
// Vite の開発サーバに `?probe=1` を付けてヘッドレスの Chrome で開き、
// `app/src/probe.ts` が書き出した結果（#probe の JSON）を読んで合否を出す。
// WSL からは Windows の Chrome を使う（Linux 側にブラウザが無いため）。
//
//     npm run dev                  # 別の端末で
//     node tools/ui-check.mjs      # 既定は http://localhost:5173/?probe=1
//     node tools/ui-check.mjs http://localhost:5174/

import { execFile } from 'node:child_process'
import { access, constants } from 'node:fs/promises'
import { promisify } from 'node:util'

const run = promisify(execFile)

const CHROME = [
  '/mnt/c/Program Files/Google/Chrome/Application/chrome.exe',
  '/mnt/c/Program Files (x86)/Google/Chrome/Application/chrome.exe',
  '/usr/bin/google-chrome',
  '/usr/bin/chromium',
]

async function chromePath() {
  for (const path of CHROME) {
    try {
      await access(path, constants.X_OK)
      return path
    } catch {
      // 次の候補へ
    }
  }
  throw new Error('Chrome が見つかりません（tools/ui-check.mjs の CHROME を見てください）')
}

/** ページを開いて、できあがった DOM を文字列で返す */
async function dumpDom(url) {
  const chrome = await chromePath()
  // 作業用のフォルダは渡さない（WSL の道のりは Windows の Chrome が読めないため）
  const { stdout } = await run(chrome, [
    '--headless=new',
    '--disable-gpu',
    '--virtual-time-budget=20000',
    '--dump-dom',
    url,
  ], { maxBuffer: 64 * 1024 * 1024 })
  return stdout
}

/** `<pre id="probe" …>[…]</pre>` の中身を取り出す */
function extractResults(dom) {
  const match = /<pre id="probe"[^>]*>([\s\S]*?)<\/pre>/.exec(dom)
  if (!match) return null
  const text = match[1]
    .replaceAll('&quot;', '"')
    .replaceAll('&lt;', '<')
    .replaceAll('&gt;', '>')
    .replaceAll('&amp;', '&')
  return JSON.parse(text)
}

const base = process.argv[2] ?? 'http://localhost:5173/'
const url = new URL(base)
url.searchParams.set('probe', '1')

const dom = await dumpDom(url.toString())
const results = extractResults(dom)
if (!results) {
  console.error('点検の結果が見つかりません。開発サーバ（npm run dev）は動いていますか？')
  process.exit(2)
}

let failed = 0
for (const { name, ok, detail } of results) {
  console.log(`${ok ? '  ok  ' : '失敗  '}${name}${ok ? '' : `　… ${detail}`}`)
  if (!ok) failed += 1
}
console.log(`${results.length} 件中 ${results.length - failed} 件が期待どおりでした`)
process.exit(failed === 0 ? 0 : 1)
