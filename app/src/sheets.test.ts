// sheets.ts のテスト（`npm test`）。
//
// Univer から届くミューテーションを、保存できる形に正しく変換できるかを確かめる。

import assert from 'node:assert/strict'
import { test } from 'node:test'

import { keyOf, sheetNames, shiftPendingSheetEdits, toSheetChange, type SheetEdit } from './sheets.ts'

function names() {
  return sheetNames([{ name: '画面一覧' }, { name: '旧仕様' }])
}

test('セルの結合と解除', () => {
  const ranges = [{ startRow: 1, endRow: 1, startColumn: 1, endColumn: 3 }]
  const merged = toSheetChange('sheet.mutation.add-worksheet-merge', { subUnitId: 'sheet-0', ranges }, names())
  assert.deepEqual(merged?.sheets, [{ kind: 'merge', sheet: '画面一覧', range: 'B2:D2' }])

  const removed = toSheetChange('sheet.mutation.remove-worksheet-merge', { subUnitId: 'sheet-1', ranges }, names())
  assert.deepEqual(removed?.sheets, [{ kind: 'unmerge', sheet: '旧仕様', range: 'B2:D2' }])
})

test('行の高さは 1 行ずつの指示になる', () => {
  const change = toSheetChange(
    'sheet.mutation.set-worksheet-row-height',
    { subUnitId: 'sheet-0', ranges: [{ startRow: 2, endRow: 3, startColumn: 0, endColumn: 0 }], rowHeight: 48 },
    names(),
  )
  assert.deepEqual(change?.sheets, [
    { kind: 'resize', sheet: '画面一覧', axis: 'row', index: 2, size: 48 },
    { kind: 'resize', sheet: '画面一覧', axis: 'row', index: 3, size: 48 },
  ])
})

test('列ごとに違う幅が指定された場合', () => {
  const change = toSheetChange(
    'sheet.mutation.set-worksheet-col-width',
    {
      subUnitId: 'sheet-0',
      ranges: [{ startRow: 0, endRow: 0, startColumn: 1, endColumn: 2 }],
      colWidth: { 1: 120, 2: null },
    },
    names(),
  )
  assert.deepEqual(change?.sheets, [
    { kind: 'resize', sheet: '画面一覧', axis: 'column', index: 1, size: 120 },
    { kind: 'resize', sheet: '画面一覧', axis: 'column', index: 2, size: null },
  ])
})

test('シートを足すと、後の編集も新しいシートを指せる', () => {
  const sheets = names()
  const change = toSheetChange(
    'sheet.mutation.insert-sheet',
    { index: 1, sheet: { id: 'sheet-new', name: '新しいシート' } },
    sheets,
  )
  assert.deepEqual(change?.workbook, [{ kind: 'addSheet', name: '新しいシート', index: 1 }])
  assert.equal(sheets.byId.get('sheet-new'), '新しいシート')
  assert.deepEqual(sheets.order, ['画面一覧', '新しいシート', '旧仕様'])
})

test('名前を変えると、後の編集は新しい名前を指す', () => {
  const sheets = names()
  const change = toSheetChange(
    'sheet.mutation.set-worksheet-name',
    { subUnitId: 'sheet-1', name: '旧仕様（保存用）' },
    sheets,
  )
  assert.deepEqual(change?.workbook, [{ kind: 'renameSheet', from: '旧仕様', to: '旧仕様（保存用）' }])

  const merged = toSheetChange(
    'sheet.mutation.add-worksheet-merge',
    { subUnitId: 'sheet-1', ranges: [{ startRow: 0, endRow: 0, startColumn: 0, endColumn: 1 }] },
    sheets,
  )
  assert.deepEqual(merged?.sheets, [{ kind: 'merge', sheet: '旧仕様（保存用）', range: 'A1:B1' }])
})

test('シートの並べ替えは、並び全体で指示する', () => {
  const sheets = names()
  const change = toSheetChange('sheet.mutation.set-worksheet-order', { fromOrder: 1, toOrder: 0 }, sheets)
  assert.deepEqual(change?.workbook, [{ kind: 'reorderSheets', names: ['旧仕様', '画面一覧'] }])
})

test('シートを消すと、並びからも消える', () => {
  const sheets = names()
  const change = toSheetChange(
    'sheet.mutation.remove-sheet',
    { subUnitId: 'sheet-1', subUnitName: '旧仕様' },
    sheets,
  )
  assert.deepEqual(change?.workbook, [{ kind: 'removeSheet', name: '旧仕様' }])
  assert.deepEqual(sheets.order, ['画面一覧'])
})

test('行を挿入すると、まだ保存していない結合や高さもずれる', () => {
  const edits = new Map<string, SheetEdit>()
  for (const edit of [
    { kind: 'merge', sheet: '画面一覧', range: 'B5:D5' },
    { kind: 'resize', sheet: '画面一覧', axis: 'row', index: 6, size: 48 },
    { kind: 'resize', sheet: '旧仕様', axis: 'row', index: 6, size: 48 },
  ] as SheetEdit[]) edits.set(keyOf(edit), edit)

  shiftPendingSheetEdits(edits, {
    sheet: '画面一覧',
    shift: { axis: 'row', at: 2, count: 1, insert: true },
  })

  assert.deepEqual([...edits.values()], [
    { kind: 'merge', sheet: '画面一覧', range: 'B6:D6' },
    { kind: 'resize', sheet: '画面一覧', axis: 'row', index: 7, size: 48 },
    { kind: 'resize', sheet: '旧仕様', axis: 'row', index: 6, size: 48 },
  ])
})

test('消えた行にあった結合は捨てる', () => {
  const edits = new Map<string, SheetEdit>()
  const edit: SheetEdit = { kind: 'merge', sheet: '画面一覧', range: 'B5:D5' }
  edits.set(keyOf(edit), edit)

  shiftPendingSheetEdits(edits, {
    sheet: '画面一覧',
    shift: { axis: 'row', at: 4, count: 2, insert: false },
  })

  assert.equal(edits.size, 0)
})

test('27 列目より先も正しい列名になる', () => {
  const change = toSheetChange(
    'sheet.mutation.add-worksheet-merge',
    { subUnitId: 'sheet-0', ranges: [{ startRow: 0, endRow: 0, startColumn: 26, endColumn: 27 }] },
    names(),
  )
  assert.deepEqual(change?.sheets, [{ kind: 'merge', sheet: '画面一覧', range: 'AA1:AB1' }])
})
