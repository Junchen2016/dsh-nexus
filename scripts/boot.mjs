/**
 * 冒烟测试：真的把内核拉起来，抓 URL，探活，然后收掉自己拉的那一个。
 * 用法：node scripts/boot.mjs [--keep]
 */
import { createRequire } from 'node:module'
const require = createRequire(import.meta.url)
const kernel = require('../app/kernel.cjs')

const keep = process.argv.includes('--keep')
const t0 = Date.now()

try {
  const state = await kernel.launchKernel({ onLog: (l) => console.log('[kernel]', l) })
  console.log('URL =', state.url, 'pid =', state.pid, 'reused =', !!state.reused)
  const health = await kernel.healthOf(state.url)
  console.log('health =', JSON.stringify(health))
  console.log(`耗时 ${((Date.now() - t0) / 1000).toFixed(1)}s`)
  if (!keep && !state.reused) {
    process.kill(state.pid, 'SIGTERM')
    console.log('已停止内核 pid', state.pid)
  }
} catch (error) {
  console.error('FAILED:', error.message)
  process.exitCode = 1
}
