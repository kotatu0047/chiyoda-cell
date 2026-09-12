// 画面でのシートまわりの操作を、保存できる形（Rust 側の SheetEdit / WorkbookEdit）に変換する。
//
// ここでも、コマンドではなく実際にデータを変える「ミューテーション」を見る。
// セルの結合・行の高さ・列の幅は SheetEdit、シートそのものの増減や名前は WorkbookEdit。

import type { StructuralEdit } from './structural'

/** セルの結合、行の高さ・列の幅（Rust 側の SheetEdit と同じ形） */
export type SheetEdit =
  | { kind: 'merge', sheet: string, range: string }
  | { kind: 'unmerge', sheet: string, range: string }
  | { kind: 'resize', sheet: string, axis: 'row' | 'column', index: number, size: number | null }

/** シートの追加・削除・名前の変更・並べ替え（Rust 側の WorkbookEdit と同じ形） */
export type WorkbookEdit =
  | { kind: 'addSheet', name: string, index: number | null }
  | { kind: 'removeSheet', name: string }
  | { kind: 'renameSheet', from: string, to: string }
  | { kind: 'reorderSheets', names: string[] }

interface Range {
  startRow: number
  endRow: number
  startColumn: number
  endColumn: number
}

/** シートの並びと名前。追加や名前の変更を追いかけるために持っておく */
export interface SheetNames {
  /** Univer の subUnitId → 今の名前 */
  byId: Map<string, string>
  /** 画面に並んでいる順の名前 */
  order: string[]
}

export function sheetNames(sheets: { name: string }[]): SheetNames {
  return {
    byId: new Map(sheets.map((sheet, index) => [`sheet-${index}`, sheet.name])),
    order: sheets.map(sheet => sheet.name),
  }
}

/** シートまわりの操作を拾った結果 */
export interface SheetChange {
  sheets: SheetEdit[]
  workbook: WorkbookEdit[]
}

/**
 * シートまわりのミューテーションなら、保存できる形にして返す。
 *
 * `names` は、追加や名前の変更に合わせて書き換える（後から来る編集が新しい名前を指すため）。
 */
export function toSheetChange(
  id: string,
  params: unknown,
  names: SheetNames,
): SheetChange | null {
  if (!params || typeof params !== 'object') return null
  const value = params as {
    subUnitId?: string
    ranges?: Range[]
    rowHeight?: number | Record<string, number | null>
    colWidth?: number | Record<string, number | null>
    name?: string
    subUnitName?: string
    index?: number
    sheet?: { id?: string, name?: string }
    fromOrder?: number
    toOrder?: number
  }
  const sheet = value.subUnitId ? names.byId.get(value.subUnitId) : undefined

  switch (id) {
    case 'sheet.mutation.add-worksheet-merge':
    case 'sheet.mutation.remove-worksheet-merge': {
      if (!sheet || !value.ranges) return null
      const kind = id.includes('remove') ? 'unmerge' : 'merge'
      return {
        sheets: value.ranges.map(range => ({ kind, sheet, range: rangeRef(range) })),
        workbook: [],
      }
    }

    case 'sheet.mutation.set-worksheet-row-height':
      if (!sheet || !value.ranges) return null
      return { sheets: resizes(sheet, 'row', value.ranges, value.rowHeight), workbook: [] }

    case 'sheet.mutation.set-worksheet-col-width':
      if (!sheet || !value.ranges) return null
      return { sheets: resizes(sheet, 'column', value.ranges, value.colWidth), workbook: [] }

    case 'sheet.mutation.insert-sheet': {
      const added = value.sheet
      if (!added?.id || !added.name) return null
      const index = value.index ?? names.order.length
      names.byId.set(added.id, added.name)
      names.order.splice(index, 0, added.name)
      return { sheets: [], workbook: [{ kind: 'addSheet', name: added.name, index }] }
    }

    case 'sheet.mutation.remove-sheet': {
      const name = sheet ?? value.subUnitName
      if (!name) return null
      if (value.subUnitId) names.byId.delete(value.subUnitId)
      names.order = names.order.filter(n => n !== name)
      return { sheets: [], workbook: [{ kind: 'removeSheet', name }] }
    }

    case 'sheet.mutation.set-worksheet-name': {
      if (!sheet || !value.name || !value.subUnitId) return null
      names.byId.set(value.subUnitId, value.name)
      names.order = names.order.map(n => (n === sheet ? value.name! : n))
      return { sheets: [], workbook: [{ kind: 'renameSheet', from: sheet, to: value.name }] }
    }

    case 'sheet.mutation.set-worksheet-order': {
      const { fromOrder, toOrder } = value
      if (fromOrder === undefined || toOrder === undefined) return null
      const [moved] = names.order.splice(fromOrder, 1)
      if (moved === undefined) return null
      names.order.splice(toOrder, 0, moved)
      return { sheets: [], workbook: [{ kind: 'reorderSheets', names: [...names.order] }] }
    }

    default:
      return null
  }
}

/** 範囲ごとの大きさの指定を、1 行（1 列）ずつの指示に分ける */
function resizes(
  sheet: string,
  axis: 'row' | 'column',
  ranges: Range[],
  size: number | Record<string, number | null> | undefined,
): SheetEdit[] {
  const edits: SheetEdit[] = []
  for (const range of ranges) {
    const [first, last] = axis === 'row'
      ? [range.startRow, range.endRow]
      : [range.startColumn, range.endColumn]
    for (let index = first; index <= last; index++) {
      // 数のときは範囲ぜんぶが同じ大きさ、表のときは 1 つずつ指定されている
      const value = typeof size === 'number' ? size : size?.[String(index)]
      edits.push({ kind: 'resize', sheet, axis, index, size: value ?? null })
    }
  }
  return edits
}

/**
 * まだ保存していないシートの編集を、行・列の増減に合わせてずらす。
 *
 * セルの編集（`shiftPendingEdits`）と同じ考え方で、消えた行にあったものは捨てる。
 */
export function shiftPendingSheetEdits(edits: Map<string, SheetEdit>, edit: StructuralEdit) {
  const { axis, at, count, insert } = edit.shift
  const moved = new Map<string, SheetEdit>()

  for (const pending of edits.values()) {
    if (pending.sheet !== edit.sheet) {
      moved.set(keyOf(pending), pending)
      continue
    }
    const shifted = shiftEdit(pending, axis, at, count, insert)
    if (shifted) moved.set(keyOf(shifted), shifted)
  }

  edits.clear()
  for (const [key, value] of moved) edits.set(key, value)
}

function shiftEdit(
  edit: SheetEdit,
  axis: 'row' | 'column',
  at: number,
  count: number,
  insert: boolean,
): SheetEdit | null {
  if (edit.kind === 'resize') {
    if (edit.axis !== axis) return edit
    const index = shiftIndex(edit.index, at, count, insert)
    return index === null ? null : { ...edit, index }
  }
  const range = parseRange(edit.range)
  if (!range) return edit
  const [first, last] = axis === 'row'
    ? [range.startRow, range.endRow]
    : [range.startColumn, range.endColumn]
  const start = shiftIndex(first, at, count, insert)
  const end = shiftIndex(last, at, count, insert)
  // 端が消えた結合は、そのまま残すと別の場所を指してしまうので捨てる
  if (start === null || end === null || end < start) return null
  const next = axis === 'row'
    ? { ...range, startRow: start, endRow: end }
    : { ...range, startColumn: start, endColumn: end }
  return { ...edit, range: rangeRef(next) }
}

function shiftIndex(index: number, at: number, count: number, insert: boolean): number | null {
  if (insert) return index >= at ? index + count : index
  if (index < at) return index
  if (index < at + count) return null
  return index - count
}

/** 同じ場所への指示は 1 つにまとめる（何度もつまんで動かしたときのため） */
export function keyOf(edit: SheetEdit): string {
  return edit.kind === 'resize'
    ? `resize,${edit.sheet},${edit.axis},${edit.index}`
    : `merge,${edit.sheet},${edit.range}`
}

/** `{startRow:0,...}` → `A1:C3` */
export function rangeRef(range: Range): string {
  return `${cellRef(range.startRow, range.startColumn)}:${cellRef(range.endRow, range.endColumn)}`
}

function cellRef(row: number, col: number): string {
  let letters = ''
  for (let rest = col; rest >= 0; rest = Math.floor(rest / 26) - 1) {
    letters = String.fromCharCode(65 + (rest % 26)) + letters
  }
  return `${letters}${row + 1}`
}

function parseRange(text: string): Range | null {
  const parts = text.split(':')
  const first = parseCell(parts[0])
  const last = parseCell(parts[1] ?? parts[0])
  if (!first || !last) return null
  return {
    startRow: first.row,
    endRow: last.row,
    startColumn: first.col,
    endColumn: last.col,
  }
}

function parseCell(text: string): { row: number, col: number } | null {
  const match = /^([A-Z]+)(\d+)$/.exec(text)
  if (!match) return null
  let col = 0
  for (const letter of match[1]) col = col * 26 + (letter.charCodeAt(0) - 64)
  return { row: Number(match[2]) - 1, col: col - 1 }
}
