/**
 * 海图与船位。航行牌和地图在同一面板内调度演出。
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

let activeRoute
let selectedRoute
let cardRoute
let shipAnimation

function showRoute(route) {
  activeRoute = route ? chartPoint(route.hex) : undefined
  for (const item of element('routes').children) {
    item.setAttribute('aria-pressed', String(item.dataset.direction === route?.direction))
  }
  const info = element('route-detail')
  if (info) {
    info.textContent = route ? [
      route.direction + ' → ' + route.place,
      route.supply ? '先补给至至少三枚枪筹' : '',
      route.port ? '终港 · ' + route.port + '阵营目标，跳过牌面效果' :
        route.site_effect ? '先处理海域行动 · ' + route.site_effect : '随后结算航行牌效果'
    ].filter(Boolean).join('。') : ''
  }
  drawWake()
}

// 仅响应当前手牌草稿，不向宿主发送预览，也不推断密封牌的来源。
function previewCard(ticket) {
  const box = element('preview')
  const face = box && handCard(ticket)?.face
  const card = face && view.public_state.navigation_rules?.find(rule => rule.face === face)
  cardRoute = card && view.public_state.routes?.find(r => r.direction === card.direction)
  if (cardRoute) selectedRoute = undefined
  showRoute(cardRoute ?? selectedRoute)
  if (!box) return
  if (!cardRoute) {
    box.textContent = '点选导航牌，预览落点和结算顺序。'
    return
  }
  const route = cardRoute
  const title = node('strong', '预计驶至 ' + route.place)
  const steps = node('ol')
  if (route.supply) steps.append(node('li', '越过补给线，在船者补足至三枚枪筹。'))
  if (route.port) {
    steps.append(node('li', '抵达终点，' + route.port + '阵营达成目标。跳过牌面效果。', 'terminal'))
  } else {
    if (route.site_effect) steps.append(node('li', route.site_effect))
    steps.append(node('li', card.effect))
  }
  box.replaceChildren(title, steps)
  if (view.phase !== 'steer') box.append(node('small', '密封后，只有此牌最终被选中才会生效。'))
}

// 将规则六角坐标投到两幅海图的千分比坐标。
function chartPoint([x, y]) {
  const [cx, cy, dx, height] = view.public_state.voyage === 'long'
    ? [700, 1221, 162, 1372] : [707, 1152, 160, 1398]
  return [Math.trunc((cx + x * dx) * 1000 / 1400), Math.trunc((cy - y * 93) * 1000 / height)]
}

function drawWake() {
  const canvas = element('wake')
  const trail = view?.public_state.track?.map(chartPoint)
  const w = canvas.clientWidth
  const h = canvas.clientHeight
  if (!trail?.length || !w || !h) return
  const dpr = window.devicePixelRatio || 1
  canvas.width = Math.round(w * dpr)
  canvas.height = Math.round(h * dpr)
  const pen = canvas.getContext('2d')
  pen.scale(dpr, dpr)
  pen.lineJoin = 'round'
  pen.lineCap = 'round'
  function line(points) {
    pen.beginPath()
    points.forEach(([x, y], i) => {
      if (i === 0) pen.moveTo(x * w / 1000, y * h / 1000)
      else pen.lineTo(x * w / 1000, y * h / 1000)
    })
    pen.stroke()
  }
  pen.lineWidth = Math.max(3, w / 110)
  pen.strokeStyle = '#123039c9'
  line(trail)
  pen.lineWidth = Math.max(1.3, w / 270)
  pen.strokeStyle = '#ffe4a7'
  line(trail)
  if (activeRoute) {
    pen.setLineDash([5, 4])
    pen.lineWidth = Math.max(2, w / 180)
    pen.strokeStyle = '#fff2cb'
    line([trail.at(-1), activeRoute])
    pen.setLineDash([])
    pen.beginPath()
    pen.arc(activeRoute[0] * w / 1000, activeRoute[1] * h / 1000, w * .047, 0, 2 * Math.PI)
    pen.fillStyle = '#ffda623a'
    pen.fill()
    pen.lineWidth *= 2.5
    pen.strokeStyle = '#123039'
    pen.stroke()
    pen.lineWidth /= 2.5
    pen.strokeStyle = '#ffde80'
    pen.stroke()
  }
}

function renderChart() {
  const state = view.public_state
  const long = state.voyage === 'long'
  deck.hidden = false
  element('voyage').textContent = (long ? '长途航线' : '短途航线') + ' · 第 ' + view.round_num + ' 轮'
  element('location').textContent = state.location
  const summary = element('summary')
  summary.textContent = state.summary
  if (view.phase === 'over' && state.result?.winner_ids?.length) {
    summary.append(node('span', '获胜席位 · ' + state.result.winner_ids.map(playerName).join('、'), 'winners'))
  }
  const tally = element('ballot')
  const rounds = state.round_history ?? []
  const current = rounds.at(-1)
  const last = current?.ballot ? current : rounds.at(-2)
  const counting = current?.ballot && ['亮筹待结算', '并列待排除'].includes(current.ballot.status)
  const old = tally.querySelector('details')
  tally.replaceChildren()
  if (current?.ballot || (last?.ballot?.winner != null && view.phase === 'mate')) {
    const key = JSON.stringify([view.room_id,view.viewer_id,last.round,last.ballot.status])
    const ballot = last.ballot
    if (counting) {
      const gap = ballot.threshold - ballot.total
      const detail = ballot.status === '并列待排除'
        ? '候选 ' + ballot.tied.map(i => view.players[i].seat_no + '号').join('、') +
          '。排除一人后，由该人继续排除，直到只剩一人。'
        : (gap > 0 ? '距门槛还差 ' + gap + ' 票' : '票数已达门槛') + '，人物能力仍可改变结果。'
      tally.append(node('p', detail, 'ballot-note'))
    }
    const box = ballotPanel(view, last, old?.dataset.key === key ? old.open : false)
    box.dataset.key = key
    tally.append(box)
  }
  // 从上一步的行动人提示飞出其他席位的密封牌。
  if (view.active_speaker_id) summary.dataset.anchor = 'seat:' + view.active_speaker_id
  else delete summary.dataset.anchor
  const chart = element('chart')
  const url = assetUrl(long ? 'long' : 'short')
  if (chart.getAttribute('src') !== url) chart.setAttribute('src', url)
  chart.alt = (long ? '长途' : '短途') + '航线海图，当前船位 ' + state.location
  const [x, y] = chartPoint(state.track.at(-1))
  const marker = element('ship')
  marker.style.left = x / 10 + '%'
  marker.style.top = y / 10 + '%'
  marker.title = state.location
  activeRoute = undefined
  selectedRoute = undefined
  cardRoute = undefined
  const routes = (state.routes ?? []).map((route) => {
    const item = node('button', undefined, 'route')
    item.type = 'button'
    item.setAttribute('aria-pressed', 'false')
    const color = { 西: 'west', 北: 'north', 东: 'east' }[route.direction]
    item.append(node('i', undefined, 'swatch ' + color), route.direction, node('span', '→'), route.place)
    item.dataset.direction = route.direction
    item.addEventListener('pointerenter', () => showRoute(route))
    item.addEventListener('pointerleave', () => showRoute(selectedRoute ?? cardRoute))
    item.addEventListener('click', () => {
      selectedRoute = selectedRoute === route ? undefined : route
      showRoute(selectedRoute ?? cardRoute)
    })
    return item
  })
  element('routes').replaceChildren(...routes)
  element('bearings').hidden = !routes.length
}

function clearMotion() {
  shipAnimation?.cancel()
  shipAnimation = undefined
  flyers.replaceChildren()
}

element('chart').addEventListener('load', drawWake)
mountPanel({
  render() {
    renderChart()
    renderCourse(view.public_state)
  },
  controls: renderControls,
  onResize: drawWake,
  onComplete: clearMotion,
  onGroup({ cues, anchors }, previousAnchors, speed) {
    clearMotion()
    playCards(cues, anchors, previousAnchors)
    const trail = view.public_state.track.map(chartPoint)
    if (trail.length < 2 || !cues.some((cue) => cue.to?.kind === 'instance' && cue.to.id === 'last_course')) return
    shipAnimation = element('ship').animate(
      trail.slice(-2).map(([x, y]) => ({ left: x / 10 + '%', top: y / 10 + '%' })),
      { duration: 320 / speed, easing: 'ease-out' },
    )
  },
})
