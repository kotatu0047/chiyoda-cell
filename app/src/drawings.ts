// 図形の編集（移動・大きさ・文字・削除・追加）を、保存できる形にする。
//
// 画面では図形を SVG 画像として置いているので、Univer の「浮動画像」として動かせる。
// 動かした結果の位置（セル基準）は、そのまま xlsx の配置に使える形をしている。

import type { SheetView } from './view'

export interface AnchorInput {
  from: { col: number, colOffset: number, row: number, rowOffset: number }
  to: { col: number, colOffset: number, row: number, rowOffset: number }
  /** px */
  width: number
  /** px */
  height: number
}

export type DrawingEdit =
  | { kind: 'move', sheet: string, id: number, anchor: AnchorInput }
  | { kind: 'setText', sheet: string, id: number, text: string }
  | { kind: 'delete', sheet: string, id: number }
  | {
    kind: 'setStyle'
    sheet: string
    id: number
    /** `#rrggbb`、空文字は「なし」、省略は今のまま */
    fill?: string
    line?: string
    /** 線の太さ（px） */
    lineWidth?: number
  }
  | { kind: 'insert', sheet: string, shape: { preset: string, text: string, anchor: AnchorInput } }

/** Univer の画像 ID（`shape-12`）と、xlsx の図形番号との行き来 */
export function imageId(shapeId: number): string {
  return `shape-${shapeId}`
}

export function shapeIdOf(imageId: string): number | null {
  const id = Number(imageId.replace('shape-', ''))
  return Number.isFinite(id) ? id : null
}

/** Univer の位置（セル基準・px）を、保存できる形にする */
export function toAnchor(position: {
  from: { column: number, columnOffset: number, row: number, rowOffset: number }
  to: { column: number, columnOffset: number, row: number, rowOffset: number }
}, sheet: SheetView): AnchorInput {
  const from = {
    col: position.from.column,
    colOffset: position.from.columnOffset,
    row: position.from.row,
    rowOffset: position.from.rowOffset,
  }
  const to = {
    col: position.to.column,
    colOffset: position.to.columnOffset,
    row: position.to.row,
    rowOffset: position.to.rowOffset,
  }
  return {
    from,
    to,
    width: xOf(to, sheet) - xOf(from, sheet),
    height: yOf(to, sheet) - yOf(from, sheet),
  }
}

/** セル位置から、シート上の x 座標（px） */
function xOf(point: { col: number, colOffset: number }, sheet: SheetView): number {
  let x = point.colOffset
  for (let col = 0; col < point.col; col++) x += columnWidth(sheet, col)
  return x
}

function yOf(point: { row: number, rowOffset: number }, sheet: SheetView): number {
  let y = point.rowOffset
  for (let row = 0; row < point.row; row++) y += rowHeight(sheet, row)
  return y
}

function columnWidth(sheet: SheetView, col: number): number {
  return sheet.columnWidths[String(col)] ?? sheet.defaultColumnWidth
}

function rowHeight(sheet: SheetView, row: number): number {
  return sheet.rowHeights[String(row)] ?? sheet.defaultRowHeight
}

/** 左上のセルと大きさ（px）から、右下のセルを求める */
export function anchorFrom(
  sheet: SheetView,
  col: number,
  row: number,
  width: number,
  height: number,
): AnchorInput {
  const to = { col, colOffset: 0, row, rowOffset: 0 }

  let remaining = width
  while (remaining > columnWidth(sheet, to.col)) {
    remaining -= columnWidth(sheet, to.col)
    to.col += 1
  }
  to.colOffset = remaining

  remaining = height
  while (remaining > rowHeight(sheet, to.row)) {
    remaining -= rowHeight(sheet, to.row)
    to.row += 1
  }
  to.rowOffset = remaining

  return { from: { col, colOffset: 0, row, rowOffset: 0 }, to, width, height }
}

/** 図形の種類（追加するときに選ぶ） */
export const PRESETS: { label: string, preset: string }[] = [
  { label: '四角', preset: 'rect' },
  { label: '角丸四角', preset: 'roundRect' },
  { label: '楕円', preset: 'ellipse' },
  { label: '矢印', preset: 'rightArrow' },
  { label: '吹き出し', preset: 'wedgeRoundRectCallout' },
]
