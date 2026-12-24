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
let shipAnimation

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
    pen.setLineDash([4, 4])
    pen.strokeStyle = '#fff2cb'
    line([trail.at(-1), activeRoute])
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
  // 日志收起时，从上一步的行动人提示飞出其他席位的密封牌。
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
  let selectedRoute
  const routes = (state.routes ?? []).map((route) => {
    const item = node('button', undefined, 'route')
    item.type = 'button'
    item.setAttribute('aria-pressed', 'false')
    const color = { 西: 'west', 北: 'north', 东: 'east' }[route.direction]
    item.append(node('i', undefined, 'swatch ' + color), route.direction, node('span', '→'), route.place)
    item.addEventListener('pointerenter', () => { activeRoute = chartPoint(route.hex); drawWake() })
    item.addEventListener('pointerleave', () => {
      activeRoute = selectedRoute
      drawWake()
    })
    item.addEventListener('click', () => {
      const chosen = item.getAttribute('aria-pressed') === 'false'
      for (const button of element('routes').children) button.setAttribute('aria-pressed', 'false')
      item.setAttribute('aria-pressed', String(chosen))
      selectedRoute = chosen ? chartPoint(route.hex) : undefined
      activeRoute = selectedRoute
      drawWake()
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
