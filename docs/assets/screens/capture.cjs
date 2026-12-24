const fs = require('node:fs')
const path = require('node:path')
const { execFileSync } = require('node:child_process')
const { Terminal } = require('@xterm/headless')
const pty = require('node-pty')
const { createServer } = require('node:net')
const { once } = require('node:events')
const { render, iconFont, vendors } = require('./render.cjs')

const home = fs.mkdtempSync(path.join(process.argv[2], 'home-'))
const binary = path.resolve(process.env.CARGO_TARGET_DIR || 'target', 'debug/orch')
const socket = home + '/s'
const env = {
  ORCH_REPO_URL: process.cwd(), GIT_ALLOW_PROTOCOL: 'file', GIT_CONFIG_NOSYSTEM: '1',
  HOME: home, TMPDIR: home, PATH: home + '/bin', HERDR_SOCKET_PATH: socket,
  ORCH_WATCHERS_SERVICE: '0',
  LANG: 'en_US.UTF-8', TZ: 'UTC', TERM: 'xterm-256color', COLORTERM: 'truecolor',
}

function save(file, data, mode = 0o600) {
  const dest = path.join(home, file)
  fs.mkdirSync(path.dirname(dest), { recursive: true })
  fs.writeFileSync(dest, typeof data === 'string' || Buffer.isBuffer(data) ? data : JSON.stringify(data), { mode })
}

function fixtures() {
  const observed = Math.floor(Date.now() / 1000)
  const weekly = (used, hours) => ({
    label: 'Weekly', used, observed, duration: 604800, reset: observed + hours * 3600 + 30,
  })
  const claude = weekly(92, 24)
  const short = { label: '5-hour', observed, duration: 18000, reset: observed + 5430, used: 38 }
  const limits = { claude: [claude], codex: [weekly(32, 72)], gemini: [short, weekly(46, 48)] }
  save('.claude/coordinator/usage-cache.json', { limits, gemini_probed_at: observed })
  save('.claude/context-usage/docs.usage', {
    model: 'Sonnet', seven_day_pct: claude.used, seven_day_resets_at: claude.reset,
  })
  save('.claude/coordinator/quota-popup.json', {
    windows: {}, active: { [socket]: {
      key: 'claude-week', provider: 'claude', label: 'Weekly', suggestion: 'codex',
      left: 8, at: observed, reset: claude.reset, remaining: 45090,
    } },
  })
  save('.claude/orchestration.toml', '[herdr]\ntodo_popup=true\nusage_popup=true\nquota_popup=true\n')
  save('.config/herdr/config.toml', '[theme]\nname = "tokyo-night"\n')
  save('.claude/settings.json', { outputStyle: 'concise' })
  save('atlas/.git/HEAD', 'ref: refs/heads/feat/search\n')
  fs.mkdirSync(env.PATH)
  for (const tool of ['git', 'cksum']) {
    const bin = execFileSync('/usr/bin/which', [tool], { encoding: 'utf8' }).trim()
    fs.symlinkSync(bin, home + '/bin/' + tool)
  }
  const agents = [{ agent: 'claude', agent_status: 'working', agent_session: { value: 'docs' } }]
  save('bin/herdr', `#!/bin/sh\nif [ "$1" = --version ]; then echo 'herdr 0.9.5'; exit; fi\necho '${JSON.stringify({ result: { agents, plugins: [], workspaces: [] } })}'\n`, 0o700)
  for (const name of ['gh', 'launchctl', 'systemctl', 'curl', 'codex', 'agy', 'claude', 'jq']) {
    save('bin/' + name, '#!/bin/sh\nexit 1\n', 0o700)
  }
}

function sidebarSnapshot() {
  const workspaces = [], panes = [], agents = []
  for (const [name, count] of Object.entries({
    Search: 3, Billing: 2, Frontend: 4, Docs: 1, Tooling: 2, Setup: 1,
  })) {
    workspaces.push({ workspace_id: name, label: name })
    panes.push({ workspace_id: name, pane_id: name + '-p', label: 'Architect::' + name, tokens: { role: 'architect' } })
    agents.push({ workspace_id: name, pane_id: name + '-p', name: 'Architect::' + name })
    for (let i = 0; i < count; i++) {
      workspaces.push({ workspace_id: name + i, tokens: { owner: name } })
    }
  }
  return { workspaces, panes, agents }
}

async function withSidebar(socket, capture) {
  const reply = JSON.stringify({ id: 'todo-popup', result: { snapshot: sidebarSnapshot() } }) + '\n'
  const server = createServer({ highWaterMark: 1024 }, client => {
    server.close()
    client.setTimeout(1000, () => client.destroy())
    client.on('error', () => client.destroy())
    client.once('data', () => client.end(reply))
  })
  server.maxConnections = 1
  server.listen({ path: socket, backlog: 1 })
  await once(server, 'listening')
  try {
    return await capture()
  } finally {
    if (server.listening) server.close()
  }
}

function statusSettingsFixture() {
  const observed = Math.floor(Date.now() / 1000)
  const weekly = used => ({ label: 'Weekly', used, observed, duration: 604800, reset: observed + 86400 })
  const limits = { claude: [weekly(58)], codex: [weekly(28)], gemini: [weekly(8)] }
  save('status-demo/.claude/coordinator/usage-cache.json', { limits, gemini_probed_at: observed })
  save('status-demo/.claude/settings.json', { outputStyle: 'trial' })
  save('status-demo/.claude/orchestration.toml', '[statusline]\nblocks = ["model", "context", "repo", "style", "usage"]\n')
  const fonts = process.platform === 'darwin' ? 'Library/Fonts' : '.local/share/fonts'
  save(path.join('status-demo', fonts, path.basename(iconFont)), fs.readFileSync(iconFont))
  save('1.2.1/.git/HEAD', 'ref: refs/heads/main\n')
}

const cols = 100
function panel(args, rows, ready) {
  const statusSettings = args === 'popup settings status-line'
  const cols = statusSettings ? 94 : 100
  if (statusSettings) statusSettingsFixture()
  const term = new Terminal({ allowProposedApi: true, cols, rows, scrollback: 0 })
  const cwd = statusSettings ? path.join(home, '1.2.1') : home
  const panelEnv = args === 'setup' ? env : { ...env, HERDR_ENV: '1' }
  if (statusSettings) {
    panelEnv.HOME = path.join(home, 'status-demo')
    panelEnv.HERDR_CONFIG_PATH = path.join(home, '.config/herdr/config.toml')
  }
  const child = pty.spawn(binary, args.split(' '), { cols, rows, cwd, env: panelEnv })
  return new Promise((resolve, reject) => {
    let frame = '', raw = '', settle, initialized = false
    const answers = []
    if (args === 'setup') answers.push(['Which AI tools', '\r'])
    if (args === 'todo --demo') answers.push(['3 open', 'a'])
    if (['Enter  install', 'start now'].includes(ready)) {
      answers.push(['? Coordinator model', '\r'], ['? Architect model', '\r'.repeat(8)])
    }
    if (ready === 'start now') answers.push(['Enter  install', '\r'])
    const timer = setTimeout(() => {
      reject(new Error(`${args} timed out\n${frame}`))
    }, 8000)
    const stream = child.onData(data => {
      raw = (raw + data).slice(-4096)
      term.write(data, check)
    })
    function check() {
      frame = Array.from({ length: rows }, (_, i) =>
        term.buffer.active.getLine(i).translateToString(true)).join('\n')
      clearTimeout(settle)
      initialized ||= raw.includes('\x1b[?2026l')
      if (initialized && answers.length && frame.includes(answers[0][0])) {
        return child.write(answers.shift()[1])
      }
      if (frame.includes(ready)) {
        settle = setTimeout(() => {
          clearTimeout(timer)
          stream.dispose()
          resolve(term)
        }, 60)
      }
    }
    child.onExit(() => {
      clearTimeout(settle)
      clearTimeout(timer)
      reject(new Error(`${args} exited\n${raw}`))
    })
  }).finally(() => child.kill('SIGTERM'))
}

async function status() {
  const term = new Terminal({ allowProposedApi: true, cols, rows: 8, convertEol: true })
  const lines = [81, 29, 9].map(percent => {
    const input = JSON.stringify({
      model: { display_name: 'Sonnet' }, workspace: { current_dir: home + '/atlas' },
      context_window: {
        remaining_percentage: percent, current_usage: { input_tokens: (100 - percent) * 2000 },
      },
    })
    const line = execFileSync(binary, ['statusline'], { cwd: home, env, timeout: 5000, input, encoding: 'utf8' })
    if (!line.includes(percent + '%')) throw new Error(line)
    return line.trimEnd()
  })
  await new Promise(done => term.write(lines.join('\n\n\n'), done))
  return term
}

async function main() {
  const only = process.env.SCREEN_ONLY
  fixtures()
  const shots = [
    ['setup', 'Setup', 'setup', 22, 'current · default'],
    ['settings', 'Settings', 'popup settings panels', 28, 'herdr.todo_popup'],
    ['status-line-settings', 'Status line settings', 'popup settings status-line', 28, 'Opus 5.5 | 81% 191k | 1.2.1 | trial'],
    ['sidebar-settings', 'Sidebar settings', 'popup settings sidebar', 28, 'Architect::Search  3 workers'],
    ['updater', 'Updater', 'popup update --demo', 14, 'u Update now'],
    ['todo', 'To-do', 'todo --demo', 20, 'Esc cancels'],
    ['ai-usage', 'AI usage', 'usage --popup', 25, '1 running'],
    ['usage-warning', 'Usage warning', 'quota --popup', 10, 'Apply until reset'],
    ['status-line', 'Status line', null],
  ]
  if (only === 'setup-plan') shots.push(['setup-plan', 'Setup', 'setup', 22, 'Enter  install'])
  if (only === 'setup-done') {
    env.PATH += ':' + home + '/.local/bin'
    save('bin/claude', '#!/bin/sh\nif [ "$1" = --version ]; then echo "2.1.295 (Claude Code)"; exit; fi\ntest "$*" = "auth status"\n', 0o700)
    save('bin/gh', '#!/bin/sh\ntest "$*" = "auth status"\n', 0o700)
    shots.push(['setup-done', 'Setup', 'setup', 22, 'start now'])
  }
  if (only && !shots.some(([name]) => name === only)) throw new Error('Unknown screen: ' + only)
  for (const [name, title, args, ...options] of shots) {
    if (only && name !== only) continue
    const usageIcons = ['ai-usage', 'status-line', 'status-line-settings'].includes(name)
    if (usageIcons) {
      const fonts = process.platform === 'darwin' ? 'Library/Fonts' : '.local/share/fonts'
      save(path.join(fonts, path.basename(iconFont)), fs.readFileSync(iconFont))
    }
    const capture = () => args ? panel(args, ...options) : status()
    const term = name === 'sidebar-settings' ? await withSidebar(socket, capture) : await capture()
    if (usageIcons) {
      const lines = Array.from({ length: term.rows }, (_, i) => term.buffer.active.getLine(i).translateToString())
      const previewStart = lines.findIndex(line => line.trim().split('│').pop().trim() === 'Preview')
      const preview = previewStart === -1 ? [] : lines.slice(previewStart)
      const visible = name === 'status-line-settings' ? preview : lines
      if (!vendors.every(icon => visible.some(line => line.includes(icon)))) {
        throw new Error(name + ' is missing vendor icons\n' + visible.join('\n'))
      }
    }
    render(term, title, path.join(__dirname, name + '.png'), name === 'status-line')
    term.dispose()
  }
}
main().catch(error => { console.error(error); process.exitCode = 1 })
