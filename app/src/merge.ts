// 競合コピーの取り込み画面（スプリットビュー、計画書 §4.3）。
// 自分の内容と相手の内容を左右に並べ、セルごとにどちらを採るかを選ぶ。

import type { MergePlan } from './source'

export type Choice = 'ours' | 'theirs'

export interface MergeHandlers {
  onApply: (choices: Choice[]) => Promise<void>
  onCancel: () => void
}

export function showMergeDialog(
  container: HTMLElement,
  label: string,
  plan: MergePlan,
  handlers: MergeHandlers,
) {
  // 既定は「自分のまま」。勝手に相手の内容で上書きしない
  const choices: Choice[] = plan.conflicts.map(() => 'ours')

  const dialog = element('div', 'dialog')
  dialog.append(element('h2', '', `競合コピーを取り込む（${label}）`))

  const parts = []
  if (plan.structural.length > 0) {
    const rows = plan.structural
      .map(s => `${s.shift.insert ? '挿入' : '削除'} ${s.shift.count} ${s.shift.axis === 'row' ? '行' : '列'}`)
      .join('、')
    parts.push(`相手が変えた行・列（${rows}）`)
  }
  parts.push(`そのまま取り込めるセル ${plan.automatic.length} 個`)
  parts.push(
    plan.conflicts.length === 0 ? '衝突はありません' : `どちらか選ぶセル ${plan.conflicts.length} 個`,
  )
  dialog.append(element('p', '', `${parts.join('、')}。`))
  for (const note of plan.notes) {
    dialog.append(element('p', 'note', `注意: ${note}`))
  }

  if (plan.conflicts.length > 0) {
    const table = document.createElement('table')
    table.className = 'conflicts'
    table.append(headerRow())
    plan.conflicts.forEach((conflict, index) => {
      table.append(conflictRow(conflict, index, choices))
    })
    dialog.append(table)
  }

  const actions = element('div', 'actions')
  const apply = document.createElement('button')
  apply.className = 'tool primary'
  apply.textContent = '取り込んで保存'
  apply.addEventListener('click', () => {
    apply.disabled = true
    handlers.onApply(choices).finally(() => close(container))
  })
  const cancel = document.createElement('button')
  cancel.className = 'tool'
  cancel.textContent = 'やめる'
  cancel.addEventListener('click', () => {
    close(container)
    handlers.onCancel()
  })
  actions.append(apply, cancel)
  dialog.append(actions)

  container.replaceChildren(dialog)
  container.hidden = false
}

export function close(container: HTMLElement) {
  container.replaceChildren()
  container.hidden = true
}

function headerRow(): HTMLElement {
  const row = document.createElement('tr')
  for (const text of ['セル', '元の内容', '自分の内容', '相手の内容']) {
    const cell = document.createElement('th')
    cell.textContent = text
    row.append(cell)
  }
  return row
}

function conflictRow(
  conflict: MergePlan['conflicts'][number],
  index: number,
  choices: Choice[],
): HTMLElement {
  const row = document.createElement('tr')
  row.append(cell(`${conflict.sheet} ${columnName(conflict.col)}${conflict.row + 1}`, 'place'))
  row.append(cell(conflict.base ?? '（空）', 'base'))

  const ours = cell(conflict.ours ?? '（空）', 'side selected')
  const theirs = cell(conflict.theirs ?? '（空）', 'side')
  const pick = (choice: Choice) => {
    choices[index] = choice
    ours.classList.toggle('selected', choice === 'ours')
    theirs.classList.toggle('selected', choice === 'theirs')
  }
  ours.addEventListener('click', () => pick('ours'))
  theirs.addEventListener('click', () => pick('theirs'))
  row.append(ours, theirs)
  return row
}

function cell(text: string, className: string): HTMLTableCellElement {
  const node = document.createElement('td')
  node.className = className
  node.textContent = text
  return node
}

/** 0 → A、26 → AA */
function columnName(col: number): string {
  let name = ''
  let n = col + 1
  while (n > 0) {
    name = String.fromCharCode(65 + ((n - 1) % 26)) + name
    n = Math.floor((n - 1) / 26)
  }
  return name
}

function element(tag: string, className: string, text?: string): HTMLElement {
  const node = document.createElement(tag)
  if (className) node.className = className
  if (text !== undefined) node.textContent = text
  return node
}
