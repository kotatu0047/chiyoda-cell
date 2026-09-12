// まだファイルに保存できない編集を見分ける。
//
// 画面の操作（コマンド）ではなく、実際にデータを変える「ミューテーション」で見る。
// 保存できるのは、セルの値・数式・書式と、行や列の増減。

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
  // 画面の見え方だけのもの（ファイルには関係しない）
  'sheet.mutation.empty',
  'sheet.mutation.mark-dirty-filter-change',
])

/** よくある操作の日本語名 */
const LABELS: Record<string, string> = {
  'sheet.mutation.add-worksheet-merge': 'セルの結合',
  'sheet.mutation.remove-worksheet-merge': '結合の解除',
  'sheet.mutation.move-range': 'セルの移動',
  'sheet.mutation.move-rows': '行の移動',
  'sheet.mutation.move-columns': '列の移動',
  'sheet.mutation.reorder-range': '並べ替え',
  'sheet.mutation.set-worksheet-row-height': '行の高さ',
  'sheet.mutation.set-worksheet-row-auto-height': '行の高さ',
  'sheet.mutation.set-worksheet-row-is-auto-height': '行の高さ',
  'sheet.mutation.set-worksheet-col-width': '列の幅',
  'sheet.mutation.set-col-data': '列の設定',
  'sheet.mutation.set-row-data': '行の設定',
  'sheet.mutation.set-col-hidden': '列の非表示',
  'sheet.mutation.set-col-visible': '列の再表示',
  'sheet.mutation.set-row-hidden': '行の非表示',
  'sheet.mutation.set-row-visible': '行の再表示',
  'sheet.mutation.insert-sheet': 'シートの追加',
  'sheet.mutation.remove-sheet': 'シートの削除',
  'sheet.mutation.set-worksheet-name': 'シート名の変更',
  'sheet.mutation.set-worksheet-order': 'シートの並べ替え',
  'sheet.mutation.set-worksheet-hidden': 'シートの非表示',
  'sheet.mutation.set-tab-color': 'シートの色',
  'sheet.mutation.set-frozen': 'ウィンドウ枠の固定',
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

/** セルに触るミューテーションから、触られたセルの位置を取り出す */
export function touchedCells(
  mutationId: string,
  params: unknown,
): { subUnitId: string, cells: [number, number][] } | null {
  if (!params || typeof params !== 'object') return null
  const { subUnitId, cellValue, ranges } = params as {
    subUnitId?: string
    cellValue?: Record<string, Record<string, unknown>>
    ranges?: { startRow: number, endRow: number, startColumn: number, endColumn: number }[]
  }
  if (!subUnitId) return null

  const cells: [number, number][] = []
  if (mutationId === 'sheet.mutation.set-range-values' && cellValue) {
    for (const [row, columns] of Object.entries(cellValue)) {
      for (const col of Object.keys(columns)) cells.push([Number(row), Number(col)])
    }
  }
  // 表示形式は範囲で指定される
  if (mutationId.endsWith('.numfmt') && ranges) {
    for (const range of ranges) {
      for (let row = range.startRow; row <= range.endRow; row++) {
        for (let col = range.startColumn; col <= range.endColumn; col++) cells.push([row, col])
      }
    }
  }
  return cells.length > 0 ? { subUnitId, cells } : null
}
