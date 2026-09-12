// まだファイルに保存できない編集を見分ける。
//
// 保存できるのはセルの値（と数式）だけ。行の挿入や書式の変更は、
// 画面では変わって見えても保存されないので、気づけるようにしておく。

/** 保存できる（値が変わる）操作 */
const SAVABLE = new Set([
  'sheet.command.set-range-values',
  'sheet.command.clear-selection-content',
  'sheet.command.auto-fill',
  'sheet.command.copy-down',
  'sheet.command.copy-right',
  'sheet.command.refill',
  'sheet.command.append-row',
])

/** よくある操作の日本語名。載っていないものは ID をそのまま出す */
const LABELS: Record<string, string> = {
  'sheet.command.insert-row': '行の挿入',
  'sheet.command.insert-row-before': '行の挿入',
  'sheet.command.insert-row-after': '行の挿入',
  'sheet.command.insert-multi-rows-above': '行の挿入',
  'sheet.command.insert-multi-rows-after': '行の挿入',
  'sheet.command.remove-row': '行の削除',
  'sheet.command.insert-col': '列の挿入',
  'sheet.command.insert-col-before': '列の挿入',
  'sheet.command.insert-col-after': '列の挿入',
  'sheet.command.remove-col': '列の削除',
  'sheet.command.move-range': 'セルの移動',
  'sheet.command.move-rows': '行の移動',
  'sheet.command.move-cols': '列の移動',
  'sheet.command.add-worksheet-merge': 'セルの結合',
  'sheet.command.add-worksheet-merge-all': 'セルの結合',
  'sheet.command.remove-worksheet-merge': '結合の解除',
  'sheet.command.set-style': '書式の変更',
  'sheet.command.set-range-bold': '書式の変更',
  'sheet.command.set-range-italic': '書式の変更',
  'sheet.command.set-border-position': '罫線の変更',
  'sheet.command.set-worksheet-row-height': '行の高さ',
  'sheet.command.set-worksheet-col-width': '列の幅',
  'sheet.command.delta-row-height': '行の高さ',
  'sheet.command.delta-column-width': '列の幅',
  'sheet.command.insert-sheet': 'シートの追加',
  'sheet.command.remove-sheet': 'シートの削除',
  'sheet.command.copy-sheet': 'シートの複製',
  'sheet.command.set-worksheet-name': 'シート名の変更',
  'sheet.command.clear-selection-format': '書式の消去',
  'sheet.command.clear-selection-all': 'すべて消去',
  'sheet.command.delete-range-move-left': 'セルの削除',
  'sheet.command.delete-range-move-up': 'セルの削除',
  'sheet.command.insert-range-move-down': 'セルの挿入',
  'sheet.command.insert-range-move-right': 'セルの挿入',
}

/** その操作は今のところ保存できないか */
export function isUnsavable(commandId: string): boolean {
  return commandId.startsWith('sheet.command.') && !SAVABLE.has(commandId)
}

export function labelFor(commandId: string): string {
  return LABELS[commandId] ?? commandId.replace('sheet.command.', '')
}
