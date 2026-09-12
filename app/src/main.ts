// 千代田セル（試作）。xlsx / .sier を開き、Univer でシートと履歴を表示する。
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
import { isUnsavable, labelFor } from './unsupported'
import { close as closeDialog, showMergeDialog, type Choice } from './merge'
import { createSource, type CachedValue, type CellEdit, type ConflictCopy, type Opened, type ShareResult, type Source, type SyncChange } from './source'
import type { ViewData } from './view'
import { sheetId, toWorkbookData } from './workbook'
import '@univerjs/preset-sheets-core/lib/index.css'
import '@univerjs/preset-sheets-drawing/lib/index.css'

const status = document.getElementById('status')!
const toolbar = document.getElementById('toolbar')!
const panel = document.getElementById('panel')!
const container = document.getElementById('app')!
const overlay = document.getElementById('overlay')!

interface State {
  source: Source
  path: string
  history: History | null
  revision: number | null
  highlight: boolean
  view: ViewData
  diff: WorkbookDiff | null
  univer: Univer | null
  /** まだ保存していない編集（キーは シート名,行,列） */
  edits: Map<string, CellEdit>
  /** 同じフォルダで見つかった競合コピー */
  conflicts: ConflictCopy[]
  /** 外からファイルが書き換えられた（同期で新しい内容が来た） */
  staleOnDisk: boolean
  /** まだ保存できない編集（行の挿入や書式の変更）の名前 */
  unsavable: Set<string>
}

let state: State
/** 履歴パネルを描き直す（表示の切り替えを取り消したときなどに使う） */
let renderHistoryPanel: () => void = () => {}
/** 自分が保存した時刻。直後に届く「外で変わった」通知を無視するために使う */
let lastSaveAt = 0

async function main() {
  const source = await createSource(new URLSearchParams(location.search))
  const opened = await source.initial()
  state = {
    source,
    path: opened.path,
    history: opened.history ?? null,
    revision: opened.revision ?? null,
    highlight: true,
    view: opened.view,
    diff: opened.diff ?? null,
    univer: null,
    edits: new Map(),
    conflicts: [],
    staleOnDisk: false,
    unsavable: new Set(),
  }
  document.addEventListener('keydown', (event) => {
    if ((event.ctrlKey || event.metaKey) && event.key === 's') {
      event.preventDefault()
      void saveEdits().catch(showError)
    }
  })
  renderToolbar()
  await render()
  await findConflicts()
  await watchFolder()

  // 確認用: ?merge=0 で、1 つ目の競合コピーの取り込み画面をすぐ開く
  const merge = new URLSearchParams(location.search).get('merge')
  if (merge !== null && state.conflicts[Number(merge)]) {
    await reviewMerge(state.conflicts[Number(merge)])
  }
}

/// 同じフォルダにある競合コピーを探して、見つかれば知らせる。
async function findConflicts() {
  if (!state.source.conflicts || !state.history) return
  state.conflicts = await state.source.conflicts(state.path)
  renderToolbar()
}

/// 同期フォルダを見張る。外からの書き換えや競合コピーに気づけるようにする。
async function watchFolder() {
  if (!state.source.watch || !state.path) return
  await state.source.watch(state.path, (change: SyncChange) => {
    void handleSyncChange(change).catch(showError)
  })
}

async function handleSyncChange(change: SyncChange) {
  switch (change.kind) {
    case 'conflictAppeared':
      await findConflicts()
      note(`競合コピーが現れました（${change.copy.label}）。取り込めます`)
      break
    case 'fileChanged':
      // 自分が保存した直後にも届くので、それは無視する
      if (Date.now() - lastSaveAt < 3000) return
      state.staleOnDisk = true
      renderToolbar()
      break
    case 'fileRemoved':
      note('開いているファイルが見当たりません（移動・削除された可能性があります）')
      break
  }
}

function renderToolbar() {
  toolbar.replaceChildren()
  if (state.source.isDesktop) {
    toolbar.append(
      button('ファイルを開く', async () => {
        const opened = await state.source.openDialog?.()
        if (opened) await show(opened)
      }),
    )
  }
  if (state.source.isDesktop && state.path) {
    const save = button('保存（Ctrl+S）', saveEdits)
    save.disabled = state.edits.size === 0
    toolbar.append(save)
  }
  if (state.source.isDesktop && state.path && !state.history) {
    toolbar.append(
      button('履歴を取り始める', async () => {
        const opened = await state.source.startHistory?.(state.path)
        if (opened) {
          await show(opened)
          note(`${opened.path} を作り、今の内容を最初の版として保存しました`)
        }
      }),
    )
  }
  if (state.source.isDesktop && state.history) {
    toolbar.append(
      button('共有フォルダへ送る', () => share('push')),
      button('共有フォルダから受け取る', () => share('pull')),
    )
  }
  if (state.source.isDesktop && state.history && state.revision !== null) {
    toolbar.append(
      button('xlsx で書き出す', async () => {
        const target = await state.source.exportDialog?.(state.path, state.revision!)
        if (target) note(`${target} に書き出しました（履歴なし）`)
      }),
    )
  }
  if (state.staleOnDisk) {
    toolbar.append(
      button('外の変更を読み込む', async () => {
        const opened = await state.source.openPath?.(state.path)
        if (opened) await show(opened)
      }),
    )
  }
  for (const conflict of state.conflicts) {
    toolbar.append(
      button(`競合コピーを取り込む（${conflict.label}）`, () => reviewMerge(conflict)),
    )
  }
  if (state.edits.size > 0) {
    toolbar.append(label(`未保存の変更 ${state.edits.size} セル`))
  }
  if (state.unsavable.size > 0) {
    toolbar.append(
      label(`保存できない編集: ${[...state.unsavable].join('、')}（今はセルの値だけ保存できます）`),
    )
  }
  // 出すものが何も無ければ、場所を取らないように隠す
  toolbar.hidden = toolbar.childElementCount === 0
}

/// 共有フォルダとのやり取り。フォルダは一度選ぶと覚えておく。
async function share(direction: 'push' | 'pull') {
  const folder = await sharedFolder()
  if (!folder) return

  const result: ShareResult = direction === 'push'
    ? await state.source.push!(state.path, folder)
    : await state.source.pull!(state.path, folder)

  switch (result.kind) {
    case 'copied':
      note(direction === 'push' ? `${result.path} に送りました` : `${result.path} に受け取りました`)
      if (direction === 'pull') {
        const opened = await state.source.openPath!(state.path)
        await show(opened)
      }
      break
    case 'alreadyUpToDate':
      note('相手の方が新しい（または同じ）ので、そのままにしました')
      break
    case 'needsMerge':
      note('両方が変更しています。取り込む内容を確認してください')
      showMergeDialog(overlay, '共有フォルダの内容', result.plan, {
        onApply: async (choices: Choice[]) => {
          lastSaveAt = Date.now()
          const revision = await state.source.mergeCommit!(
            state.path,
            result.theirs,
            choices,
            '共有フォルダから取り込み',
          )
          const history = await state.source.history?.(state.path)
          if (history) state.history = history
          await select(revision.id)
          note(`版 ${revision.id} として取り込みました。必要なら共有フォルダへ送ってください`)
        },
        onCancel: () => {},
      })
      break
  }
}

/// 共有フォルダを覚えておく（この端末だけの設定）。
async function sharedFolder(): Promise<string | null> {
  const key = `shared-folder:${state.path}`
  const remembered = localStorage.getItem(key)
  if (remembered) return remembered
  const chosen = await state.source.chooseFolder?.()
  if (chosen) localStorage.setItem(key, chosen)
  return chosen ?? null
}

/// 競合コピーを取り込む前に、何が起きるかを見せる。
async function reviewMerge(conflict: ConflictCopy) {
  const plan = await state.source.mergePreview!(state.path, conflict.path)
  showMergeDialog(overlay, conflict.label, plan, {
    onApply: async (choices: Choice[]) => {
      if (!state.source.mergeCommit) {
        note('取り込みはデスクトップアプリでのみできます（ブラウザでは表示の確認だけ）')
        return
      }
      lastSaveAt = Date.now()
      const revision = await state.source.mergeCommit(
        state.path,
        conflict.path,
        choices,
        `${conflict.label} を取り込み`,
      )
      const history = await state.source.history?.(state.path)
      if (history) state.history = history
      await select(revision.id)
      await findConflicts()
      note(`版 ${revision.id} として取り込みました`)
    },
    onCancel: () => {},
  })
}

function label(text: string): HTMLElement {
  const node = document.createElement('span')
  node.className = 'tool-label'
  node.textContent = text
  return node
}

/// 画面での編集を保存する。保存後は、保存された状態を読み直して表示する。
async function saveEdits() {
  if (!state.source.saveEdits || state.edits.size === 0) return
  if (state.unsavable.size > 0) {
    const kinds = [...state.unsavable].join('、')
    if (!confirm(`${kinds} は、まだファイルに保存できません。セルの値だけを保存しますか？`)) return
  }
  const message = state.history ? prompt('この保存のメモ（任意）', '') ?? '' : ''
  const result = await state.source.saveEdits(state.path, [...state.edits.values()], message)
  state.edits.clear()

  lastSaveAt = Date.now()
  state.staleOnDisk = false
  if (result.kind === 'sier' && result.revision) {
    const history = await state.source.history?.(state.path)
    if (history) state.history = history
    await select(result.revision.id)
    note(`版 ${result.revision.id} として保存しました（${result.editedCells} セル）`)
  } else {
    note(`${result.path} に保存しました（${result.editedCells} セル）`)
    renderToolbar()
  }
}

function button(label: string, onClick: () => Promise<void>): HTMLButtonElement {
  const node = document.createElement('button')
  node.className = 'tool'
  node.textContent = label
  node.addEventListener('click', () => {
    onClick().catch(showError)
  })
  return node
}

async function show(opened: Opened) {
  closeDialog(overlay)
  state.conflicts = []
  state.staleOnDisk = false
  state.path = opened.path
  state.history = opened.history ?? null
  state.revision = opened.revision ?? null
  state.view = opened.view
  state.diff = opened.diff ?? null
  renderToolbar()
  await render()
  await findConflicts()
  await watchFolder()
}

async function select(revision: number) {
  const { view, diff } = await state.source.revision(state.path, revision)
  state.revision = revision
  state.view = view
  state.diff = diff ?? null
  await render()
}

async function render() {
  state.univer?.dispose()
  state.univer = null
  container.replaceChildren()

  if (state.view.sheets.length === 0) {
    // まだ何も開いていないとき（デスクトップ版の起動直後）
    const empty = document.createElement('div')
    empty.className = 'empty'
    empty.textContent = '「ファイルを開く」から xlsx か .sier を選んでください'
    container.append(empty)
    panel.hidden = true
    status.textContent = '千代田セル（試作）'
    return
  }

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
  state.edits.clear()
  state.unsavable.clear()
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

  panel.hidden = state.history === null
  renderHistoryPanel = () => {
    if (!state.history || state.revision === null) return
    renderHistory(panel, state.history, state.revision, state.highlight, state.diff, {
      onSelect: revision => void select(revision).catch(showError),
      onToggleHighlight: (enabled) => {
        // 画面を作り直すので、保存していない編集は消えてしまう
        if (state.edits.size > 0 && !confirm('保存していない編集があります。破棄して表示を切り替えますか？')) {
          renderHistoryPanel()
          return
        }
        state.highlight = enabled
        void render().catch(showError)
      },
      onSelectCell: (sheetName, row, col) => {
        const target = workbook.getSheetByName(sheetName)
        if (!target) return
        target.activate()
        target.getRange(row, col).activate()
      },
    })
  }
  renderHistoryPanel()

  watchEdits(univerAPI, workbook)
  showStatus(images, warnings)
}

/// セルの編集を拾って覚えておく（保存するまでファイルには書かない）。
function watchEdits(univerAPI: FUniver, workbook: ReturnType<FUniver['getActiveWorkbook']>) {
  // 保存できない編集（行の挿入・書式の変更など）に気づけるようにする
  univerAPI.addEvent(univerAPI.Event.CommandExecuted, (event) => {
    if (isUnsavable(event.id)) {
      state.unsavable.add(labelFor(event.id))
      renderToolbar()
    }
  })
  univerAPI.addEvent(univerAPI.Event.SheetValueChanged, (params) => {
    for (const range of params.effectedRanges) {
      const sheet = range.getSheetName()
      const top = range.getRow()
      const left = range.getColumn()
      for (let row = 0; row < range.getHeight(); row++) {
        for (let col = 0; col < range.getWidth(); col++) {
          const cell = workbook!.getSheetByName(sheet)?.getRange(top + row, left + col)
          state.edits.set(`${sheet},${top + row},${left + col}`, {
            sheet,
            row: top + row,
            col: left + col,
            value: editValue(cell?.getValue(), cell?.getFormula()),
          })
        }
      }
    }
    renderToolbar()
  })
}

function editValue(value: unknown, formula?: string): CellEdit['value'] {
  // 数式が入っているセルは、式と「今の計算結果」の両方を残す
  if (formula) {
    return { type: 'formula', value: { text: formula.replace(/^=/, ''), cached: cachedValue(value) } }
  }
  if (typeof value === 'string' && value !== '') return { type: 'text', value }
  if (typeof value === 'number') return { type: 'number', value }
  if (typeof value === 'boolean') return { type: 'bool', value }
  return { type: 'empty' }
}

function cachedValue(value: unknown): CachedValue | undefined {
  if (typeof value === 'string' && value !== '') return { type: 'text', value }
  if (typeof value === 'number') return { type: 'number', value }
  if (typeof value === 'boolean') return { type: 'bool', value }
  return undefined
}

function showStatus(images: number, warnings: string[]) {
  const parts: string[] = []
  if (state.path) parts.push(state.path)
  if (state.revision !== null) parts.push(`版 ${state.revision}`)
  parts.push(`シート ${state.view.sheets.length} 枚`, `図形・画像 ${images} 個（読み取り専用）`)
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

function note(text: string) {
  status.textContent = text
}

function showError(error: unknown) {
  status.textContent = `エラー: ${error instanceof Error ? error.message : String(error)}`
  console.error(error)
}

main().catch(showError)
