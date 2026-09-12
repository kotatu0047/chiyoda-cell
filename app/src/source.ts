// データの取り出し口。デスクトップ（Tauri）では Rust を直接呼び、
// ブラウザでの開発時は `sier` コマンドが書き出した JSON を読む。

import type { History, WorkbookDiff } from './diff'
import type { DrawingEdit } from './drawings'
import type { Folder } from './folder'
import type { SheetEdit, WorkbookEdit } from './sheets'
import type { StructuralEdit } from './structural'
import type { CellStyle, ViewData } from './view'

export type { SheetEdit, StructuralEdit, WorkbookEdit }

export interface Opened {
  kind: 'xlsx' | 'sier'
  path: string
  view: ViewData
  history?: History
  revision?: number
  diff?: WorkbookDiff
}

export interface RevisionView {
  view: ViewData
  diff?: WorkbookDiff
}

/** セル 1 つの書き換え（Rust 側の CellEdit と同じ形） */
export interface CellEdit {
  sheet: string
  row: number
  col: number
  value:
    | { type: 'text', value: string }
    | { type: 'number', value: number }
    | { type: 'bool', value: boolean }
    | { type: 'formula', value: { text: string, cached?: CachedValue } }
    | { type: 'empty' }
}

export type CachedValue =
  | { type: 'text', value: string }
  | { type: 'number', value: number }
  | { type: 'bool', value: boolean }

/** ひとまとまりの編集（シート → 行・列の増減 → シートの設定 → セルの値 → 書式 → 図形 の順に反映される） */
export interface Changes {
  workbook: WorkbookEdit[]
  structural: StructuralEdit[]
  sheets: SheetEdit[]
  cells: CellEdit[]
  styles: StyleEdit[]
  drawings: DrawingEdit[]
}

/** 1 つのセルの書式を変える指示 */
export interface StyleEdit {
  sheet: string
  row: number
  col: number
  style: CellStyle
}

export interface SaveResult {
  kind: 'sier' | 'xlsx'
  path: string
  editedCells: number
  created: boolean
  revision?: { id: number }
}

export interface ConflictCopy {
  path: string
  original: string
  label: string
  explicit: boolean
}

export interface MergePlan {
  base: number | null
  ours: number
  theirs: number
  /** 相手が入れた・消した行 */
  structural: StructuralEdit[]
  automatic: { sheet: string, row: number, col: number, value?: string }[]
  conflicts: { sheet: string, row: number, col: number, base?: string, ours?: string, theirs?: string }[]
  notes: string[]
}

/** 見張りが知らせてくること */
export type SyncChange =
  | { kind: 'fileChanged', path: string }
  | { kind: 'fileRemoved', path: string }
  | { kind: 'conflictAppeared', copy: ConflictCopy }

export type ShareResult =
  | { kind: 'copied', path: string }
  | { kind: 'alreadyUpToDate' }
  | { kind: 'needsMerge', theirs: string, plan: MergePlan }

export interface Source {
  /** デスクトップアプリとして動いているか（ファイルを開くボタンを出すか） */
  readonly isDesktop: boolean
  /** 起動時に表示するもの */
  initial(): Promise<Opened>
  /** 版の切り替え */
  revision(path: string, revision: number): Promise<RevisionView>
  /** ファイルを選んで開く（デスクトップのみ） */
  openDialog?(): Promise<Opened | null>
  /** 場所を指定して開き直す（デスクトップのみ） */
  openPath?(path: string): Promise<Opened>
  /** フォルダの中身を一覧する（デスクトップのみ） */
  browse?(path: string): Promise<Folder>
  /** ファイルを履歴ごと複製する（デスクトップのみ）。戻り値は複製の場所 */
  duplicate?(path: string): Promise<string>
  /** 今の版を xlsx として書き出す（デスクトップのみ） */
  exportDialog?(path: string, revision: number): Promise<string | null>
  /** 編集を保存する（デスクトップのみ） */
  saveEdits?(path: string, changes: Changes, message: string): Promise<SaveResult>
  /** xlsx の履歴を取り始める（デスクトップのみ） */
  startHistory?(xlsx: string): Promise<Opened>
  /** 履歴を読み直す（デスクトップのみ） */
  history?(path: string): Promise<History>
  /** 同じフォルダの競合コピーを探す（デスクトップのみ） */
  conflicts?(path: string): Promise<ConflictCopy[]>
  /** 取り込んだらどうなるかを調べる（デスクトップのみ） */
  mergePreview?(path: string, theirs: string): Promise<MergePlan>
  /** 取り込んで保存する（デスクトップのみ） */
  mergeCommit?(path: string, theirs: string, choices: string[], message: string): Promise<{ id: number }>
  /** 同期フォルダを見張る（デスクトップのみ） */
  watch?(path: string, onChange: (change: SyncChange) => void): Promise<void>
  /** 共有フォルダを選ぶ（デスクトップのみ） */
  chooseFolder?(): Promise<string | null>
  /** 共有フォルダへ送る（デスクトップのみ） */
  push?(sier: string, destination: string): Promise<ShareResult>
  /** 共有フォルダから受け取る（デスクトップのみ） */
  pull?(sier: string, source: string): Promise<ShareResult>
}

const isTauri = '__TAURI_INTERNALS__' in window

export async function createSource(params: URLSearchParams): Promise<Source> {
  return isTauri ? await desktopSource() : fileSource(params)
}

/** Tauri 版 */
async function desktopSource(): Promise<Source> {
  const { invoke } = await import('@tauri-apps/api/core')
  const { listen } = await import('@tauri-apps/api/event')
  const { open, save } = await import('@tauri-apps/plugin-dialog')

  let stopListening: (() => void) | null = null

  const openPath = async (path: string) => invoke<Opened>('open_book', { path })

  return {
    isDesktop: true,
    async initial() {
      // 起動直後は何も開いていない。空のブックを見せる
      return { kind: 'xlsx', path: '', view: { styles: [], sheets: [] } }
    },
    revision: (path, revision) => invoke<RevisionView>('open_revision', { path, revision }),
    openPath,
    async openDialog() {
      const selected = await open({
        multiple: false,
        filters: [
          { name: '千代田セル / Excel', extensions: ['sier', 'xlsx', 'xlsm'] },
        ],
      })
      if (typeof selected !== 'string') return null
      return openPath(selected)
    },
    saveEdits: (path, changes, message) => invoke<SaveResult>('save_edits', { path, changes, message }),
    startHistory: xlsx => invoke<Opened>('start_history', { xlsx }),
    history: path => invoke<History>('history', { path }),
    browse: path => invoke<Folder>('browse_folder', { path }),
    duplicate: path => invoke<string>('duplicate_file', { path }),
    conflicts: path => invoke<ConflictCopy[]>('conflict_copies', { path }),
    mergePreview: (path, theirs) => invoke<MergePlan>('merge_preview', { path, theirs }),
    mergeCommit: (path, theirs, choices, message) =>
      invoke<{ id: number }>('merge_commit', { path, theirs, choices, message }),
    async chooseFolder() {
      const selected = await open({ directory: true, multiple: false, title: '共有フォルダを選ぶ' })
      return typeof selected === 'string' ? selected : null
    },
    push: (sier, destination) => invoke<ShareResult>('push', { sier, destination }),
    pull: (sier, source) => invoke<ShareResult>('pull', { sier, source }),
    async watch(path, onChange) {
      stopListening?.()
      stopListening = await listen<SyncChange>('sync-change', event => onChange(event.payload))
      await invoke('watch_file', { path })
    },
    async exportDialog(path, revision) {
      const target = await save({
        title: '提出用の xlsx として書き出す（履歴なし）',
        defaultPath: path.replace(/\.sier$/, '.xlsx'),
        filters: [{ name: 'Excel', extensions: ['xlsx'] }],
      })
      if (!target) return null
      await invoke('export_xlsx', { sier: path, revision, output: target })
      return target
    },
  }
}

/** ブラウザでの開発用。`sier app` / `sier view` が書き出した JSON を読む */
function fileSource(params: URLSearchParams): Source {
  const single = params.get('view')

  return {
    isDesktop: false,
    async initial() {
      if (single) {
        return { kind: 'xlsx', path: single, view: await load<ViewData>(single) }
      }
      const history = await load<History>('revisions.json')
      const head = history.revisions[0]
      return {
        kind: 'sier',
        path: history.file,
        history,
        revision: head.id,
        ...(await this.revision(history.file, head.id)),
      }
    },
    // ブラウザでは一覧を見るだけ（複製や開き直しはデスクトップのみ）
    async browse() {
      return load<Folder>('folder.json')
    },
    // ブラウザでは取り込みまではできない。表示の確認だけ
    async conflicts() {
      return load<ConflictCopy[]>('conflicts.json').catch(() => [])
    },
    async mergePreview(_path, theirs) {
      const copies = await this.conflicts!(_path)
      const index = Math.max(0, copies.findIndex(c => c.path === theirs))
      return load<MergePlan>(`merge-${index}.json`)
    },
    async revision(_path, revision) {
      const view = await load<ViewData>(`view-${revision}.json`)
      const history = await load<History>('revisions.json')
      const parent = history.revisions.find(r => r.id === revision)?.parent
      const diff = parent == null ? undefined : await load<WorkbookDiff>(`diff-${parent}-${revision}.json`)
      return { view, diff }
    },
  }
}

async function load<T>(file: string): Promise<T> {
  const response = await fetch(`/${file}`)
  if (!response.ok) {
    throw new Error(`${file} を読めません（${response.status}）。sier コマンドで書き出しましたか？`)
  }
  return response.json() as Promise<T>
}
