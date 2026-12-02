// 通过 CDP 截取 Nexus 页面（不依赖桌面 MCP）。
// 用法：node scripts/cdp-shot.mjs <port> <out.png> [mouseX] [mouseY]
import { writeFileSync } from 'node:fs';

const port = process.argv[2] || '9333';
const out = process.argv[3] || 'shot.png';
const mx = process.argv[4];
const my = process.argv[5];

const list = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
const t = list.find((x) => x.type === 'page' && /127\.0\.0\.1|localhost/.test(x.url));
if (!t) {
  console.error('未找到页面');
  process.exit(1);
}

const ws = new WebSocket(t.webSocketDebuggerUrl);
let id = 0;
const pend = new Map();
const send = (m, p) =>
  new Promise((r) => {
    const i = ++id;
    pend.set(i, r);
    ws.send(JSON.stringify({ id: i, method: m, params: p }));
  });
ws.addEventListener('message', (e) => {
  const j = JSON.parse(e.data);
  if (j.id && pend.has(j.id)) {
    pend.get(j.id)(j.result);
    pend.delete(j.id);
  }
});
await new Promise((r) => ws.addEventListener('open', r));

// 把鼠标位置喂给页面，让液态高光跟过去
if (mx && my) {
  const expr =
    `['pointermove','mousemove'].forEach(function(t){` +
    `window.dispatchEvent(new MouseEvent(t,{clientX:${Number(mx)},clientY:${Number(my)},bubbles:true}));});`;
  await send('Runtime.evaluate', { expression: expr });
  await new Promise((r) => setTimeout(r, 1000));
}

const shot = await send('Page.captureScreenshot', { format: 'png', captureBeyondViewport: false });
writeFileSync(out, Buffer.from(shot.data, 'base64'));
console.log('saved', out);
ws.close();
