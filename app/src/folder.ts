// 左パネルの「フォルダ」表示（計画書 §4.1 の Explorer メタファ）。
//
// 見せるのは「同じフォルダにあるファイル」。版の数や最後の保存者を添えて、
// 競合コピーはもとのファイルの下にぶら下げる。バージョン管理の言葉は出さない。

export interface FileEntry {
  path: string
  name: string
  kind: 'sier' | 'xlsx'
  size: number
  /** ISO 8601 */
  modified: string
  /** 競合コピーなら、もとのファイルの名前 */
  conflictOf?: string
  conflictLabel?: string
  /** `.sier` なら版の数 */
  revisions?: number
  author?: string
  message?: string
  /** 読めなかった理由 */
  problem?: string
}

export interface Folder {
  path: string
  name: string
  parent?: string
  files: FileEntry[]
}

export interface FolderHandlers {
  /** そのファイルを開く */
  onOpen: (file: FileEntry) => void
  /** 履歴ごと複製する */
  onDuplicate: (file: FileEntry) => void
  /** 競合コピーを取り込む */
  onMerge: (file: FileEntry) => void
  /** 別のフォルダへ移動する */
  onFolder: (path: string) => void
  onRefresh: () => void
}

export function renderFolder(
  container: HTMLElement,
  folder: Folder,
  currentPath: string,
  handlers: FolderHandlers,
) {
  container.replaceChildren()

  const head = element('div', 'folder-head')
  head.append(element('div', 'panel-title', folder.name || folder.path))
  const buttons = element('div', 'folder-actions')
  if (folder.parent) {
    buttons.append(button('上のフォルダへ', () => handlers.onFolder(folder.parent!)))
  }
  buttons.append(button('読み直す', handlers.onRefresh))
  head.append(buttons)
  container.append(head)

  if (folder.files.length === 0) {
    container.append(element('div', 'changes-empty', '開けるファイルがありません'))
    return
  }

  const list = element('div', 'files')
  for (const file of folder.files) {
    list.append(fileRow(file, isCurrent(file, currentPath), handlers))
  }
  container.append(list)
}

/**
 * 今開いているファイルかどうか。
 *
 * ブラウザでの確認時はファイル名だけを持っていることがあるので、名前でも見る。
 */
export function isCurrent(file: FileEntry, currentPath: string): boolean {
  if (!currentPath) return false
  return file.path === currentPath || file.name === currentPath.replace(/^.*[\\/]/, '')
}

function fileRow(file: FileEntry, current: boolean, handlers: FolderHandlers): HTMLElement {
  const row = element('div', `file${current ? ' current' : ''}${file.conflictOf ? ' conflict' : ''}`)

  const open = element('button', 'file-open')
  const name = element('span', 'file-name', file.name)
  if (file.conflictLabel) name.append(element('span', 'file-badge', '競合コピー'))
  open.append(name)
  open.append(element('span', 'file-sub', describe(file)))
  if (file.message) open.append(element('span', 'file-note', `「${file.message}」`))
  open.addEventListener('click', () => handlers.onOpen(file))
  row.append(open)

  const actions = element('div', 'file-actions')
  if (file.conflictOf && !current) {
    actions.append(button('取り込む', () => handlers.onMerge(file)))
  }
  actions.append(button('複製', () => handlers.onDuplicate(file)))
  row.append(actions)
  return row
}

/** そのファイルの説明（版の数・保存者・更新時刻） */
function describe(file: FileEntry): string {
  if (file.problem) return `読めません（${file.problem}）`

  const parts: string[] = []
  parts.push(file.revisions === undefined ? '履歴なし（xlsx）' : `${file.revisions} 版`)
  if (file.author) parts.push(file.author)
  parts.push(formatDate(file.modified))
  if (file.conflictLabel) parts.push(file.conflictLabel)
  return parts.join('　')
}

function button(label: string, onClick: () => void): HTMLButtonElement {
  const node = document.createElement('button')
  node.className = 'file-action'
  node.textContent = label
  node.addEventListener('click', onClick)
  return node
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
