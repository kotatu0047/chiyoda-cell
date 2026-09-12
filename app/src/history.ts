// 左側の履歴パネル。版の一覧と、その版での変更の一覧を出す。

import type { History, LineDiff, RevisionInfo, WorkbookDiff } from './diff'

export interface HistoryHandlers {
  onSelect: (revision: number) => void
  onToggleHighlight: (enabled: boolean) => void
  onSelectCell: (sheet: string, row: number, col: number) => void
}

export function renderHistory(
  container: HTMLElement,
  history: History,
  selected: number,
  highlight: boolean,
  diff: WorkbookDiff | null,
  handlers: HistoryHandlers,
) {
  container.replaceChildren()
  container.append(element('div', 'panel-title', history.file))

  const list = element('div', 'revisions')
  for (const revision of history.revisions) {
    list.append(revisionRow(revision, revision.id === selected, handlers))
  }
  container.append(list)

  const toggle = document.createElement('label')
  toggle.className = 'toggle'
  const checkbox = document.createElement('input')
  checkbox.type = 'checkbox'
  checkbox.checked = highlight
  checkbox.addEventListener('change', () => handlers.onToggleHighlight(checkbox.checked))
  toggle.append(checkbox, document.createTextNode(' 変更したセルに色を付ける'))
  container.append(toggle)

  if (diff) {
    container.append(element('div', 'panel-title', 'この版での変更'))
    container.append(changeList(diff, handlers))
  }
}

function revisionRow(revision: RevisionInfo, selected: boolean, handlers: HistoryHandlers): HTMLElement {
  const row = element('button', `revision${selected ? ' selected' : ''}`)
  row.append(element('div', 'revision-head', `版 ${revision.id}　${formatDate(revision.createdAt)}`))
  row.append(element('div', 'revision-message', revision.message || '（メモなし）'))
  const changes = revision.changes
  const summary = changes
    ? `${revision.author}　+${changes.addedLines} / -${changes.removedLines} 行、${changes.changedCells} セル変更`
    : `${revision.author}　最初の版`
  row.append(element('div', 'revision-sub', summary))
  row.addEventListener('click', () => handlers.onSelect(revision.id))
  return row
}

function changeList(diff: WorkbookDiff, handlers: HistoryHandlers): HTMLElement {
  const list = element('div', 'changes')
  for (const sheet of diff.sheets) {
    const changed = sheet.lines.filter(line => line.kind !== 'equal')
    if (changed.length === 0 && sheet.status === 'common') continue

    const label = sheet.status === 'added' ? '（追加されたシート）'
      : sheet.status === 'removed' ? '（削除されたシート）'
        : ''
    list.append(element('div', 'changes-sheet', `${sheet.name}${label}`))
    for (const line of changed) {
      list.append(changeRow(sheet.name, line, handlers))
    }
  }
  if (list.childElementCount === 0) list.append(element('div', 'changes-empty', '変更はありません'))
  return list
}

function changeRow(sheetName: string, line: LineDiff, handlers: HistoryHandlers): HTMLElement {
  const row = element('button', `change change-${line.kind}`)
  const rowNumber = (line.newRow ?? line.oldRow ?? 0) + 1
  row.append(element('span', 'change-row', `${rowNumber} 行目`))

  const text = element('span', 'change-text')
  for (const segment of line.segments) {
    const tag = segment.change === 'insert' ? 'ins' : segment.change === 'delete' ? 'del' : 'span'
    const part = document.createElement(tag)
    part.textContent = segment.text.replace(/\t/g, ' ⇥ ')
    text.append(part)
  }
  row.append(text)

  const column = line.cells[0]?.col ?? 0
  row.addEventListener('click', () => {
    handlers.onSelectCell(sheetName, line.newRow ?? line.oldRow ?? 0, column)
  })
  return row
}

function element(tag: string, className: string, text?: string): HTMLElement {
  const node = document.createElement(tag)
  node.className = className
  if (text !== undefined) node.textContent = text
  return node
}

/** `2026-09-12T03:28:19Z` → `2026/09/12 12:28`（表示は地元の時刻） */
function formatDate(iso: string): string {
  const date = new Date(iso)
  if (Number.isNaN(date.getTime())) return iso
  const pad = (n: number) => String(n).padStart(2, '0')
  return `${date.getFullYear()}/${pad(date.getMonth() + 1)}/${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}`
}
