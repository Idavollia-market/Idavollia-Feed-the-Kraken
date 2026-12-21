/**
 * 海图与船位。海图和悬浮日志共用一次投影、草稿连接与演出调度。
 */
'use strict'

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
  const routes = (state.routes ?? []).map((route) => {
    const item = node('span', undefined, 'route')
    const color = { 西: 'west', 北: 'north', 东: 'east' }[route.direction]
    item.append(node('i', undefined, 'swatch ' + color), route.direction, node('span', '→'), route.place)
    item.addEventListener('pointerenter', () => { activeRoute = chartPoint(route.hex); drawWake() })
    item.addEventListener('pointerleave', () => { activeRoute = undefined; drawWake() })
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
    renderLogbook()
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
