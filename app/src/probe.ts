// 画面の動きを、人が触らずに確かめるための点検（開発時だけ動く）。
//
// `?probe=1` を付けて開くと、決まった手順（セルの書き換え・移動・結合…）を順に実行し、
// そのたびに「保存待ちの編集」がどうなったかを `#probe` に JSON で書き出す。
// `tools/ui-check.mjs` が、ヘッドレスの Chrome でそれを読んで合否を出す。
//
// 本番の作りには入らない（`import.meta.env.DEV` の中でだけ読み込む）。

import type { FUniver } from '@univerjs/core/facade'

/** main.ts が持っている「保存待ちの編集」。中身は見ず、数と鍵だけを見る */
export interface ProbeState {
  edits: Map<string, unknown>
  structural: unknown[]
  sheets: Map<string, { kind: string }>
  workbook: { kind: string }[]
  styleDirty: Set<string>
  drawings: Map<string, unknown>
  unsavable: Set<string>
}

interface Result {
  name: string
  ok: boolean
  detail: string
}

/** 1 つの手順の結果（どんな編集が溜まったか） */
interface Snapshot {
  edits: string[]
  structural: number
  sheets: string[]
  workbook: string[]
  styleDirty: string[]
  unsavable: string[]
}

export async function runProbe(api: FUniver, state: ProbeState): Promise<Result[]> {
  const workbook = api.getActiveWorkbook()
  const sheet = workbook?.getActiveSheet()
  if (!workbook || !sheet) return [{ name: '準備', ok: false, detail: 'シートを開けません' }]

  const results: Result[] = []
  const check = async (name: string, action: () => unknown, expect: (s: Snapshot) => string) => {
    clear(state)
    try {
      // 命令が「できなかった」を返したときも、点検としては失敗にする
      if ((await action()) === false) {
        results.push({ name, ok: false, detail: '操作そのものが通りませんでした' })
        return
      }
    } catch (error) {
      results.push({ name, ok: false, detail: `操作が失敗しました: ${error}` })
      return
    }
    // ミューテーションは同期で届くが、facade の後始末を待つために 1 拍おく
    await new Promise(resolve => setTimeout(resolve, 50))
    const problem = expect(snapshot(state))
    results.push({ name, ok: problem === '', detail: problem || 'ok' })
  }

  await check(
    'セルの値を書き換える',
    () => sheet.getRange(3, 1).setValue('点検用の値'),
    s => want(s.edits.length >= 1, `編集が溜まっていない（${s.edits.join(',')}）`)
      || want(s.unsavable.length === 0, `保存できない扱いになっている（${s.unsavable}）`),
  )

  await check(
    'セルを移動する（切り取り・貼り付け）',
    () => api.executeCommand('sheet.command.move-range', {
      fromRange: { startRow: 3, endRow: 3, startColumn: 0, endColumn: 0 },
      toRange: { startRow: 20, endRow: 20, startColumn: 0, endColumn: 0 },
    }),
    s => want(s.edits.length >= 2, `元と先の両方が溜まっていない（${s.edits.join(',')}）`)
      || want(s.styleDirty.length >= 2, `書式が付いてこない（${s.styleDirty.join(',')}）`)
      || want(s.unsavable.length === 0, `保存できない扱いになっている（${s.unsavable}）`),
  )

  await check(
    'セルを結合する',
    () => sheet.getRange(1, 1, 1, 3).merge(),
    s => want(s.sheets.includes('merge'), `結合が溜まっていない（${s.sheets.join(',')}）`)
      || want(s.unsavable.length === 0, `保存できない扱いになっている（${s.unsavable}）`),
  )

  await check(
    '行の高さを変える',
    () => sheet.setRowHeightsForced(2, 1, 40),
    s => want(s.sheets.includes('resize'), `高さが溜まっていない（${s.sheets.join(',')}）`)
      || want(s.unsavable.length === 0, `保存できない扱いになっている（${s.unsavable}）`),
  )

  await check(
    '行を隠す',
    () => sheet.hideRows(5, 1),
    s => want(s.sheets.includes('hide'), `非表示が溜まっていない（${s.sheets.join(',')}）`)
      || want(s.unsavable.length === 0, `保存できない扱いになっている（${s.unsavable}）`),
  )

  await check(
    'ウィンドウ枠を固定する',
    () => sheet.setFreeze({ startRow: 3, startColumn: 1, ySplit: 3, xSplit: 1 }),
    s => want(s.sheets.includes('freeze'), `固定が溜まっていない（${s.sheets.join(',')}）`)
      || want(s.unsavable.length === 0, `保存できない扱いになっている（${s.unsavable}）`),
  )

  await check(
    'シート見出しの色を変える',
    () => sheet.setTabColor('#00b050'),
    s => want(s.sheets.includes('tabColor'), `色が溜まっていない（${s.sheets.join(',')}）`)
      || want(s.unsavable.length === 0, `保存できない扱いになっている（${s.unsavable}）`),
  )

  await check(
    '行を挿入する',
    () => sheet.insertRows(2, 1),
    s => want(s.structural === 1, `行の挿入が溜まっていない（${s.structural} 件）`)
      || want(s.unsavable.length === 0, `保存できない扱いになっている（${s.unsavable}）`),
  )

  await check(
    'シートを足す',
    () => workbook.create('点検用シート', 10, 5),
    s => want(s.workbook.includes('addSheet'), `シートの追加が溜まっていない（${s.workbook.join(',')}）`)
      || want(s.unsavable.length === 0, `保存できない扱いになっている（${s.unsavable}）`),
  )

  await check(
    'まだ保存できない操作は警告する（行の移動）',
    () => api.executeCommand('sheet.command.move-rows', {
      // rangeType 1 = 行ぜんぶ。選んでいる行の代わりに range で渡す
      range: { startRow: 4, endRow: 4, startColumn: 0, endColumn: 5, rangeType: 1 },
      fromRange: { startRow: 4, endRow: 4, startColumn: 0, endColumn: 5, rangeType: 1 },
      toRange: { startRow: 8, endRow: 8, startColumn: 0, endColumn: 5, rangeType: 1 },
    }),
    s => want(s.unsavable.length > 0, '警告が出ていない（黙って失われる）'),
  )

  clear(state)
  return results
}

function want(condition: boolean, problem: string): string {
  return condition ? '' : problem
}

function snapshot(state: ProbeState): Snapshot {
  return {
    edits: [...state.edits.keys()],
    structural: state.structural.length,
    sheets: [...state.sheets.values()].map(edit => edit.kind),
    workbook: state.workbook.map(edit => edit.kind),
    styleDirty: [...state.styleDirty],
    unsavable: [...state.unsavable],
  }
}

function clear(state: ProbeState) {
  state.edits.clear()
  state.structural.length = 0
  state.sheets.clear()
  state.workbook.length = 0
  state.styleDirty.clear()
  state.drawings.clear()
  state.unsavable.clear()
}

/** 結果を、外から読み取れるように書き出す */
export function showProbeResults(results: Result[]) {
  const node = document.createElement('pre')
  node.id = 'probe'
  node.style.display = 'none'
  node.textContent = JSON.stringify(results)
  document.body.append(node)
}
