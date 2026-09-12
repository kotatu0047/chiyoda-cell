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
