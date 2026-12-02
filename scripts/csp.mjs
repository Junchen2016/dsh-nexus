import http from 'node:http'

const url = process.env.KURL
if (!url) {
  console.log('no KURL')
  process.exit(1)
}
http.get(url, (res) => {
  console.log('status', res.statusCode)
  console.log('location', res.headers.location || '(none)')
  console.log('csp', JSON.stringify(res.headers['content-security-policy'] || '(none)'))
  res.resume()
}).on('error', (e) => console.log('err', e.message))
