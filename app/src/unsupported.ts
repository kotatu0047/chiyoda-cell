// まだファイルに保存できない編集を見分ける。
//
// 画面の操作（コマンド）ではなく、実際にデータを変える「ミューテーション」で見る。
// 保存できるのは、セルの値・数式・書式、行や列の増減、セルの結合と大きさ、シートの操作。

/** 保存できるミューテーション */
const SAVABLE = new Set([
  // セルの値・数式・書式は、すべてこれを通る
  'sheet.mutation.set-range-values',
  'sheet.mutation.set.numfmt',
  'sheet.mutation.remove.numfmt',
  // 行・列の増減
  'sheet.mutation.insert-row',
  'sheet.mutation.remove-rows',
  'sheet.mutation.insert-col',
  'sheet.mutation.remove-col',
  // セルの結合、行の高さ・列の幅
  'sheet.mutation.add-worksheet-merge',
  'sheet.mutation.remove-worksheet-merge',
  'sheet.mutation.set-worksheet-row-height',
  'sheet.mutation.set-worksheet-col-width',
  // 高さの自動調整。指定を消すかどうかとして扱う（計算し直しただけのものは、画面の見え方だけ）
  'sheet.mutation.set-worksheet-row-is-auto-height',
  'sheet.mutation.set-worksheet-row-auto-height',
  // 行・列の非表示
  'sheet.mutation.set-row-hidden',
  'sheet.mutation.set-row-visible',
  'sheet.mutation.set-col-hidden',
  'sheet.mutation.set-col-visible',
  // ウィンドウ枠の固定と、シート見出しの色
  'sheet.mutation.set-frozen',
  'sheet.mutation.set-tab-color',
  // シートそのものの操作
  'sheet.mutation.insert-sheet',
  'sheet.mutation.remove-sheet',
  'sheet.mutation.set-worksheet-name',
  'sheet.mutation.set-worksheet-order',
  'sheet.mutation.set-worksheet-hidden',
  // 画面の見え方だけのもの（ファイルには関係しない）
  'sheet.mutation.empty',
  'sheet.mutation.mark-dirty-filter-change',
  // セルの移動（切り取り・貼り付け）と並べ替え。
  // 値は「変わったセル」として届くので、書式だけこちらで拾う
  'sheet.mutation.move-range',
  'sheet.mutation.reorder-range',
])

/** よくある操作の日本語名 */
const LABELS: Record<string, string> = {
  'sheet.mutation.move-rows': '行の移動',
  'sheet.mutation.move-columns': '列の移動',
  'sheet.mutation.set-col-data': '列の設定',
  'sheet.mutation.set-row-data': '行の設定',
  'sheet.mutation.toggle-gridlines': '目盛線の表示',
  'sheet.mutation.set-gridlines-color': '目盛線の色',
  'sheet.mutation.set-worksheet-default-style': 'シートの既定の書式',
  'sheet.mutation.add-range-protection': 'シートの保護',
  'sheet.mutation.set-worksheet-protection': 'シートの保護',
}

/** その操作は今のところ保存できないか */
export function isUnsavable(mutationId: string): boolean {
  return mutationId.startsWith('sheet.mutation.') && !SAVABLE.has(mutationId)
}

export function labelFor(mutationId: string): string {
  return LABELS[mutationId] ?? mutationId.replace('sheet.mutation.', '')
}

/** 触られたセル（シートごと） */
export interface TouchedCells {
  subUnitId: string
  cells: [number, number][]
}

/**
 * セルに触るミューテーションから、触られたセルの位置を取り出す。
 *
 * セルの移動（切り取り・貼り付け）は、元の場所と先の場所の両方が動くので、
 * シートをまたぐこともある。だから並びで返す。
 */
export function touchedCells(mutationId: string, params: unknown): TouchedCells[] {
  if (!params || typeof params !== 'object') return []
  const { subUnitId, cellValue, ranges, range, from, to } = params as {
    subUnitId?: string
    cellValue?: Record<string, Record<string, unknown>>
    ranges?: Range[]
    range?: Range
    from?: { subUnitId?: string, value?: Record<string, Record<string, unknown>> }
    to?: { subUnitId?: string, value?: Record<string, Record<string, unknown>> }
  }

  switch (mutationId) {
    case 'sheet.mutation.set-range-values':
      return subUnitId && cellValue ? group(subUnitId, fromMatrix(cellValue)) : []

    // 表示形式は範囲で指定される
    case 'sheet.mutation.set.numfmt':
    case 'sheet.mutation.remove.numfmt':
      return subUnitId && ranges ? group(subUnitId, fromRanges(ranges)) : []

    // セルの移動。元の場所は空になり、先の場所に入る
    case 'sheet.mutation.move-range':
      return [
        ...(from?.subUnitId && from.value ? group(from.subUnitId, fromMatrix(from.value)) : []),
        ...(to?.subUnitId && to.value ? group(to.subUnitId, fromMatrix(to.value)) : []),
      ]

    // 並べ替え（範囲の中で行が入れ替わる）
    case 'sheet.mutation.reorder-range':
      return subUnitId && range ? group(subUnitId, fromRanges([range])) : []

    default:
      return []
  }
}

interface Range {
  startRow: number
  endRow: number
  startColumn: number
  endColumn: number
}

function group(subUnitId: string, cells: [number, number][]): TouchedCells[] {
  return cells.length > 0 ? [{ subUnitId, cells }] : []
}

/** `{ "3": { "1": {...} } }` の形（行 → 列）からセルの位置を取り出す */
function fromMatrix(matrix: Record<string, Record<string, unknown>>): [number, number][] {
  const cells: [number, number][] = []
  for (const [row, columns] of Object.entries(matrix)) {
    for (const col of Object.keys(columns)) cells.push([Number(row), Number(col)])
  }
  return cells
}

function fromRanges(ranges: Range[]): [number, number][] {
  const cells: [number, number][] = []
  for (const range of ranges) {
    for (let row = range.startRow; row <= range.endRow; row++) {
      for (let col = range.startColumn; col <= range.endColumn; col++) cells.push([row, col])
    }
  }
  return cells
}
