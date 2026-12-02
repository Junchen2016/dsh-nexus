import http from 'node:http'
const url = process.env.KURL
const jar = {}
function get(u, cookie) {
  return new Promise((resolve) => {
    const req = http.get(u, { headers: cookie ? { cookie } : {} }, (res) => {
      let body = ''
      res.on('data', (c) => (body += c))
      res.on('end', () => resolve({ status: res.statusCode, headers: res.headers, body }))
    })
    req.on('error', (e) => resolve({ status: 0, error: e.message }))
  })
}
const u = new URL(url)
const r1 = await get(url, '')
const setc = r1.headers['set-cookie'] || []
const cookie = setc.map((c) => c.split(';')[0]).join('; ')
const base = u.origin + '/'
const r2 = await get(base, cookie)
console.log('--- GET / ---')
console.log('status', r2.status)
console.log('csp', JSON.stringify(r2.headers['content-security-policy'] || '(none)'))
console.log('x-frame', JSON.stringify(r2.headers['x-frame-options'] || '(none)'))
console.log('body-head', r2.body.slice(0, 600))
