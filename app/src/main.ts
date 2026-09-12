// 試作: Rust で xlsx から作った表示用データ（JSON）を読み、Univer でシートを表示する。
// 図形は SVG 画像として、動かせない（読み取り専用の）浮動画像でシートの上に置く。

import type { IWorkbookData, IWorksheetData } from '@univerjs/core'
import { BooleanNumber, LocaleType, mergeLocales, Univer, UniverInstanceType } from '@univerjs/core'
import { FUniver } from '@univerjs/core/facade'
import { UniverSheetsCorePreset } from '@univerjs/preset-sheets-core'
import sheetsCoreJaJP from '@univerjs/preset-sheets-core/locales/ja-JP'
import { UniverSheetsDrawingPreset } from '@univerjs/preset-sheets-drawing'
import sheetsDrawingJaJP from '@univerjs/preset-sheets-drawing/locales/ja-JP'
import { styleId, toStyleData } from './styles'
import type { SheetView, ViewData } from './view'
import '@univerjs/preset-sheets-core/lib/index.css'
import '@univerjs/preset-sheets-drawing/lib/index.css'

const status = document.getElementById('status')!

async function main() {
  const params = new URLSearchParams(location.search)
  const file = params.get('view') ?? 'shapes-demo.json'
  // 確認用: ?zoom=1.5 で拡大表示
  const zoom = Number(params.get('zoom') ?? '1')
  const response = await fetch(`/${file}`)
  if (!response.ok) {
    throw new Error(`${file} を読めません（${response.status}）`)
  }
  const view: ViewData = await response.json()

  const univer = new Univer({
    locale: LocaleType.JA_JP,
    locales: { [LocaleType.JA_JP]: mergeLocales(sheetsCoreJaJP, sheetsDrawingJaJP) },
  })
  const presets = [UniverSheetsCorePreset({ container: 'app' }), UniverSheetsDrawingPreset()]
  for (const plugin of presets.flatMap(p => p.plugins)) {
    if (!plugin) continue
    if (Array.isArray(plugin)) univer.registerPlugin(plugin[0], plugin[1])
    else univer.registerPlugin(plugin)
  }

  univer.createUnit(UniverInstanceType.UNIVER_SHEET, toWorkbookData(view))
  const univerAPI = FUniver.newAPI(univer)
  const workbook = univerAPI.getActiveWorkbook()!

  let total = 0
  const warnings: string[] = []
  for (const [index, sheet] of view.sheets.entries()) {
    const worksheet = workbook.getSheetBySheetId(sheetId(index))
    if (!worksheet) continue
    const images = await Promise.all(sheet.images.map(image =>
      worksheet.newOverGridImage()
        .setSource(image.src, univerAPI.Enum.ImageSourceType.BASE64)
        .setColumn(image.col)
        .setRow(image.row)
        .setColumnOffset(image.colOffset)
        .setRowOffset(image.rowOffset)
        .setWidth(image.width)
        .setHeight(image.height)
        .buildAsync(),
    ))
    // xlsx の図形は Univer では編集できないので、動かせないようにしておく
    for (const image of images) image.allowTransform = false
    if (images.length > 0) worksheet.insertImages(images)
    // 描画の準備が終わる前に拡大すると無視されるので、少し待つ（確認用の機能なので簡易的に）
    if (zoom !== 1) setTimeout(() => worksheet.zoom(zoom), 500)
    total += images.length
    warnings.push(...sheet.warnings.map(w => `${sheet.name}: ${w}`))
  }

  status.textContent = `${file} — シート ${view.sheets.length} 枚、図形・画像 ${total} 個（読み取り専用）`
  if (warnings.length > 0) {
    const span = document.createElement('span')
    span.className = 'warning'
    span.textContent = ` ／ 警告 ${warnings.length} 件: ${warnings.join('、')}`
    status.append(span)
  }
}

function sheetId(index: number): string {
  return `sheet-${index}`
}

function toWorkbookData(view: ViewData): Partial<IWorkbookData> {
  const sheets: Record<string, Partial<IWorksheetData>> = {}
  view.sheets.forEach((sheet, index) => {
    sheets[sheetId(index)] = toWorksheetData(sheet, sheetId(index))
  })
  const styles = Object.fromEntries(view.styles.map((style, index) => [styleId(index), toStyleData(style)]))
  return {
    id: 'workbook',
    name: 'chiyoda',
    locale: LocaleType.JA_JP,
    styles,
    sheetOrder: Object.keys(sheets),
    sheets,
  }
}

function toWorksheetData(sheet: SheetView, id: string): Partial<IWorksheetData> {
  const cellData: Record<number, Record<number, { v?: string | number | boolean, s?: string }>> = {}
  for (const cell of sheet.cells) {
    (cellData[cell.row] ??= {})[cell.col] = {
      v: cell.value,
      // 書式の指定が無いセルも、標準の書式（x0 = 游ゴシックなど）で表示する
      s: styleId(cell.style ?? 0),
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
  }
}

main().catch((error: unknown) => {
  status.textContent = `エラー: ${error instanceof Error ? error.message : String(error)}`
  console.error(error)
})
