// 画面での行・列の増減を、保存できる形（Rust 側の StructuralEdit）に変換する。
//
// コマンド（`sheet.command.*`）ではなく、実際にデータを変える「ミューテーション」を見る。
// 元に戻す操作も同じ仕組みを通るので、取りこぼしにくい。

import type { CellEdit } from './source'

export interface StructuralEdit {
  sheet: string
  shift: {
    axis: 'row' | 'column'
    at: number
    count: number
    insert: boolean
  }
}

interface Range {
  startRow: number
  endRow: number
  startColumn: number
  endColumn: number
}

const MUTATIONS: Record<string, { axis: 'row' | 'column', insert: boolean }> = {
  'sheet.mutation.insert-row': { axis: 'row', insert: true },
  'sheet.mutation.remove-rows': { axis: 'row', insert: false },
  'sheet.mutation.insert-col': { axis: 'column', insert: true },
  'sheet.mutation.remove-col': { axis: 'column', insert: false },
}

/** 行・列の増減なら、保存できる形にして返す */
export function toStructuralEdit(
  id: string,
  params: unknown,
  sheetName: (subUnitId: string) => string | undefined,
): StructuralEdit | null {
  const kind = MUTATIONS[id]
  if (!kind || !params || typeof params !== 'object') return null

  const { subUnitId, range } = params as { subUnitId?: string, range?: Range }
  if (!subUnitId || !range) return null
  const sheet = sheetName(subUnitId)
  if (!sheet) return null

  const [at, end] = kind.axis === 'row'
    ? [range.startRow, range.endRow]
    : [range.startColumn, range.endColumn]
  return {
    sheet,
    shift: { axis: kind.axis, at, count: end - at + 1, insert: kind.insert },
  }
}

/**
 * まだ保存していないセルの編集を、行・列の増減に合わせてずらす。
 *
 * 例えば「B5 を書き換えた後に 3 行目を挿入」した場合、保存するときの B5 は B6 になっている。
 */
export function shiftPendingEdits(edits: Map<string, CellEdit>, edit: StructuralEdit) {
  const { axis, at, count, insert } = edit.shift
  const moved = new Map<string, CellEdit>()

  for (const cell of edits.values()) {
    if (cell.sheet !== edit.sheet) {
      moved.set(key(cell), cell)
      continue
    }
    const index = axis === 'row' ? cell.row : cell.col
    const next = shiftIndex(index, at, count, insert)
    if (next === null) continue // 消えた行・列の上にあった編集は捨てる

    const shifted = axis === 'row' ? { ...cell, row: next } : { ...cell, col: next }
    moved.set(key(shifted), shifted)
  }

  edits.clear()
  for (const [k, v] of moved) edits.set(k, v)
}

function shiftIndex(index: number, at: number, count: number, insert: boolean): number | null {
  if (insert) return index >= at ? index + count : index
  if (index < at) return index
  if (index < at + count) return null
  return index - count
}

function key(cell: CellEdit): string {
  return `${cell.sheet},${cell.row},${cell.col}`
}
