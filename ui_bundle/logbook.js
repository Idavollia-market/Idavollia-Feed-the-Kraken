/** 航海日志仅从本次公开投影绘制，切席和回放时替换全部记录。 */
'use strict'
const element = id => document.getElementById(id)
function node(tag, text, className) {
  const el = document.createElement(tag)
  if (text != null) el.textContent = text
  if (className) el.className = className
  return el
}

function renderLogbook(view) {
  const state = view.public_state
  element('log-round').textContent = '第 ' + view.round_num + ' 轮'
  const list = element('log') || element('dialogue-list')
  if (list) {
    const events = list.id === 'log' ? state.action_history : state.dialogue_history
    list.replaceChildren(...(events ?? []).slice().reverse().map((entry) => node('li', entry)))
    return
  }
  const rows = state.crew.map((crew, index) => {
    const player = view.players.find(p => p.actor_id === crew.id) ?? view.players[index]
    const item = node('li', undefined, crew.aboard ? '' : 'away')
    item.dataset.anchor = 'seat:' + crew.id
    const name = node('span', player.display_name, 'name')
    const labels = [...(crew.badges ?? [])]
    if (crew.role) labels.push(crew.role)
    if (crew.character) labels.push(crew.character + (crew.used ? '（已用）' : '（可用）'))
    for (const faction of crew.excluded_factions ?? []) labels.push('排除' + faction)
    if (crew.resume?.length) labels.push('履历　' + crew.resume.join('、'))
    if (labels.length) name.append(node('small', labels.join(' · '), 'history'))
    const counts = []
    if (crew.guns != null) counts.push('枪筹 ' + crew.guns)
    if (state.last_ballot?.[index] != null) counts.push('上次亮筹 ' + state.last_ballot[index])
    item.append(node('span', String(player.seat_no).padStart(2, '0'), 'number'), name, node('small', counts.join(' / '), 'status'))
    return item
  })
  element('crew').replaceChildren(...rows)
}
window.addEventListener('message', ({source, data}) => {
  if (source === parent && data?.type === 'view_sync' && data.view) renderLogbook(data.view)
})
const book = element('logbook')
new ResizeObserver(() => {
  const height = Math.ceil(book.getBoundingClientRect().height + document.body.getBoundingClientRect().top)
  parent.postMessage({type:'resize', height}, '*')
}).observe(book)
parent.postMessage({type:'ready'}, '*')
