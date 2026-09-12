// 表示用データ（と差分）から、Univer のワークブックを組み立てる。

import type { IStyleData, IWorkbookData, IWorksheetData } from '@univerjs/core'
import { BooleanNumber, LocaleType } from '@univerjs/core'
import type { WorkbookDiff } from './diff'
import { styleId, toStyleData } from './styles'
import type { SheetView, ViewData } from './view'

/** 変更を強調するときの背景色 */
const HIGHLIGHT = {
  changed: '#fff3b0',
  added: '#cdf0d5',
}

export function sheetId(index: number): string {
  return `sheet-${index}`
}

export function toWorkbookData(view: ViewData, diff: WorkbookDiff | null): Partial<IWorkbookData> {
  const styles: Record<string, IStyleData> = Object.fromEntries(
    view.styles.map((style, index) => [styleId(index), toStyleData(style)]),
  )

  /** もとの書式に背景色だけを足した書式を用意して、その ID を返す */
  const highlighted = (base: number, kind: keyof typeof HIGHLIGHT): string => {
    const id = `${styleId(base)}!${kind}`
    styles[id] ??= { ...styles[styleId(base)], bg: { rgb: HIGHLIGHT[kind] } }
    return id
  }

  const sheets: Record<string, Partial<IWorksheetData>> = {}
  view.sheets.forEach((sheet, index) => {
    const sheetDiff = diff?.sheets.find(s => s.name === sheet.name)
    sheets[sheetId(index)] = toWorksheetData(sheet, sheetId(index), sheetDiff?.changedCells, highlighted)
  })

  return {
    id: 'workbook',
    name: 'chiyoda',
    locale: LocaleType.JA_JP,
    styles,
    sheetOrder: Object.keys(sheets),
    sheets,
  }
}

type Highlighter = (base: number, kind: keyof typeof HIGHLIGHT) => string

function toWorksheetData(
  sheet: SheetView,
  id: string,
  changedCells: WorkbookDiff['sheets'][number]['changedCells'] | undefined,
  highlighted: Highlighter,
): Partial<IWorksheetData> {
  const highlight = new Map<string, keyof typeof HIGHLIGHT>()
  for (const cell of changedCells ?? []) {
    highlight.set(`${cell.row},${cell.col}`, cell.kind)
  }

  const cellData: Record<number, Record<number, { v?: string | number | boolean, f?: string, s?: string }>> = {}
  const put = (
    row: number,
    col: number,
    value: string | number | boolean | undefined,
    style: number,
    formula?: string,
  ) => {
    const kind = highlight.get(`${row},${col}`)
    ;(cellData[row] ??= {})[col] = {
      v: value,
      // 数式は Univer に渡すと、画面側で計算し直される
      f: formula ? `=${formula}` : undefined,
      s: kind ? highlighted(style, kind) : styleId(style),
    }
  }
  for (const cell of sheet.cells) {
    put(cell.row, cell.col, cell.value, cell.style ?? 0, cell.formula)
  }
  // 値が消えたセルにも色を付けられるよう、表示用データに無いセルを補う
  for (const cell of changedCells ?? []) {
    if (cellData[cell.row]?.[cell.col] === undefined) {
      put(cell.row, cell.col, undefined, 0)
    }
  }

  const columnData: Record<string, { w?: number, s?: string }> = {}
  for (const [col, w] of Object.entries(sheet.columnWidths)) (columnData[col] ??= {}).w = w
  for (const [col, s] of Object.entries(sheet.columnStyles)) (columnData[col] ??= {}).s = styleId(s)
  const rowData: Record<string, { h?: number, ia?: BooleanNumber, s?: string }> = {}
  // ia = 自動の高さ調整をしない（xlsx の行高をそのまま使う）
  for (const [row, h] of Object.entries(sheet.rowHeights)) rowData[row] = { h, ia: BooleanNumber.FALSE }
  for (const [row, s] of Object.entries(sheet.rowStyles)) (rowData[row] ??= {}).s = styleId(s)

  return {
    id,
    name: sheet.name,
    hidden: sheet.hidden ? BooleanNumber.TRUE : BooleanNumber.FALSE,
    // 値の無いセルは、ワークシートの既定の書式（標準の書式）で表示する
    defaultStyle: styleId(0),
    rowCount: sheet.rowCount,
    columnCount: sheet.columnCount,
    defaultColumnWidth: sheet.defaultColumnWidth,
    defaultRowHeight: sheet.defaultRowHeight,
    cellData,
    columnData,
    rowData,
    mergeData: sheet.merges.map(([startRow, startColumn, endRow, endColumn]) => ({
      startRow,
      startColumn,
      endRow,
      endColumn,
    })),
    // ウィンドウ枠の固定（動かない部分の行数・列数と、動く部分の左上）
    ...(sheet.freeze
      ? {
          freeze: {
            ySplit: sheet.freeze[0],
            xSplit: sheet.freeze[1],
            startRow: sheet.freeze[0],
            startColumn: sheet.freeze[1],
          },
        }
      : {}),
    ...(sheet.tabColor ? { tabColor: sheet.tabColor } : {}),
  }
}
