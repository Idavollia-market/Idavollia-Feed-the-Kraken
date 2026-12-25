/** 两个面板共用同一份已公开的计票快照，不读取本席密投。 */
'use strict'

function ballotPanel(view, round, expanded, inJournal = false) {
  const b = round.ballot
  const seat = i => view.players[i].seat_no + '号'
  const box = node('details', undefined, 'tally')
  box.open = expanded
  const heading = node('summary')
  heading.append(node('span', inJournal ? '亮筹明细' : '第 ' + round.round + ' 轮 · ' + b.status),
    node('strong', b.total + ' / ' + b.threshold + ' 票'))
  box.append(heading)
  const notes = []
  if (b.limited) notes.push('制衡师将门槛降至 1 票')
  if (b.half) notes.push('煽动者将门槛减半，向上取整')
  if (b.ineligible?.length) notes.push(b.ineligible.map(seat).join('、') + '禁言，计票但不能接任')
  if (b.winner != null) notes.push(seat(b.winner) + ' ' + view.players[b.winner].display_name + ' 接任船长')
  else if (b.tied.length) notes.push('并列候选　' + b.tied.map(seat).join('、'))
  else if (b.status === '亮筹待结算') notes.push('有效票 / 门槛，人物能力仍可改变结果')
  else notes.push('退还亮筹，原导航队继续出航')
  box.append(node('p', notes.join('。')))
  const table = node('table')
  const header = table.createTHead().insertRow()
  for (const title of ['船员', '亮筹', '修正', '有效票']) header.append(node('th', title))
  const body = table.createTBody()
  b.points.forEach((points, i) => {
    const initial = b.shown[i]
    const stake = b.stakes[i]
    if (initial == null && stake == null) return
    const effects = []
    if (stake == null) effects.push('和事佬撤回')
    else {
      if (stake !== initial) effects.push('追加至' + stake)
      if (i === b.doubled) effects.push('捣蛋鬼 ×2')
    }
    const row = body.insertRow()
    if (b.winner === i) row.className = 'elected'
    const name = node('th', seat(i) + ' ' + view.players[i].display_name)
    name.scope = 'row'
    row.append(name, node('td', initial ?? '—'), node('td', effects.join(' · ') || '—'), node('td', points))
  })
  if (body.rows.length) box.append(table)
  else box.append(node('p', '本轮无人可投筹。'))
  return box
}
