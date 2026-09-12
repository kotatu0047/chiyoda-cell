// 表示用データのセル書式（Excel の考え方のまま）を、Univer の書式データに変換する。

import type { IBorderData, IBorderStyleData, IStyleData } from '@univerjs/core'
import {
  BaselineOffset,
  BooleanNumber,
  BorderStyleTypes,
  HorizontalAlign,
  TextDecoration,
  VerticalAlign,
  WrapStrategy,
} from '@univerjs/core'
import type { BorderSide, CellStyle } from './view'

/** Univer のワークブック内で使う書式 ID */
export function styleId(index: number): string {
  return `x${index}`
}

export function toStyleData(style: CellStyle): IStyleData {
  const data: IStyleData = {
    // Excel の既定は下揃え（Univer の既定と揃わないことがあるので常に指定する）
    vt: verticalAlign(style.vAlign),
    // Excel では、折り返さない文字は空いている隣のセルへはみ出して表示される
    tb: style.wrap ? WrapStrategy.WRAP : WrapStrategy.OVERFLOW,
  }
  if (style.fontName) data.ff = style.fontName
  if (style.fontSize) data.fs = style.fontSize
  if (style.bold) data.bl = BooleanNumber.TRUE
  if (style.italic) data.it = BooleanNumber.TRUE
  if (style.strike) data.st = { s: BooleanNumber.TRUE }
  if (style.underline) {
    data.ul = {
      s: BooleanNumber.TRUE,
      t: style.underline === 'double' ? TextDecoration.DOUBLE : TextDecoration.SINGLE,
    }
  }
  if (style.vertAlign) {
    data.va = style.vertAlign === 'superscript' ? BaselineOffset.SUPERSCRIPT : BaselineOffset.SUBSCRIPT
  }
  if (style.color) data.cl = { rgb: style.color }
  if (style.fill) data.bg = { rgb: style.fill }
  if (style.border) data.bd = borders(style.border)

  const horizontal = horizontalAlign(style.hAlign)
  if (horizontal !== undefined) data.ht = horizontal
  if (style.rotation) {
    data.tr = style.rotation === 255
      ? { a: 0, v: BooleanNumber.TRUE }
      : { a: style.rotation <= 90 ? style.rotation : -(style.rotation - 90), v: BooleanNumber.FALSE }
  }
  if (style.indent) {
    // Excel のインデント 1 段は、およそ全角 1 文字分
    data.pd = { l: style.indent * 12 }
  }
  if (style.numberFormat) data.n = { pattern: style.numberFormat }
  return data
}

function borders(border: NonNullable<CellStyle['border']>): IBorderData {
  const data: IBorderData = {}
  if (border.top) data.t = side(border.top)
  if (border.right) data.r = side(border.right)
  if (border.bottom) data.b = side(border.bottom)
  if (border.left) data.l = side(border.left)
  if (border.diagonalDown) data.tl_br = side(border.diagonalDown)
  if (border.diagonalUp) data.bl_tr = side(border.diagonalUp)
  return data
}

const BORDER_STYLES: Record<string, BorderStyleTypes> = {
  thin: BorderStyleTypes.THIN,
  hair: BorderStyleTypes.HAIR,
  dotted: BorderStyleTypes.DOTTED,
  dashed: BorderStyleTypes.DASHED,
  dashDot: BorderStyleTypes.DASH_DOT,
  dashDotDot: BorderStyleTypes.DASH_DOT_DOT,
  double: BorderStyleTypes.DOUBLE,
  medium: BorderStyleTypes.MEDIUM,
  mediumDashed: BorderStyleTypes.MEDIUM_DASHED,
  mediumDashDot: BorderStyleTypes.MEDIUM_DASH_DOT,
  mediumDashDotDot: BorderStyleTypes.MEDIUM_DASH_DOT_DOT,
  slantDashDot: BorderStyleTypes.SLANT_DASH_DOT,
  thick: BorderStyleTypes.THICK,
}

function side(border: BorderSide): IBorderStyleData {
  return {
    s: BORDER_STYLES[border.style] ?? BorderStyleTypes.THIN,
    cl: { rgb: border.color },
  }
}

function horizontalAlign(align: string | undefined): HorizontalAlign | undefined {
  switch (align) {
    case 'left':
    case 'fill':
      return HorizontalAlign.LEFT
    case 'center':
    case 'centerContinuous':
      return HorizontalAlign.CENTER
    case 'right':
      return HorizontalAlign.RIGHT
    case 'justify':
      return HorizontalAlign.JUSTIFIED
    case 'distributed':
      return HorizontalAlign.DISTRIBUTED
    default:
      return undefined
  }
}

/**
 * Univer の書式データを、保存できる形（Excel の考え方のまま）に戻す。
 * `toStyleData` の逆向き。
 */
export function fromStyleData(data: IStyleData | null | undefined): CellStyle {
  const style: CellStyle = {}
  if (!data) return style

  if (data.ff) style.fontName = data.ff
  if (data.fs) style.fontSize = data.fs
  if (data.bl === BooleanNumber.TRUE) style.bold = true
  if (data.it === BooleanNumber.TRUE) style.italic = true
  if (data.st?.s === BooleanNumber.TRUE) style.strike = true
  if (data.ul?.s === BooleanNumber.TRUE) {
    style.underline = data.ul.t === TextDecoration.DOUBLE ? 'double' : 'single'
  }
  if (data.va === BaselineOffset.SUPERSCRIPT) style.vertAlign = 'superscript'
  if (data.va === BaselineOffset.SUBSCRIPT) style.vertAlign = 'subscript'
  if (data.cl?.rgb) style.color = toHex(data.cl.rgb)
  if (data.bg?.rgb) style.fill = toHex(data.bg.rgb)

  const border: NonNullable<CellStyle['border']> = {}
  if (data.bd?.t) border.top = fromSide(data.bd.t)
  if (data.bd?.r) border.right = fromSide(data.bd.r)
  if (data.bd?.b) border.bottom = fromSide(data.bd.b)
  if (data.bd?.l) border.left = fromSide(data.bd.l)
  if (data.bd?.tl_br) border.diagonalDown = fromSide(data.bd.tl_br)
  if (data.bd?.bl_tr) border.diagonalUp = fromSide(data.bd.bl_tr)
  if (Object.keys(border).length > 0) style.border = border

  const horizontal = HORIZONTAL_NAMES[data.ht ?? HorizontalAlign.UNSPECIFIED]
  if (horizontal) style.hAlign = horizontal
  const vertical = VERTICAL_NAMES[data.vt ?? VerticalAlign.UNSPECIFIED]
  if (vertical) style.vAlign = vertical
  if (data.tb === WrapStrategy.WRAP) style.wrap = true
  if (data.pd?.l) style.indent = Math.round(data.pd.l / 12)
  if (data.tr) {
    // Excel は 0〜90 が反時計回り、91〜180 が時計回り、255 が縦書き
    style.rotation = data.tr.v === BooleanNumber.TRUE
      ? 255
      : data.tr.a >= 0 ? data.tr.a : 90 - data.tr.a
  }
  if (data.n?.pattern) style.numberFormat = data.n.pattern
  return style
}

const HORIZONTAL_NAMES: Record<number, string | undefined> = {
  [HorizontalAlign.LEFT]: 'left',
  [HorizontalAlign.CENTER]: 'center',
  [HorizontalAlign.RIGHT]: 'right',
  [HorizontalAlign.JUSTIFIED]: 'justify',
  [HorizontalAlign.DISTRIBUTED]: 'distributed',
}

const VERTICAL_NAMES: Record<number, string | undefined> = {
  [VerticalAlign.TOP]: 'top',
  [VerticalAlign.MIDDLE]: 'center',
  [VerticalAlign.BOTTOM]: 'bottom',
}

function fromSide(side: IBorderStyleData): BorderSide {
  const name = Object.entries(BORDER_STYLES).find(([, value]) => value === side.s)?.[0]
  return { style: name ?? 'thin', color: toHex(side.cl?.rgb) }
}

/** `rgb(0,0,0)` のような書き方も `#000000` に直す */
function toHex(color: string | null | undefined | void): string {
  if (!color) return '#000000'
  if (color.startsWith('#')) return color.length === 4
    ? `#${color[1]}${color[1]}${color[2]}${color[2]}${color[3]}${color[3]}`
    : color.slice(0, 7).toLowerCase()
  const numbers = color.match(/\d+/g)
  if (!numbers || numbers.length < 3) return '#000000'
  return `#${numbers.slice(0, 3).map(n => Number(n).toString(16).padStart(2, '0')).join('')}`
}

function verticalAlign(align: string | undefined): VerticalAlign {
  switch (align) {
    case 'top':
      return VerticalAlign.TOP
    case 'center':
    case 'justify':
    case 'distributed':
      return VerticalAlign.MIDDLE
    default:
      return VerticalAlign.BOTTOM
  }
}
