/** 航海日志仅从本次公开投影绘制，切席和回放时替换全部记录。 */
'use strict'
const element = id => document.getElementById(id)
function node(tag, text, className) {
  const el = document.createElement(tag)
  if (text != null) el.textContent = text
  if (className) el.className = className
  return el
}

let scope
let previousRound

function renderRounds(view) {
  const rounds = [...(view.public_state.round_history ?? [])].reverse()
  const list = element('log')
  const filter = element('filter')
  const jump = element('jump')
  const key = JSON.stringify([view.room_id, view.viewer_id])
  const reset = scope !== key || previousRound > view.round_num
  const seatName = i => view.players[i].seat_no + '号 ' + view.players[i].display_name
  const previousSeat = reset ? '' : filter.value
  filter.replaceChildren(new Option('全部导航队', ''), ...view.players.map((_, i) => new Option(seatName(i), i)))
  filter.value = previousSeat

  function display(clear, target) {
    const visible = rounds.filter(r => !filter.value ||
      [r.captain, r.mate, r.navigator, ...(r.relief ?? [])].includes(Number(filter.value)))
    const saved = new Map()
    if (!clear) {
      for (const item of list.querySelectorAll('details')) saved.set(item.dataset.key, item.open)
    }
    const oldScroll = clear ? 0 : list.parentElement.scrollTop
    const focus = target || (!clear && jump.value)
    jump.replaceChildren(new Option('定位轮次', ''), ...visible.map(r => new Option('第 ' + r.round + ' 轮', r.round)))
    jump.disabled = !visible.length
    if (focus) jump.value = focus
    function restore(box, id, initial) {
      box.dataset.key = id
      box.open = saved.get(id) ?? initial
    }
    list.replaceChildren(...visible.map((r, index) => {
      const item = node('li')
      const body = node('details', undefined, 'round')
      restore(body, 'r' + r.round, target ? String(r.round) === target : index === 0)
      const title = node('summary')
      title.append(node('strong', '第 ' + r.round + ' 轮'),
        node('span', r.ballot?.status || (r.round === view.round_num ? view.public_state.phase_label : '换任')))
      if (r.course) title.append(node('small', r.course))
      const team = node('div', undefined, 'team')
      for (const [role, seat] of [['船长', r.captain], ['中尉', r.mate], ['领航员', r.navigator]]) {
        if (seat == null) continue
        team.append(node('span', role), node('b', seatName(seat)))
      }
      body.append(title, team)
      if (r.ballot) {
        const tally = ballotPanel(view, r, false, true)
        restore(tally, 'b' + r.round, false)
        body.append(tally)
      }
      const news = node('ol', undefined, 'news')
      for (const line of r.news) news.append(node('li', line))
      body.append(news)
      if (r.speech.length || r.omitted) {
        const talk = node('details', undefined, 'speech')
        restore(talk, 's' + r.round, false)
        talk.append(node('summary', '甲板发言 · ' + (r.speech.length + (r.omitted ?? 0)) + ' 条'))
        if (r.omitted) talk.append(node('p', '较早的 ' + r.omitted + ' 条发言请在本轮回放中查看。'))
        for (const [s, text] of r.speech) {
          const line = node('p')
          line.append(node('b', seatName(s) + '　'), text)
          talk.append(line)
        }
        body.append(talk)
      }
      item.append(body)
      return item
    }))
    if (!visible.length) list.append(node('li', '这位船员尚未加入导航队。'))
    const chosen = target && list.querySelector('details[open]')
    list.parentElement.scrollTop = chosen
      ? chosen.getBoundingClientRect().top - list.getBoundingClientRect().top : oldScroll
  }
  filter.onchange = () => display(true)
  jump.onchange = () => display(true, jump.value)
  display(reset || previousRound !== view.round_num)
  previousRound = view.round_num
  scope = key
}

function renderLogbook(view) {
  const state = view.public_state
  element('log-round').textContent = '第 ' + view.round_num + ' 轮'
  if (element('log')) return renderRounds(view)
  const list = element('dialogue-list')
  if (list) {
    const events = state.dialogue_history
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
    const shown = state.round_history?.findLast(r => r.ballot)?.ballot.shown ?? state.last_ballot
    if (shown?.[index] != null) counts.push('最近亮筹 ' + shown[index])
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
