// Rust 側（crates/sier-render の View）が出力する表示用データの型。

export interface ViewData {
  /** セルの書式の一覧。セル・行・列はこの添字で指す（0 は標準の書式） */
  styles: CellStyle[]
  sheets: SheetView[]
}

/** 解決済みのセルの書式。色は #rrggbb、罫線や配置の名前は Excel のまま */
export interface CellStyle {
  fontName?: string
  fontSize?: number
  bold?: boolean
  italic?: boolean
  strike?: boolean
  underline?: 'single' | 'double'
  vertAlign?: 'superscript' | 'subscript'
  color?: string
  fill?: string
  border?: Partial<Record<'top' | 'right' | 'bottom' | 'left' | 'diagonalDown' | 'diagonalUp', BorderSide>>
  hAlign?: string
  vAlign?: string
  wrap?: boolean
  indent?: number
  /** 0〜90 は反時計回り、91〜180 は時計回り（90 を引いた角度）、255 は縦書き */
  rotation?: number
  numberFormat?: string
}

export interface BorderSide {
  style: string
  color: string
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
  columnStyles: Record<string, number>
  rowStyles: Record<string, number>
  cells: { row: number, col: number, value?: string | number | boolean, formula?: string, style?: number }[]
  /** [先頭行, 先頭列, 最終行, 最終列] */
  merges: [number, number, number, number][]
  /** ウィンドウ枠の固定（[固定する行数, 固定する列数]） */
  freeze?: [number, number]
  /** シート見出しの色（`#rrggbb`） */
  tabColor?: string
  images: ImageView[]
  warnings: string[]
}

export interface ImageView {
  /** xlsx の中での図形番号 */
  id: number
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
