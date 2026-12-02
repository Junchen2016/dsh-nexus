// 用 CDP Input.dispatchKeyEvent 真实敲 Ctrl+, —— 这样 DSH 自己的快捷键处理才会响应
import { readFileSync } from 'node:fs'

const PORT = process.argv[2] || '9333'
const KEYS = process.argv[3] || 'ctrl+comma'

const list = await (await fetch(`http://127.0.0.1:${PORT}/json/list`)).json()
const page = list.find((t) => t.type === 'page')
if (!page) {
  console.error('no page target')
  process.exit(1)
}

const ws = new WebSocket(page.webSocketDebuggerUrl)
let id = 0
const pending = new Map()

function send(method, params) {
  return new Promise((resolve, reject) => {
    const mid = ++id
    pending.set(mid, { resolve, reject })
    ws.send(JSON.stringify({ id: mid, method, params }))
  })
}

ws.addEventListener('message', (ev) => {
  const msg = JSON.parse(ev.data)
  if (msg.id && pending.has(msg.id)) {
    const { resolve, reject } = pending.get(msg.id)
    pending.delete(msg.id)
    if (msg.error) reject(new Error(JSON.stringify(msg.error)))
    else resolve(msg.result)
  }
})

await new Promise((r) => ws.addEventListener('open', r, { once: true }))

const MOD_CTRL = 2
const MOD_SHIFT = 8
const MOD_ALT = 1

let mods = 0
const parts = KEYS.split('+')
const key = parts.pop()
for (const m of parts) {
  if (m === 'ctrl') mods |= MOD_CTRL
  if (m === 'shift') mods |= MOD_SHIFT
  if (m === 'alt') mods |= MOD_ALT
}

const MAP = {
  comma: { key: ',', code: 'Comma', text: ',', keyCode: 188 },
  k: { key: 'k', code: 'KeyK', text: 'k', keyCode: 75 },
  j: { key: 'j', code: 'KeyJ', text: 'j', keyCode: 74 },
  escape: { key: 'Escape', code: 'Escape', keyCode: 27 },
}

const info = MAP[key] || { key, code: key, keyCode: key.toUpperCase().charCodeAt(0) }

await send('Input.dispatchKeyEvent', {
  type: 'keyDown',
  modifiers: mods,
  key: info.key,
  code: info.code,
  windowsVirtualKeyCode: info.keyCode,
  nativeVirtualKeyCode: info.keyCode,
  text: info.text,
})
await send('Input.dispatchKeyEvent', {
  type: 'keyUp',
  modifiers: mods,
  key: info.key,
  code: info.code,
  windowsVirtualKeyCode: info.keyCode,
  nativeVirtualKeyCode: info.keyCode,
})

console.log('sent', KEYS)
ws.close()
