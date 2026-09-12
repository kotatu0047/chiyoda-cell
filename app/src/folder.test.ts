// folder.ts のうち、画面を作らずに確かめられる部分のテスト。

import assert from 'node:assert/strict'
import { test } from 'node:test'

import { isCurrent, type FileEntry } from './folder.ts'

function file(path: string, name: string): FileEntry {
  return { path, name, kind: 'sier', size: 0, modified: '' }
}

test('開いているファイルは、場所が同じなら見分けられる', () => {
  const entry = file('/共有/設計書.sier', '設計書.sier')
  assert.equal(isCurrent(entry, '/共有/設計書.sier'), true)
  assert.equal(isCurrent(entry, '/別の場所/設計書.sier'), true, '名前が同じなら同じ扱い（確認用）')
  assert.equal(isCurrent(entry, '/共有/別の本.sier'), false)
})

test('Windows の区切り文字でも名前を取り出せる', () => {
  const entry = file('C:\\共有\\設計書.sier', '設計書.sier')
  assert.equal(isCurrent(entry, 'C:\\共有\\設計書.sier'), true)
})

test('何も開いていなければ、どれも「今開いている」ではない', () => {
  assert.equal(isCurrent(file('/共有/設計書.sier', '設計書.sier'), ''), false)
})
