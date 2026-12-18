/**
 * 航海日志与本席操作。使用当前投影里的牌桌锚点，按授权事件绘制入册与揭牌。
 */
'use strict'

const flyers = element('flyers')

function scene() {
  return view.ui_directives
    .flatMap((item) => item.component === 'row' ? item.children : [item])
    .find((item) => item.component === 'table_scene')
}

function renderCrew() {
  const state = view.public_state
  const table = scene()
  const rows = state.crew.map((crew, index) => {
    const player = view.players[index]
    const item = node('li', undefined, crew.aboard ? '' : 'away')
    item.dataset.anchor = 'seat:' + crew.id
    const name = node('span', player.display_name, 'name')
    const labels = [...(crew.badges ?? [])]
    if (crew.role) labels.push(crew.role)
    if (crew.character) labels.push(crew.character + (crew.used ? '（已用）' : '（可用）'))
    for (const faction of crew.excluded_factions ?? []) labels.push('排除' + faction)
    const resume = table?.seats.find((seat) => seat.actor_id === crew.id)?.shown || []
    if (resume.length) labels.push('履历：' + resume.map((card) => card.alt).join('、'))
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

  const pile = node('span', '日志 ' + state.logbook_count)
  pile.dataset.anchor = 'pile:logbook'
  const parts = [pile, node('span', '牌库 ' + state.draw_count), node('span', '暗弃 ' + state.discard_count), node('span', '哗变门槛 ' + state.threshold)]
  const last = table?.zones.find((zone) => zone.id === 'course')?.cards[0]
  if (last) {
    const shown = node('span')
    shown.dataset.anchor = 'instance:last_course'
    shown.append(artwork(last.asset_id), last.alt)
    parts.push(shown)
  }
  for (const rite of state.rituals ?? []) {
    const mark = artwork({ '皈依教团': 'conversion', '教团搜查': 'cult_search', '教团军需': 'stash' }[rite], rite)
    mark.title = mark.alt
    parts.push(mark)
  }
  element('course').replaceChildren(...parts)
}

mountPanel({
  render: renderCrew,
  controls: () => renderControls(view.allowed_actions, true),
  onComplete: () => flyers.replaceChildren(),
  onGroup({ cues, anchors }, previousAnchors) {
    flyers.replaceChildren()
    for (const cue of cues) {
      const positions = new Map(anchors)
      const from = window.AtpSandboxMotion.anchorKey(cue.from)
      if (previousAnchors.has(from)) positions.set(from, previousAnchors.get(from))
      window.AtpSandboxMotion.spawnFlyer(flyers, positions, cue, assetUrl)
    }
  },
})
