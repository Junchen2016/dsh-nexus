// 用 CDP 在 Nexus 的 WebView2 里执行一段脚本，把结果打回终端。
// 用法：node scripts/cdp-eval.mjs <port> <脚本文件 | 直接的内联表达式>
import { readFileSync, existsSync } from 'node:fs';

const port = process.argv[2] || '9333';
const arg = process.argv[3];

let expr;
if (!arg) expr = 'document.title';
else if (existsSync(arg)) expr = readFileSync(arg, 'utf8');
else expr = arg; // 直接给的一段表达式

const list = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
const target = list.find((t) => t.type === 'page' && /127\.0\.0\.1|localhost/.test(t.url));
if (!target) {
  console.error('未找到页面目标');
  process.exit(1);
}

const ws = new WebSocket(target.webSocketDebuggerUrl);
let id = 0;
const pending = new Map();

function send(method, params) {
  const mid = ++id;
  return new Promise((resolve, reject) => {
    pending.set(mid, { resolve, reject });
    ws.send(JSON.stringify({ id: mid, method, params }));
  });
}

ws.addEventListener('message', (ev) => {
  const msg = JSON.parse(ev.data);
  if (msg.id && pending.has(msg.id)) {
    const { resolve, reject } = pending.get(msg.id);
    pending.delete(msg.id);
    if (msg.error) reject(new Error(JSON.stringify(msg.error)));
    else resolve(msg.result);
  }
});

await new Promise((r) => ws.addEventListener('open', r));

const res = await send('Runtime.evaluate', {
  expression: expr,
  awaitPromise: true,
  returnByValue: true,
  userGesture: true,
});

if (res.exceptionDetails) {
  console.error('异常：', res.exceptionDetails.exception?.description || JSON.stringify(res.exceptionDetails));
  process.exit(2);
}
console.log(JSON.stringify(res.result.value, null, 2));
ws.close();
