/**
 * 悬浮航海日志与常驻航行计数。按授权事件绘制入册与揭牌。
 */
'use strict'

const flyers = element('flyers')
const navAssets = {
  '西 · 武装': 'armed',
  '东 · 缴械': 'disarmed',
  '西 · 醉酒': 'red_rum',
  '北 · 教团起义': 'uprising',
  '西 · 望远镜': 'telescope',
  '西 · 美人鱼': 'mermaid',
  '东 · 醉酒': 'blue_rum',
}

function renderLogbook() {
  const state = view.public_state
  const rows = state.crew.map((crew, index) => {
    const player = view.players[index]
    const item = node('li', undefined, crew.aboard ? '' : 'away')
    item.dataset.anchor = 'seat:' + crew.id
    const name = node('span', player.display_name, 'name')
    const labels = [...(crew.badges ?? [])]
    if (crew.role) labels.push(crew.role)
    if (crew.character) labels.push(crew.character + (crew.used ? '（已用）' : '（可用）'))
    for (const faction of crew.excluded_factions ?? []) labels.push('排除' + faction)
    if (crew.resume?.length) labels.push('履历：' + crew.resume.join('、'))
    if (labels.length) name.append(node('small', labels.join(' · '), 'history'))
    const counts = []
    if (crew.guns != null) counts.push('枪筹 ' + crew.guns)
    if (state.last_ballot?.[index] != null) counts.push('上次亮筹 ' + state.last_ballot[index])
    item.append(node('span', String(player.seat_no).padStart(2, '0'), 'number'), name, node('small', counts.join(' / '), 'status'))
    return item
  })
  element('crew').replaceChildren(...rows)
  element('log').replaceChildren(...(state.action_history ?? []).slice().reverse().map((entry) => node('li', entry)))
  element('journal').hidden = !state.action_history?.length
  const dialogue = Array.isArray(state.dialogue_history) ? state.dialogue_history : []
  element('dialogue-list').replaceChildren(...dialogue.slice().reverse().map((entry) => node('li', entry)))
  element('dialogue').hidden = dialogue.length === 0

  renderCourse(state)
}

function counter(label, value) {
  const stat = node('span', label)
  stat.append(node('strong', value))
  return stat
}

function renderCourse(state) {
  const counts = node('div', undefined, 'counts')
  const pile = counter('日志牌', state.logbook_count)
  pile.dataset.anchor = 'pile:logbook'
  counts.append(pile, counter('牌库', state.draw_count), counter('暗弃', state.discard_count), counter('哗变门槛', state.threshold))
  const parts = [counts]
  if (state.last_card) {
    const shown = node('span')
    shown.dataset.anchor = 'instance:last_course'
    const asset = navAssets[state.last_card]
    if (asset) shown.append(artwork(asset, state.last_card))
    shown.append(state.last_card)
    parts.push(shown)
  }
  for (const rite of state.rituals ?? []) {
    const mark = artwork({ '皈依教团': 'conversion', '教团搜查': 'cult_search', '教团军需': 'stash' }[rite], rite)
    mark.title = mark.alt
    parts.push(mark)
  }
  element('course').replaceChildren(...parts)
}

function playCards(cues, anchors, previousAnchors) {
  for (const cue of cues) {
    const positions = new Map(anchors)
    const from = window.AtpSandboxMotion.anchorKey(cue.from)
    if (previousAnchors.has(from)) positions.set(from, previousAnchors.get(from))
    window.AtpSandboxMotion.spawnFlyer(flyers, positions, cue, assetUrl)
  }
}
