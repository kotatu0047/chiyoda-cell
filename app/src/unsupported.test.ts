// unsupported.ts のテスト。どの操作を保存できると見なすかは、間違えると黙って失われるので大事。

import assert from 'node:assert/strict'
import { test } from 'node:test'

import { isUnsavable, labelFor, touchedCells } from './unsupported.ts'

test('保存できる操作は警告しない', () => {
  for (const id of [
    'sheet.mutation.set-range-values',
    'sheet.mutation.insert-row',
    'sheet.mutation.add-worksheet-merge',
    'sheet.mutation.set-worksheet-row-height',
    'sheet.mutation.set-row-hidden',
    'sheet.mutation.set-frozen',
    'sheet.mutation.set-tab-color',
    'sheet.mutation.insert-sheet',
    'sheet.mutation.move-range',
    'sheet.mutation.reorder-range',
  ]) {
    assert.equal(isUnsavable(id), false, id)
  }
})

test('まだ保存できない操作は、日本語の名前で警告する', () => {
  assert.equal(isUnsavable('sheet.mutation.move-rows'), true)
  assert.equal(labelFor('sheet.mutation.move-rows'), '行の移動')
  assert.equal(isUnsavable('sheet.mutation.set-worksheet-protection'), true)
})

test('シート以外のミューテーションは、そもそも見ない', () => {
  assert.equal(isUnsavable('doc.mutation.rich-text-editing'), false)
})

test('値の書き換えから、触られたセルが分かる', () => {
  const touched = touchedCells('sheet.mutation.set-range-values', {
    subUnitId: 'sheet-0',
    cellValue: { 3: { 1: { v: 'あ' }, 2: { v: 'い' } } },
  })
  assert.deepEqual(touched, [{ subUnitId: 'sheet-0', cells: [[3, 1], [3, 2]] }])
})

test('セルの移動は、元の場所と先の場所の両方が触られる', () => {
  const touched = touchedCells('sheet.mutation.move-range', {
    from: { subUnitId: 'sheet-0', value: { 0: { 0: { v: 'あ' } } } },
    to: { subUnitId: 'sheet-1', value: { 5: { 2: { v: 'あ' } } } },
  })
  assert.deepEqual(touched, [
    { subUnitId: 'sheet-0', cells: [[0, 0]] },
    { subUnitId: 'sheet-1', cells: [[5, 2]] },
  ])
})

test('並べ替えは、その範囲ぜんぶが触られる', () => {
  const touched = touchedCells('sheet.mutation.reorder-range', {
    subUnitId: 'sheet-0',
    range: { startRow: 1, endRow: 2, startColumn: 0, endColumn: 1 },
  })
  assert.deepEqual(touched, [{
    subUnitId: 'sheet-0',
    cells: [[1, 0], [1, 1], [2, 0], [2, 1]],
  }])
})

test('表示形式は範囲で届く', () => {
  const touched = touchedCells('sheet.mutation.set.numfmt', {
    subUnitId: 'sheet-0',
    ranges: [{ startRow: 0, endRow: 0, startColumn: 0, endColumn: 2 }],
  })
  assert.deepEqual(touched[0].cells, [[0, 0], [0, 1], [0, 2]])
})

test('関係のないミューテーションでは何も返さない', () => {
  assert.deepEqual(touchedCells('sheet.mutation.set-frozen', { subUnitId: 'sheet-0' }), [])
  assert.deepEqual(touchedCells('sheet.mutation.set-range-values', null), [])
})
