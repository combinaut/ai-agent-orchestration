const fs = require('node:fs')
const { spawnSync } = require('node:child_process')
const { createCanvas, GlobalFonts } = require('@napi-rs/canvas')

const dir = process.env.SCREEN_FONTS || process.env.HOME + '/Library/Fonts'
for (const weight of ['Regular', 'Bold']) {
  const file = `${dir}/JetBrainsMonoNLNerdFontMono-${weight}.ttf`
  if (!GlobalFonts.registerFromPath(file, weight)) throw new Error('Missing font ' + file)
}

const iconFont = 'env/herdr/agents-plugin/font/HerdrSidebarIcons-Regular.ttf'
const vendors = ['\u{102000}', '\u{10200f}', '\u{10200e}']
if (!GlobalFonts.registerFromPath(iconFont, 'Vendor')) throw new Error('Missing ' + iconFont)
const fallback = fs.existsSync('/System/Library/Fonts/Apple Symbols.ttf') &&
  GlobalFonts.registerFromPath('/System/Library/Fonts/Apple Symbols.ttf', 'Fallback')

const BG = '#1a1b26'
const CELL_W = 21
const CELL_H = 44
const GRID_COLS = 100
const GRID_ROWS = 25

const palette = [
  '#15161e', '#ff8596', '#90dfa6', '#ffd181', '#85afff', '#c4a5ff', '#7fdce4', '#dbe1ef',
  '#94a1bb', '#ff8596', '#90dfa6', '#ffd181', '#85afff', '#c4a5ff', '#7fdce4', '#f0f3ff',
]
for (const r of [0, 95, 135, 175, 215, 255]) {
  for (const g of [0, 95, 135, 175, 215, 255]) {
    for (const b of [0, 95, 135, 175, 215, 255]) palette.push(`rgb(${r},${g},${b})`)
  }
}
for (let v = 8; v <= 238; v += 10) palette.push(`rgb(${v},${v},${v})`)

function color(value, rgb, fallbackColor) {
  return rgb ? '#' + value.toString(16).padStart(6, '0') : palette[value] || fallbackColor
}

function frame(ctx, title) {
  const gradient = ctx.createLinearGradient(0, 0, 2400, 1440)
  gradient.addColorStop(0, '#554f89')
  gradient.addColorStop(1, '#23545e')
  ctx.fillStyle = gradient
  ctx.fillRect(0, 0, 2400, 1440)
  ctx.beginPath()
  ctx.roundRect(80, 72, 2240, 1296, 36)
  ctx.clip()
  ctx.fillStyle = BG
  ctx.fillRect(80, 72, 2240, 1296)
  ctx.fillStyle = '#22293a'
  ctx.fillRect(80, 72, 2240, 100)
  ctx.textAlign = 'center'
  ctx.font = '34px Bold'
  ctx.fillStyle = '#cdd6eb'
  ctx.fillText('orch  ·  ' + title, 1200, 134)
  for (const [i, fill] of ['#ff716c', '#ffc45a', '#57cf84'].entries()) {
    ctx.fillStyle = fill
    ctx.beginPath()
    ctx.arc(145 + i * 48, 122, 15, 0, Math.PI * 2)
    ctx.fill()
  }
}

function boxDraw(ctx, char, x, y) {
  const cx = x + CELL_W / 2
  const cy = y + CELL_H / 2
  const t = 2
  const half = t / 2
  if (char === '─') { ctx.fillRect(x, cy - half, CELL_W, t); return true }
  if (char === '│') { ctx.fillRect(cx - half, y, t, CELL_H); return true }
  if (char === '┌' || char === '╭') {
    ctx.fillRect(cx - half, cy - half, CELL_W - (cx - x) + half, t)
    ctx.fillRect(cx - half, cy - half, t, CELL_H - (cy - y) + half)
    return true
  }
  if (char === '┐' || char === '╮') {
    ctx.fillRect(x, cy - half, cx - x + half, t)
    ctx.fillRect(cx - half, cy - half, t, CELL_H - (cy - y) + half)
    return true
  }
  if (char === '└' || char === '╰') {
    ctx.fillRect(cx - half, cy - half, CELL_W - (cx - x) + half, t)
    ctx.fillRect(cx - half, y, t, cy - y + half)
    return true
  }
  if (char === '┘' || char === '╯') {
    ctx.fillRect(x, cy - half, cx - x + half, t)
    ctx.fillRect(cx - half, y, t, cy - y + half)
    return true
  }
  if (char === '├') {
    ctx.fillRect(cx - half, y, t, CELL_H)
    ctx.fillRect(cx - half, cy - half, CELL_W - (cx - x) + half, t)
    return true
  }
  if (char === '┤') {
    ctx.fillRect(cx - half, y, t, CELL_H)
    ctx.fillRect(x, cy - half, cx - x + half, t)
    return true
  }
  if (char === '┬') {
    ctx.fillRect(x, cy - half, CELL_W, t)
    ctx.fillRect(cx - half, cy - half, t, CELL_H - (cy - y) + half)
    return true
  }
  if (char === '┴') {
    ctx.fillRect(x, cy - half, CELL_W, t)
    ctx.fillRect(cx - half, y, t, cy - y + half)
    return true
  }
  if (char === '┼') {
    ctx.fillRect(x, cy - half, CELL_W, t)
    ctx.fillRect(cx - half, y, t, CELL_H)
    return true
  }
  return false
}

function paint(ctx, cell, x, y, background) {
  const char = cell.getChars()
  let fg = color(cell.getFgColor(), cell.isFgRGB(), palette[7])
  let bg = color(cell.getBgColor(), cell.isBgRGB(), BG)
  if (cell.isInverse()) [fg, bg] = [bg, fg]
  if (background) {
    ctx.fillStyle = bg
    ctx.fillRect(x, y, CELL_W, CELL_H)
    return
  }
  if (!char || char === ' ') return
  ctx.fillStyle = fg
  ctx.globalAlpha = cell.isDim() ? 0.6 : 1
  if (boxDraw(ctx, char, x, y)) {
    ctx.globalAlpha = 1
    return
  }
  const fam = (cell.isBold() ? '33px Bold' : '33px Regular') + (fallback ? ', Fallback' : '')
  ctx.font = fam
  ctx.textAlign = 'center'
  if (char === '✔') { ctx.font = '33px Bold'; ctx.fillText('✓', x + CELL_W / 2, y + 33); ctx.globalAlpha = 1; return }
  if (vendors.includes(char)) ctx.font = '34px Vendor'
  if (char === '🬋') ctx.fillRect(x, y + 15, CELL_W, 14)
  else ctx.fillText(char === '↵' ? '↩' : char, x + CELL_W / 2, y + 33)
  ctx.globalAlpha = 1
}

function drawTerminal(ctx, term, left, top) {
  const terminal = createCanvas(term.cols * CELL_W, term.rows * CELL_H)
  const cells = terminal.getContext('2d')
  for (let row = 0; row < term.rows; row++) {
    const line = term.buffer.active.getLine(row)
    for (const background of [true, false]) {
      for (let col = 0; col < term.cols; col++) {
        paint(cells, line.getCell(col), col * CELL_W, row * CELL_H, background)
      }
    }
  }
  ctx.drawImage(terminal, left, top)
}

function render(term, title, file, options = {}) {
  const canvas = createCanvas(2400, 1440)
  const ctx = canvas.getContext('2d')
  frame(ctx, title)
  const width = term.cols * CELL_W
  const height = term.rows * CELL_H
  const left = Math.round((2400 - width) / 2)
  const top = Math.round(172 + (1196 - height) / 2)
  if (options.backdrop) {
    const bLeft = Math.round((2400 - options.backdrop.cols * CELL_W) / 2)
    const bTop = Math.round(172 + (1196 - options.backdrop.rows * CELL_H) / 2)
    drawTerminal(ctx, options.backdrop, bLeft, bTop)
    ctx.fillStyle = 'rgba(13, 14, 22, 0.62)'
    ctx.fillRect(80, 172, 2240, 1196)
    const padX = CELL_W
    const padTop = CELL_H
    const padBottom = Math.round(CELL_H * 0.55)
    const popW = term.cols * CELL_W + padX * 2
    const popH = term.rows * CELL_H + padTop + padBottom
    const popX = Math.round((2400 - popW) / 2)
    const popY = Math.round(172 + (1196 - popH) / 2)
    ctx.save()
    ctx.shadowColor = 'rgba(0, 0, 0, 0.55)'
    ctx.shadowBlur = 44
    ctx.shadowOffsetY = 14
    ctx.fillStyle = BG
    ctx.beginPath()
    ctx.roundRect(popX, popY, popW, popH, 16)
    ctx.fill()
    ctx.restore()
    ctx.strokeStyle = '#565f89'
    ctx.lineWidth = 2
    ctx.beginPath()
    ctx.roundRect(popX, popY, popW, popH, 16)
    ctx.stroke()
    if (options.popupTitle) {
      ctx.font = '26px Bold'
      ctx.textAlign = 'left'
      ctx.fillStyle = '#7aa2f7'
      ctx.fillText(options.popupTitle, popX + padX, popY + 32)
    }
    drawTerminal(ctx, term, popX + padX, popY + padTop)
  } else {
    drawTerminal(ctx, term, left, top)
  }
  fs.writeFileSync(file, canvas.toBuffer('image/png'))
  const result = spawnSync('oxipng', ['-o', '2', '--threads', '2', '--strip', 'safe', file])
  if (result.status !== 0 && result.error?.code !== 'ENOENT') throw Error(result.stderr)
  const bytes = fs.statSync(file).size
  console.log(title, bytes)
  if (bytes >= 300000) throw Error(file + ' exceeds 300 KB')
}

module.exports = { render, iconFont, vendors, GRID_COLS, GRID_ROWS, BG }
