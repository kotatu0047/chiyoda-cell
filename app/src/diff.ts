// Rust 側（crates/sier-diff）が出力する差分データの型。

export interface WorkbookDiff {
  sheets: SheetDiff[]
  summary: DiffSummary
}

export interface DiffSummary {
  addedLines: number
  removedLines: number
  changedLines: number
  changedCells: number
}

export interface SheetDiff {
  name: string
  status: 'common' | 'added' | 'removed'
  lines: LineDiff[]
  /** 新しい版で変わったセル（グリッドの色付け用） */
  changedCells: ChangedCell[]
  /** 新しい版では消えている、古い版の行番号 */
  removedRows: number[]
  summary: DiffSummary
}

export interface ChangedCell {
  row: number
  col: number
  kind: 'changed' | 'added'
}

export interface LineDiff {
  kind: 'equal' | 'insert' | 'delete' | 'replace'
  oldRow?: number
  newRow?: number
  segments: { text: string, change: 'equal' | 'insert' | 'delete' }[]
  cells: { col: number, before?: string, after?: string }[]
}

/** 履歴（revisions.json） */
export interface History {
  file: string
  revisions: RevisionInfo[]
}

export interface RevisionInfo {
  id: number
  parent: number | null
  author: string
  createdAt: string
  message: string
  size: number
  partCount: number
  changes?: DiffSummary
}
