// 試作: Rust の `sier` コマンドが書き出したデータを読み、Univer でシートと履歴を表示する。
//
// - 図形は SVG 画像として、動かせない（読み取り専用の）浮動画像でシートの上に置く
// - 版を選ぶとその版を表示し、親の版からの変更をセルの色と一覧で示す

import { LocaleType, mergeLocales, Univer, UniverInstanceType } from '@univerjs/core'
import { FUniver } from '@univerjs/core/facade'
import { UniverSheetsCorePreset } from '@univerjs/preset-sheets-core'
import sheetsCoreJaJP from '@univerjs/preset-sheets-core/locales/ja-JP'
import { UniverSheetsDrawingPreset } from '@univerjs/preset-sheets-drawing'
import sheetsDrawingJaJP from '@univerjs/preset-sheets-drawing/locales/ja-JP'
import type { History, WorkbookDiff } from './diff'
import { renderHistory } from './history'
import type { ViewData } from './view'
import { sheetId, toWorkbookData } from './workbook'
import '@univerjs/preset-sheets-core/lib/index.css'
import '@univerjs/preset-sheets-drawing/lib/index.css'

const status = document.getElementById('status')!
const panel = document.getElementById('panel')!
const container = document.getElementById('app')!

interface State {
  history: History | null
  revision: number | null
  highlight: boolean
  view: ViewData
  diff: WorkbookDiff | null
  univer: Univer | null
}

const params = new URLSearchParams(location.search)
const state: State = {
  history: null,
  revision: null,
  highlight: true,
  view: { styles: [], sheets: [] },
  diff: null,
  univer: null,
}

async function main() {
  const file = params.get('view')
  if (file) {
    // 1 つのファイルだけを見るとき（履歴なし）
    state.view = await load<ViewData>(file)
    panel.hidden = true
    await render()
    return
  }

  state.history = await load<History>('revisions.json')
  await select(state.history.revisions[0].id)
}

async function select(revision: number) {
  const history = state.history!
  const info = history.revisions.find(r => r.id === revision)!
  state.revision = revision
  state.view = await load<ViewData>(`view-${revision}.json`)
  state.diff = info.parent === null ? null : await load<WorkbookDiff>(`diff-${info.parent}-${revision}.json`)
  await render()
}

async function render() {
  state.univer?.dispose()
  container.replaceChildren()

  const univer = new Univer({
    locale: LocaleType.JA_JP,
    locales: { [LocaleType.JA_JP]: mergeLocales(sheetsCoreJaJP, sheetsDrawingJaJP) },
  })
  state.univer = univer
  const presets = [UniverSheetsCorePreset({ container: 'app' }), UniverSheetsDrawingPreset()]
  for (const plugin of presets.flatMap(p => p.plugins)) {
    if (!plugin) continue
    if (Array.isArray(plugin)) univer.registerPlugin(plugin[0], plugin[1])
    else univer.registerPlugin(plugin)
  }

  const diff = state.highlight ? state.diff : null
  univer.createUnit(UniverInstanceType.UNIVER_SHEET, toWorkbookData(state.view, diff))
  const univerAPI = FUniver.newAPI(univer)
  const workbook = univerAPI.getActiveWorkbook()!

  let images = 0
  const warnings: string[] = []
  for (const [index, sheet] of state.view.sheets.entries()) {
    const worksheet = workbook.getSheetBySheetId(sheetId(index))
    if (!worksheet) continue
    const built = await Promise.all(sheet.images.map(image =>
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
    for (const image of built) image.allowTransform = false
    if (built.length > 0) worksheet.insertImages(built)
    images += built.length
    warnings.push(...sheet.warnings.map(w => `${sheet.name}: ${w}`))
  }

  if (state.history) {
    renderHistory(panel, state.history, state.revision!, state.highlight, state.diff, {
      onSelect: revision => void select(revision),
      onToggleHighlight: (enabled) => {
        state.highlight = enabled
        void render()
      },
      onSelectCell: (sheetName, row, col) => {
        const target = workbook.getSheetByName(sheetName)
        if (!target) return
        target.activate()
        target.getRange(row, col).activate()
      },
    })
  }

  showStatus(images, warnings)
}

function showStatus(images: number, warnings: string[]) {
  const parts = [`シート ${state.view.sheets.length} 枚`, `図形・画像 ${images} 個（読み取り専用）`]
  if (state.revision !== null) parts.unshift(`版 ${state.revision}`)
  const summary = state.diff?.summary
  if (summary) {
    parts.push(
      `前の版から +${summary.addedLines} / -${summary.removedLines} 行、${summary.changedCells} セル変更`,
    )
  }
  status.textContent = parts.join(' ／ ')
  if (warnings.length > 0) {
    const span = document.createElement('span')
    span.className = 'warning'
    span.textContent = ` ／ 警告 ${warnings.length} 件: ${warnings.join('、')}`
    status.append(span)
  }
}

async function load<T>(file: string): Promise<T> {
  const response = await fetch(`/${file}`)
  if (!response.ok) {
    throw new Error(`${file} を読めません（${response.status}）。sier コマンドで書き出しましたか？`)
  }
  return response.json() as Promise<T>
}

main().catch((error: unknown) => {
  status.textContent = `エラー: ${error instanceof Error ? error.message : String(error)}`
  console.error(error)
})
