/**
 * 《险恶疑航》面板通信与表单。按当前席位维护草稿和待确认请求。
 */
'use strict'

const element = (id) => document.getElementById(id)
const assetUrl = (id) => './assets/' + encodeURIComponent(id) + '.webp'
const deck = element('deck')
const drafts = new Map()
let view
let readOnly = true
let helmDraft
let scheduler

function node(tag, text, className) {
  const item = document.createElement(tag)
  if (text !== undefined) item.textContent = text
  if (className) item.className = className
  return item
}

function artwork(asset, alt = '') {
  const image = node('img')
  image.src = assetUrl(asset)
  image.alt = alt
  return image
}

function button(label, click, className) {
  const item = node('button', label, className)
  item.type = 'button'
  item.addEventListener('click', click)
  return item
}

function playerName(id) {
  const seat = view.players.find((player) => player.actor_id === id)
  return seat ? seat.seat_no + '号 ' + seat.display_name : id
}

const navigationArt = {"西 · 武装": "armed", "东 · 缴械": "disarmed", "西 · 醉酒": "red_rum", "北 · 教团起义": "uprising", "西 · 望远镜": "telescope", "西 · 美人鱼": "mermaid", "东 · 醉酒": "blue_rum"}

function handCard(id) {
  return view.private_state?.hand?.find((card) => card.card_id === id)
}

function feedback(message) {
  const out = element('feedback')
  out.hidden = !message
  out.textContent = message || ''
}

function submit(kind, payload, phase) {
  const current = view?.allowed_actions.find((action) => action.action_type === kind)
  if (readOnly || helmDraft.busy || view.phase_seq !== phase || !current) return
  scheduler.preempt()
  helmDraft.update(kind, payload)
}

function choiceLabel(field, value) {
  if (field === 'card_id') return handCard(value)?.face || '导航牌'
  if (field === 'guns') return value + ' 枚'
  return playerName(value)
}

function fieldValues(spec) {
  if (Array.isArray(spec?.enum)) return spec.enum
  if (Array.isArray(spec?.oneOf)) return spec.oneOf.map((entry) => entry.const)
  return null
}

function makeOrder(action) {
  const kind = action.action_type
  const phase = view.phase_seq
  const properties = action.payload_schema.properties || {}
  const fields = Object.keys(properties)
  const draft = drafts.get(kind) || {}
  drafts.set(kind, draft)
  const box = node('fieldset')
  box.disabled = helmDraft.busy
  if (!fields.length && kind !== 'jump') {
    box.className = 'plain-order'
    box.append(button(action.label, () => submit(kind, {}, phase), kind === 'activate' ? '' : 'primary'))
    if (kind === 'activate') box.firstChild.title = view.ui_directives
      .find(item => item.component === 'secret_drawer')?.entries
      ?.find(entry => '你的人物是' + entry.label === view.private_state?.character)?.content ?? ''
    return box
  }
  box.append(node('legend', action.label))
  const confirm = button(kind === 'jump' ? '预填离船' : '预填选择', () => submit(kind, { ...draft }, phase), kind === 'jump' ? 'danger' : 'primary')
  if (kind === 'jump') box.append(node('p', '两张日志牌将暗弃；你将离船，仍随阵营结算。', 'private-note'))
  function refresh() {
    confirm.disabled = fields.some((key) => {
      const valid = fieldValues(properties[key])
      return valid ? !valid.includes(draft[key]) : !String(draft[key] || '').trim()
    })
  }
  for (const field of fields) {
    const spec = properties[field]
    const values = fieldValues(spec)
    if (values && !values.includes(draft[field])) delete draft[field]
    if (!values) {
      const input = node('textarea')
      input.setAttribute('aria-label', spec.title)
      input.maxLength = spec.maxLength || 320
      input.value = draft[field] || ''
      input.oninput = () => { draft[field] = input.value; refresh() }
      box.append(input)
    } else if (fields.length > 1) {
      const label = node('label', spec.title, 'field-label')
      const select = node('select')
      select.add(new Option('选择船员', ''))
      values.forEach((value, i) => {
        select.add(new Option(choiceLabel(field, value), String(i)))
        if (value === draft[field]) select.value = String(i)
      })
      select.onchange = () => {
        if (select.value === '') delete draft[field]
        else draft[field] = values[Number(select.value)]
        refresh()
      }
      label.append(select)
      box.append(label)
    } else {
      const list = node('div', undefined, 'choice-list')
      for (const value of values) {
        const label = choiceLabel(field, value)
        const art = field === 'card_id' ? navigationArt[handCard(value)?.face] : null
        const pick = button(art ? '' : label, () => {
          draft[field] = value
          for (const peer of list.children) peer.setAttribute('aria-pressed', String(peer === pick))
          if (field === 'card_id') previewCard(value)
          refresh()
          if (field === 'card_id' && !confirm.disabled) {
            confirm.scrollIntoView({ block: 'nearest', inline: 'nearest' })
          }
        }, art ? 'choice-art ' + (field === 'voyage' ? 'voyage' : '') : '')
        pick.setAttribute('aria-pressed', String(draft[field] === value))
        if (art) pick.append(artwork(art), node('span', label))
        if (field === 'card_id') pick.dataset.instanceId = value
        list.append(pick)
      }
      box.append(list)
      if (field === 'card_id') {
        const preview = node('div', undefined, 'preview')
        preview.id = 'preview'
        preview.setAttribute('aria-live', 'polite')
        box.append(preview)
      }
    }
  }
  const buttons = node('div', undefined, 'buttons')
  buttons.append(confirm)
  box.append(buttons)
  refresh()
  return box
}

function renderControls() {
  const offers = view.allowed_actions
  const actions = readOnly ? [] : offers.filter(a => !a.payload_schema['x-channel'])
  const controls = actions.map(makeOrder)
  if (view.phase === 'vote' && actions.some(a => a.action_type === 'pledge')) {
    controls.unshift(node('p', '有效票合计须达到 ' + view.public_state.threshold +
      ' 票。哗变未成，退回亮出的枪筹。', 'private-note'))
  }
  if (!readOnly && view.phase === 'vote' && view.private_state?.pledge != null) {
    controls.unshift(node('p', '本席已密投 ' + view.private_state.pledge + ' 枚，等待统一亮筹。', 'private-note'))
  }
  if (!readOnly && actions.length < offers.length) {
    controls.push(node('p', '请在聊天框输入规则发言，并在行动浮条确认。'))
  }
  if (!readOnly && !actions.some((action) => ['file', 'steer'].includes(action.action_type)) && view.private_state?.hand?.length) {
    const cards = node('div', undefined, 'choice-list')
    for (const card of view.private_state.hand) {
      const item = node('span', undefined, 'choice-art')
      item.dataset.instanceId = card.card_id
      item.append(artwork(navigationArt[card.face]), node('span', card.face))
      cards.append(item)
    }
    controls.unshift(cards)
  }
  if (!readOnly && view.private_state?.top) {
    const secret = node('details')
    secret.append(node('summary', '查看本席观察到的顶牌'), node('p', view.private_state.top))
    controls.unshift(secret)
  }
  element('controls').replaceChildren(...controls)
  const order = actions.find(a => ['file', 'steer'].includes(a.action_type))
  previewCard(order && drafts.get(order.action_type)?.card_id)
}

/** 在页面就绪后订阅宿主。实时对局和复盘都从当前投影重建，切席时丢弃前一席的请求与演出。 */
function mountPanel({ render, controls, onGroup, onComplete, onResize }) {
  let previousAnchors = new Map()
  let heightMode = 'auto'
  let lastHeight = 0
  let speed = 1
  document.documentElement.dataset.layoutHeight = heightMode
  scheduler = window.AtpSandboxMotion.createSandboxMotionScheduler({
    root: deck,
    onComplete,
    onGroup(group) { onGroup(group, previousAnchors, speed) },
  })

  function resize(force) {
    onResize?.()
    if (heightMode !== 'auto') return
    const height = Math.ceil(deck.getBoundingClientRect().height + document.body.getBoundingClientRect().top)
    if (!Number.isFinite(height) || height <= 0) return
    if (force || lastHeight === 0 || Math.abs(height - lastHeight) >= 2) {
      lastHeight = height
      parent.postMessage({ type: 'resize', height }, '*')
    }
  }

  helmDraft = window.connectDraft((state, message) => {
    feedback(message)
    if (!state.action_type) drafts.clear()
    else if (state.payload) drafts.set(state.action_type, { ...state.payload })
    if (view) controls()
  })
  window.addEventListener('message', ({ source, data }) => {
    if (source !== parent || !data) return
    if (data.type === 'layout_mode') {
      heightMode = data.height === 'allocated' ? 'allocated' : 'auto'
      document.documentElement.dataset.layoutHeight = heightMode
      if (heightMode === 'auto') {
        lastHeight = 0
        requestAnimationFrame(() => resize(true))
      } else {
        requestAnimationFrame(() => onResize?.())
      }
      return
    }
    if (data.type !== 'view_sync' || !data.view) return
    const next = data.view
    const nextReadOnly = data.read_only !== false
    const changedViewer = view?.room_id !== next.room_id || view?.viewer_id !== next.viewer_id || readOnly !== nextReadOnly
    const newDecision = changedViewer || view?.phase_seq !== next.phase_seq || view?.phase !== next.phase
    if (newDecision) {
      drafts.clear()
      feedback('')
    }
    if (changedViewer) {
      scheduler.preempt()
      scheduler.resetHistory()
    }
    previousAnchors = changedViewer ? new Map() : scheduler.measureAnchors(deck)
    view = next
    readOnly = nextReadOnly
    speed = Number.isFinite(data.speed) && data.speed > 0 ? data.speed : 1
    render()
    controls()
    if (newDecision) deck.querySelector('.orders')?.scrollTo(0, 0)
    scheduler.setSpeed(speed)
    scheduler.schedule(data.presentation || null, speed)
    requestAnimationFrame(() => resize(false))
  })

  new ResizeObserver(() => resize(false)).observe(deck)
  parent.postMessage({ type: 'ready' }, '*')
}
