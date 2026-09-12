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
import { renderFolder, type FileEntry, type Folder } from './folder'
import { renderHistory } from './history'
import { isUnsavable, labelFor, touchedCells } from './unsupported'
import { close as closeDialog, showMergeDialog, type Choice } from './merge'
import { createSource, type CachedValue, type CellEdit, type ConflictCopy, type Opened, type ShareResult, type Source, type SyncChange } from './source'
import { anchorFrom, imageId, PRESETS, shapeIdOf, toAnchor, type DrawingEdit } from './drawings'
import { keyOf, sheetNames, shiftPendingSheetEdits, toSheetChange, type SheetEdit, type SheetNames, type WorkbookEdit } from './sheets'
import { shiftPendingEdits, toStructuralEdit, type StructuralEdit } from './structural'
import { fromStyleData } from './styles'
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
  /** まだ保存していない行・列の増減（操作した順） */
  structural: StructuralEdit[]
  /** まだ保存していないセルの結合・行の高さ・列の幅（キーは sheets.ts の keyOf） */
  sheets: Map<string, SheetEdit>
  /** まだ保存していないシートの増減・名前の変更（操作した順） */
  workbook: WorkbookEdit[]
  /** シートの名前と並び（追加や名前の変更を追いかける） */
  names: SheetNames
  /** 書式を見直すセル（キーは シート名,行,列） */
  styleDirty: Set<string>
  /** まだ保存していない図形の編集（キーは 種類,シート名,図形番号） */
  drawings: Map<string, DrawingEdit>
  /** 同じフォルダで見つかった競合コピー */
  conflicts: ConflictCopy[]
  /** 外からファイルが書き換えられた（同期で新しい内容が来た） */
  staleOnDisk: boolean
  /** まだ保存できない編集（行の挿入や書式の変更）の名前 */
  unsavable: Set<string>
  /** 左パネルのどちらを見せるか */
  panelTab: 'folder' | 'history'
  /** 今見ているフォルダの中身 */
  folder: Folder | null
}

let state: State
/** 履歴パネルを描き直す（表示の切り替えを取り消したときなどに使う） */
let renderHistoryPanel: () => void = () => {}
/** 自分が保存した時刻。直後に届く「外で変わった」通知を無視するために使う */
let lastSaveAt = 0
/** 今表示している Univer への入り口（書式を読み直すときに使う） */
let currentApi: FUniver | null = null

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
    structural: [],
    sheets: new Map(),
    workbook: [],
    names: sheetNames(opened.view.sheets),
    styleDirty: new Set(),
    drawings: new Map(),
    conflicts: [],
    staleOnDisk: false,
    unsavable: new Set(),
    // ?panel=folder で、はじめからフォルダを見せる（確認用）
    panelTab: new URLSearchParams(location.search).get('panel') === 'folder' || !opened.history
      ? 'folder'
      : 'history',
    folder: null,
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
    save.disabled = !hasChanges()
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
  if (state.source.isDesktop && state.path) {
    toolbar.append(
      button('図形を追加', addShape),
      button('図形の文字', editShapeText),
      button('図形の色', editShapeStyle),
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
  const pending = []
  if (state.edits.size > 0) pending.push(`${state.edits.size} セル`)
  if (state.styleDirty.size > 0) pending.push(`書式 ${state.styleDirty.size} セル`)
  if (state.structural.length > 0) pending.push(`行・列の増減 ${state.structural.length} 件`)
  if (state.sheets.size > 0) pending.push(`結合・行列の大きさ ${state.sheets.size} 件`)
  if (state.workbook.length > 0) pending.push(`シートの操作 ${state.workbook.length} 件`)
  if (state.drawings.size > 0) pending.push(`図形 ${state.drawings.size} 件`)
  if (pending.length > 0) {
    toolbar.append(label(`未保存の変更 ${pending.join('、')}`))
  }
  if (state.unsavable.size > 0) {
    toolbar.append(
      label(`保存できない編集: ${[...state.unsavable].join('、')}（保存されるのは値・数式・書式・行列の増減・セルの結合・シートの操作・図形です）`),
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

/// 選んでいるセルの位置に、図形を足す。
async function addShape() {
  const worksheet = currentApi?.getActiveWorkbook()?.getActiveSheet()
  const sheet = state.view.sheets.find(s => s.name === worksheet?.getSheetName())
  if (!worksheet || !sheet) return

  const kinds = PRESETS.map((p, i) => `${i + 1}. ${p.label}`).join('　')
  const preset = PRESETS[Number(prompt(`図形の種類を選んでください\n${kinds}`, '1')) - 1]
  if (!preset) return
  const text = prompt('図形の中の文字（空のままでも可）', '') ?? ''

  const selection = worksheet.getSelection()?.getActiveRange()
  const row = selection?.getRow() ?? 0
  const col = selection?.getColumn() ?? 0
  state.drawings.set(`insert,${sheet.name},${state.drawings.size}`, {
    kind: 'insert',
    sheet: sheet.name,
    shape: { preset: preset.preset, text, anchor: anchorFrom(sheet, col, row, 160, 60) },
  })
  renderToolbar()
  note('図形を追加しました。保存すると画面にも出ます')
}

/// 選んでいる図形の文字を書き換える。
async function editShapeText() {
  const worksheet = currentApi?.getActiveWorkbook()?.getActiveSheet()
  const images = worksheet?.getActiveImages() ?? []
  if (!worksheet || images.length === 0) {
    note('先に図形を選んでください')
    return
  }
  const sheetName = worksheet.getSheetName()
  const id = shapeIdOf(images[0].getId())
  if (id === null) return

  const current = state.view.sheets.find(s => s.name === sheetName)?.images.find(i => i.id === id)
  const text = prompt(`図形の文字（${current?.name ?? ''}）`, '')
  if (text === null) return
  state.drawings.set(`setText,${sheetName},${id}`, { kind: 'setText', sheet: sheetName, id, text })
  renderToolbar()
  note('図形の文字を変えました。保存すると画面にも出ます')
}

/// 選んでいる図形の塗りと線の色を変える。
async function editShapeStyle() {
  const target = selectedShape()
  if (!target) {
    note('先に図形を選んでください')
    return
  }
  const { sheet, id } = target

  // 空のまま OK を押すと「なし」（塗らない・線を引かない）、取り消すと今のまま
  const fill = prompt('塗りの色（#rrggbb、空で「なし」、取り消しで今のまま）', '#ffd966')
  const line = prompt('線の色（#rrggbb、空で「なし」、取り消しで今のまま）', '#c00000')
  const width = prompt('線の太さ（px、空で今のまま）', '')
  if (fill === null && line === null && !width) return

  state.drawings.set(`setStyle,${sheet},${id}`, {
    kind: 'setStyle',
    sheet,
    id,
    ...(fill === null ? {} : { fill: normalizeColor(fill) }),
    ...(line === null ? {} : { line: normalizeColor(line) }),
    ...(width ? { lineWidth: Number(width) } : {}),
  })
  renderToolbar()
  note('図形の色を変えました。保存すると画面にも出ます')
}

/// 今選んでいる図形（シート名と図形番号）。
function selectedShape(): { sheet: string, id: number } | null {
  const worksheet = currentApi?.getActiveWorkbook()?.getActiveSheet()
  const images = worksheet?.getActiveImages() ?? []
  if (!worksheet || images.length === 0) return null
  const id = shapeIdOf(images[0].getId())
  return id === null ? null : { sheet: worksheet.getSheetName(), id }
}

/// `ffd966` のように # を落として書かれても受け取れるようにする。
function normalizeColor(text: string): string {
  const value = text.trim()
  if (value === '') return ''
  return value.startsWith('#') ? value : `#${value}`
}

/// 位置は後ろの setColumn などで入れるので、ここでは空の形だけ用意する。
function emptyTransform() {
  const point = { column: 0, columnOffset: 0, row: 0, rowOffset: 0 }
  return { from: { ...point }, to: { ...point } }
}

function activeSheetName(workbook: ReturnType<FUniver['getActiveWorkbook']>): string | undefined {
  return workbook?.getActiveSheet()?.getSheetName()
}

function label(text: string): HTMLElement {
  const node = document.createElement('span')
  node.className = 'tool-label'
  node.textContent = text
  return node
}

function hasChanges(): boolean {
  return state.edits.size > 0
    || state.structural.length > 0
    || state.sheets.size > 0
    || state.workbook.length > 0
    || state.styleDirty.size > 0
    || state.drawings.size > 0
}

/// 画面での編集を保存する。保存後は、保存された状態を読み直して表示する。
async function saveEdits() {
  if (!state.source.saveEdits || !hasChanges()) return
  if (state.unsavable.size > 0) {
    const kinds = [...state.unsavable].join('、')
    if (!confirm(`${kinds} は、まだファイルに保存できません。ほかの変更だけを保存しますか？`)) return
  }
  const message = state.history ? prompt('この保存のメモ（任意）', '') ?? '' : ''
  const changes = {
    workbook: state.workbook,
    structural: state.structural,
    sheets: [...state.sheets.values()],
    cells: [...state.edits.values()],
    styles: styleEdits(),
    drawings: [...state.drawings.values()],
  }
  const result = await state.source.saveEdits(state.path, changes, message)
  state.edits.clear()
  state.structural = []
  state.sheets.clear()
  state.workbook = []
  state.styleDirty.clear()
  state.drawings.clear()

  lastSaveAt = Date.now()
  state.staleOnDisk = false
  if (state.folder) void refreshFolder().catch(showError)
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
  // 別のフォルダのファイルかもしれないので、一覧は読み直す
  state.folder = null
  if (!opened.history) state.panelTab = 'folder'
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
  state.names = sheetNames(state.view.sheets)
  state.edits.clear()
  state.structural = []
  state.sheets.clear()
  state.workbook = []
  state.styleDirty.clear()
  state.drawings.clear()
  state.unsavable.clear()
  univer.createUnit(UniverInstanceType.UNIVER_SHEET, toWorkbookData(state.view, diff))
  const univerAPI = FUniver.newAPI(univer)
  currentApi = univerAPI
  const workbook = univerAPI.getActiveWorkbook()!

  let images = 0
  const warnings: string[] = []
  for (const [index, sheet] of state.view.sheets.entries()) {
    const worksheet = workbook.getSheetBySheetId(sheetId(index))
    if (!worksheet) continue
    const built = await Promise.all(sheet.images.map(image =>
      worksheet.newOverGridImage()
        // xlsx の図形番号を持たせて、保存のときに指せるようにする
        .setImage({
          drawingId: imageId(image.id),
          drawingType: univerAPI.Enum.DrawingType.DRAWING_IMAGE,
          imageSourceType: univerAPI.Enum.ImageSourceType.BASE64,
          source: image.src,
          unitId: 'workbook',
          subUnitId: sheetId(index),
          sheetTransform: emptyTransform(),
          axisAlignSheetTransform: emptyTransform(),
        })
        .setSource(image.src, univerAPI.Enum.ImageSourceType.BASE64)
        .setColumn(image.col)
        .setRow(image.row)
        .setColumnOffset(image.colOffset)
        .setRowOffset(image.rowOffset)
        .setWidth(image.width)
        .setHeight(image.height)
        .buildAsync(),
    ))
    // 図形は動かして大きさを変えられる（位置は保存できる）
    for (const image of built) image.allowTransform = true
    if (built.length > 0) worksheet.insertImages(built)
    images += built.length
    warnings.push(...sheet.warnings.map(w => `${sheet.name}: ${w}`))
  }

  panel.hidden = state.history === null && !state.source.browse
  renderHistoryPanel = () => {
    const content = panelContent()
    if (state.panelTab === 'folder') {
      renderFolderPanel(content)
      return
    }
    if (!state.history || state.revision === null) return
    renderHistory(content, state.history, state.revision, state.highlight, state.diff, {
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

  // 開発時だけ: ?probe=1 で、画面の点検を自動で走らせる（tools/ui-check.mjs から使う）
  if (import.meta.env.DEV && new URLSearchParams(location.search).has('probe')) {
    const { runProbe, showProbeResults } = await import('./probe')
    showProbeResults(await runProbe(univerAPI, state))
  }
}

/// 左パネルの上にタブを作り、中身を入れる場所を返す。
function panelContent(): HTMLElement {
  panel.replaceChildren()

  const tabs = document.createElement('div')
  tabs.className = 'panel-tabs'
  const available: ['folder' | 'history', string][] = []
  if (state.source.browse) available.push(['folder', 'フォルダ'])
  if (state.history) available.push(['history', '履歴'])
  // 見られないタブを選んでいたら、見られるほうに寄せる
  if (!available.some(([kind]) => kind === state.panelTab) && available[0]) {
    state.panelTab = available[0][0]
  }

  for (const [kind, label] of available) {
    const tab = document.createElement('button')
    tab.className = `panel-tab${state.panelTab === kind ? ' selected' : ''}`
    tab.textContent = label
    tab.addEventListener('click', () => {
      state.panelTab = kind
      renderHistoryPanel()
    })
    tabs.append(tab)
  }
  if (available.length > 1) panel.append(tabs)

  const content = document.createElement('div')
  content.className = 'panel-content'
  panel.append(content)
  return content
}

/// フォルダの中身を出す。まだ読んでいなければ読みに行く。
function renderFolderPanel(content: HTMLElement) {
  if (!state.source.browse) return
  if (!state.folder) {
    if (!state.path) {
      content.append(label('ファイルを開くと、同じフォルダの中身がここに出ます'))
      return
    }
    content.append(label('読み込み中…'))
    void refreshFolder().catch(showError)
    return
  }

  renderFolder(content, state.folder, state.path, {
    onOpen: file => void openFile(file.path).catch(showError),
    onDuplicate: file => void duplicateFile(file).catch(showError),
    onMerge: file => void reviewMerge({
      path: file.path,
      original: state.path,
      label: file.conflictLabel ?? file.name,
      explicit: true,
    }).catch(showError),
    onFolder: path => void refreshFolder(path).catch(showError),
    onRefresh: () => void refreshFolder(state.folder?.path).catch(showError),
  })
}

/// フォルダの中身を読み直す。
async function refreshFolder(path?: string) {
  if (!state.source.browse) return
  const target = path ?? state.folder?.path ?? state.path
  if (!target) return
  state.folder = await state.source.browse(target)
  renderHistoryPanel()
}

/// 一覧から選ばれたファイルを開く。
async function openFile(path: string) {
  if (path === state.path) return
  if (hasChanges() && !confirm('保存していない編集があります。破棄して別のファイルを開きますか？')) return
  const opened = await state.source.openPath?.(path)
  if (opened) await show(opened)
}

/// 一覧から選ばれたファイルを、履歴ごと複製する。
async function duplicateFile(file: FileEntry) {
  if (!state.source.duplicate) return
  const copy = await state.source.duplicate(file.path)
  await refreshFolder()
  note(`${copy} に複製しました`)
}

/// セルの編集を拾って覚えておく（保存するまでファイルには書かない）。
function watchEdits(univerAPI: FUniver, workbook: ReturnType<FUniver['getActiveWorkbook']>) {
  const sheetName = (subUnitId: string) => state.names.byId.get(subUnitId)

  univerAPI.addEvent(univerAPI.Event.CommandExecuted, (event) => {
    // 行・列の増減
    const structural = toStructuralEdit(event.id, event.params, sheetName)
    if (structural) {
      state.structural.push(structural)
      // 先に書き換えたセルや結合の位置も、増減に合わせてずらす
      shiftPendingEdits(state.edits, structural)
      shiftPendingSheetEdits(state.sheets, structural)
      renderToolbar()
      return
    }

    // セルの結合、行の高さ・列の幅、シートそのものの操作
    const change = toSheetChange(event.id, event.params, state.names)
    if (change) {
      for (const edit of change.sheets) state.sheets.set(keyOf(edit), edit)
      state.workbook.push(...change.workbook)
      renderToolbar()
      return
    }

    // 書式（値と同じ仕組みで届くので、触られたセルを覚えておく）
    const touched = touchedCells(event.id, event.params)
    if (touched.length > 0) {
      for (const group of touched) {
        const sheet = sheetName(group.subUnitId)
        if (!sheet) continue
        for (const [row, col] of group.cells) state.styleDirty.add(`${sheet},${row},${col}`)
      }
      renderToolbar()
      return
    }

    // それ以外で、ファイルに残せないもの
    if (isUnsavable(event.id)) {
      state.unsavable.add(labelFor(event.id))
      renderToolbar()
    }
  })
  univerAPI.addEvent(univerAPI.Event.OverGridImageChanged, (params) => {
    const name = activeSheetName(workbook)
    const sheet = state.view.sheets.find(s => s.name === name)
    if (!sheet) return
    void Promise.all(params.images.map(async (image) => {
      const id = shapeIdOf(image.getId())
      if (id === null) return
      const data = await image.toBuilder().buildAsync()
      state.drawings.set(`move,${sheet.name},${id}`, {
        kind: 'move',
        sheet: sheet.name,
        id,
        anchor: toAnchor(data.sheetTransform, sheet),
      })
    }))
      .then(renderToolbar)
      .catch(showError)
  })

  univerAPI.addEvent(univerAPI.Event.OverGridImageRemoved, (params) => {
    const sheet = activeSheetName(workbook)
    if (!sheet) return
    for (const removed of params.removeImageParams) {
      const id = shapeIdOf(removed.drawingId)
      if (id === null) continue
      state.drawings.set(`delete,${sheet},${id}`, { kind: 'delete', sheet, id })
    }
    renderToolbar()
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

/// 書式が変わったセルを集める。もとの書式と同じものは送らない。
function styleEdits() {
  const workbook = currentApi?.getActiveWorkbook()
  if (!workbook) return []

  const edits = []
  for (const key of state.styleDirty) {
    const [sheetName, row, col] = splitKey(key)
    const sheetIndex = state.view.sheets.findIndex(s => s.name === sheetName)
    if (sheetIndex < 0) continue
    const worksheet = workbook.getSheetByName(sheetName)
    if (!worksheet) continue

    const current = fromStyleData(worksheet.getRange(row, col).getCellStyleData())
    if (JSON.stringify(current) === JSON.stringify(originalStyle(sheetIndex, row, col))) continue
    edits.push({ sheet: sheetName, row, col, style: current })
  }
  return edits
}

/// 開いたときの、そのセルの書式。
function originalStyle(sheetIndex: number, row: number, col: number) {
  const sheet = state.view.sheets[sheetIndex]
  const cell = sheet?.cells.find(c => c.row === row && c.col === col)
  return state.view.styles[cell?.style ?? 0] ?? {}
}

/// `シート名,行,列` を分ける（シート名にカンマが入っていてもよいように後ろから読む）。
function splitKey(key: string): [string, number, number] {
  const at = key.lastIndexOf(',')
  const before = key.lastIndexOf(',', at - 1)
  return [key.slice(0, before), Number(key.slice(before + 1, at)), Number(key.slice(at + 1))]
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
  parts.push(`シート ${state.view.sheets.length} 枚`, `図形・画像 ${images} 個`)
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
