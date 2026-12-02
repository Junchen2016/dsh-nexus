/**
 * dsh-nexus-appearance — 宿主半边（Node 侧）
 *
 * 只做一件事：把包内 `skin.css` 通过 webServer 以 `/dsh-nexus-appearance/skin.css`
 * 提供给浏览器。真正的外观设置区在 `client.js`（`dsh.client` 声明的客户端半边），
 * 由 dsh-client-modules 扫到后自动注入，不需要往 index.html 手塞 <script>。
 *
 * 设计取舍：
 *   - `inject = []`，apply 立即执行，不阻塞启动；
 *   - 只 import Node 内建模块，零第三方依赖，不会出现"模块解析不到 → fiber FAILED"；
 *   - 任何错误都 warn 后跳过，绝不把整个 DSH 启动打挂。
 */
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

/** Cordis 诊断用的插件名。 */
export const name = 'nexus-appearance'

/** 没有必需服务；webServer 用 ctx.inject 迟接，不阻塞 apply。 */
export const inject = []

/** 路由前缀。 */
export const ROUTE_PREFIX = '/dsh-nexus-appearance'

const PKG_ROOT = path.dirname(path.dirname(fileURLToPath(import.meta.url)))
const SKIN_FILE = path.join(PKG_ROOT, 'skin.css')

const MIME = {
  '.css': 'text/css; charset=utf-8',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
  '.json': 'application/json; charset=utf-8',
}

/** 把 skin.css 读进内存并缓存（改文件后重启内核即生效）。 */
let cached = null
function readSkin(file) {
  // 按 mtime 失效：改完 css 重启内核即可，不用重新部署文件。
  const target = file || SKIN_FILE
  try {
    const stat = fs.statSync(target)
    if (cached && cached.file === target && cached.mtime === stat.mtimeMs) return cached
    const body = fs.readFileSync(target)
    cached = { file: target, mtime: stat.mtimeMs, body }
    return cached
  } catch (error) {
    warn(`读取 ${path.basename(target)} 失败，跳过样式路由`, error)
    return null
  }
}

function warn(message, error) {
  try {
    console.warn(`[nexus-appearance] ${message}`, error && error.message ? error.message : error || '')
  } catch {
    /* 控制台都没了就算了 */
  }
}

/**
 * @param {any} ctx cordis 根上下文
 */
export function apply(ctx) {
  ctx.inject(['webServer'], (host) => {
    try {
      host.effect(
        () =>
          host.webServer.register({
            kind: 'prefix',
            path: ROUTE_PREFIX,
            resource: (request) => {
              let pathname = '/'
              try {
                pathname = new URL(request.url).pathname
              } catch {
                /* 保持默认 */
              }
              const rel = pathname.slice(ROUTE_PREFIX.length).replace(/^\/+/, '') || 'skin.css'

              // 只放行包内根目录下的白名单扩展，挡住 ../ 穿越。
              if (rel.includes('..') || rel.includes('\\') || rel.includes('/')) {
                return new Response(null, { status: 404 })
              }
              const ext = path.extname(rel).toLowerCase()
              if (!MIME[ext]) return new Response(null, { status: 404 })

              const target = path.join(PKG_ROOT, rel)
              if (!target.startsWith(PKG_ROOT)) return new Response(null, { status: 404 })

              if (rel === 'skin.css' || rel === 'liquid-v3.css') {
                const skin = readSkin(path.join(PKG_ROOT, rel))
                if (!skin) return new Response(null, { status: 404 })
                return new Response(skin.body, {
                  status: 200,
                  headers: {
                    'content-type': MIME['.css'],
                    'cache-control': 'no-cache',
                    'access-control-allow-origin': '*',
                  },
                })
              }

              try {
                const body = fs.readFileSync(target)
                return new Response(body, {
                  status: 200,
                  headers: {
                    'content-type': MIME[ext],
                    'cache-control': 'no-cache',
                    'access-control-allow-origin': '*',
                  },
                })
              } catch {
                return new Response(null, { status: 404 })
              }
            },
          }),
        'nexus-appearance: skin.css 路由',
      )
    } catch (error) {
      warn('注册 webServer 路由失败', error)
    }
  })
}
