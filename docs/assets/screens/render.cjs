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

const palette = [
  '#111423', '#ff8596', '#90dfa6', '#ffd181', '#85afff', '#c4a5ff', '#7fdce4', '#dbe1ef',
  '#94a1bb', '#ff8596', '#90dfa6', '#ffd181', '#85afff', '#c4a5ff', '#7fdce4', '#f0f3ff',
]
for (const r of [0, 95, 135, 175, 215, 255]) {
  for (const g of [0, 95, 135, 175, 215, 255]) {
    for (const b of [0, 95, 135, 175, 215, 255]) palette.push(`rgb(${r},${g},${b})`)
  }
}
for (let v = 8; v <= 238; v += 10) palette.push(`rgb(${v},${v},${v})`)

function color(value, rgb, fallback) {
  return rgb ? '#' + value.toString(16).padStart(6, '0') : palette[value] || fallback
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
  ctx.fillStyle = '#131824'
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

function paint(ctx, cell, x, y, background) {
  const char = cell.getChars()
  let fg = color(cell.getFgColor(), cell.isFgRGB(), palette[7])
  let bg = color(cell.getBgColor(), cell.isBgRGB(), '#131824')
  if (cell.isInverse()) [fg, bg] = [bg, fg]
  if (background) {
    ctx.fillStyle = bg
    ctx.fillRect(x, y, 21, 50)
    return
  }
  if (!char || char === ' ') return
  ctx.fillStyle = fg
  ctx.globalAlpha = cell.isDim() ? 0.6 : 1
  const fam = (cell.isBold() ? '35px Bold' : '35px Regular') + (fallback ? ', Fallback' : '')
  ctx.font = fam
  if (char === '✔') { ctx.font = '35px Bold'; ctx.fillText('✓', x + 10.5, y + 37); return }
  if (vendors.includes(char)) ctx.font = '36px Vendor'
  if (char === '🬋') ctx.fillRect(x, y + 17, 21, 16)
  else if (char === '─') ctx.fillRect(x, y + 24, 21, 2)
  else ctx.fillText(char === '↵' ? '↩' : char, x + 10.5, y + 37)
  ctx.globalAlpha = 1
}

function render(term, title, file, centered) {
  const canvas = createCanvas(2400, 1440)
  const ctx = canvas.getContext('2d')
  frame(ctx, title)
  const terminal = createCanvas(term.cols * 21, term.rows * 50)
  const cells = terminal.getContext('2d')
  const top = centered ? 770 - term.rows * 25 : 212
  const scale = Math.min(1, (1328 - top) / terminal.height)
  const width = terminal.width * scale
  for (let row = 0; row < term.rows; row++) {
    const line = term.buffer.active.getLine(row)
    for (const background of [true, false]) {
      for (let col = 0; col < term.cols; col++) {
        paint(cells, line.getCell(col), col * 21, row * 50, background)
      }
    }
  }
  ctx.drawImage(terminal, (2400 - width) / 2, top, width, terminal.height * scale)
  fs.writeFileSync(file, canvas.toBuffer('image/png'))
  const result = spawnSync('oxipng', ['-o', '2', '--threads', '2', '--strip', 'safe', file])
  if (result.status !== 0 && result.error?.code !== 'ENOENT') throw Error(result.stderr)
  const bytes = fs.statSync(file).size
  console.log(title, bytes)
  if (bytes >= 300000) throw Error(file + ' exceeds 300 KB')
}

module.exports = { render, iconFont, vendors }
