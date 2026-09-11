// Rust 側（crates/sier-render の View）が出力する表示用データの型。

export interface ViewData {
  sheets: SheetView[]
}

export interface SheetView {
  name: string
  hidden: boolean
  rowCount: number
  columnCount: number
  defaultColumnWidth: number
  defaultRowHeight: number
  columnWidths: Record<string, number>
  rowHeights: Record<string, number>
  cells: { row: number, col: number, value: string | number | boolean }[]
  /** [先頭行, 先頭列, 最終行, 最終列] */
  merges: [number, number, number, number][]
  images: ImageView[]
  warnings: string[]
}

export interface ImageView {
  name: string
  kind: 'shape' | 'connector' | 'picture' | 'group' | 'unsupported'
  col: number
  row: number
  colOffset: number
  rowOffset: number
  width: number
  height: number
  /** data:image/svg+xml;base64,... */
  src: string
}
