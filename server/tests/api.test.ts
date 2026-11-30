import assert from 'node:assert/strict'
import fs from 'node:fs/promises'
import type { AddressInfo } from 'node:net'
import os from 'node:os'
import path from 'node:path'
import { after, before, describe, test } from 'node:test'

// Configure an isolated data directory before the server modules read their config.
const root = await fs.mkdtemp(path.join(os.tmpdir(), 'dashboard-test-'))
process.env.DATA_DIR = path.join(root, 'data')
process.env.UPLOADS_DIR = path.join(root, 'uploads')
process.env.DIST_DIR = path.join(root, 'dist')
process.env.ADMIN_USERNAME = 'tester'
process.env.ADMIN_PASSWORD = 'correct-horse-battery'
await fs.mkdir(process.env.DATA_DIR, { recursive: true })
await fs.mkdir(process.env.DIST_DIR, { recursive: true })
await fs.writeFile(path.join(process.env.DIST_DIR, 'index.html'), '<!doctype html><html><head><meta name="description" content="site" /><title>Site</title></head><body><div id="root"></div></body></html>')
await fs.writeFile(path.join(process.env.DATA_DIR, 'security-flags.json'), JSON.stringify({ challenges: { sqlLogin: { enabled: true, flag: 'FLAG{test}' } } }))

const { createApp } = await import('../app.js')
const { sessions } = await import('../security.js')
const { ensureStorage } = await import('../storage.js')
const { createRateLimiter } = await import('../rateLimit.js')
const { isCountyLevelName, locateVisitor } = await import('../geo.js')

const png = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==', 'base64')
let base = ''
let cookie = ''
let close: () => Promise<void>

function api(pathname: string, init: RequestInit = {}) {
  const headers = new Headers(init.headers)
  headers.set('Origin', base)
  if (cookie) headers.set('Cookie', cookie)
  return fetch(`${base}${pathname}`, { ...init, headers })
}

function postJson(pathname: string, body: unknown) {
  return api(pathname, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) })
}

function form(fields: Record<string, string>, files: Record<string, Buffer> = {}) {
  const data = new FormData()
  for (const [key, value] of Object.entries(fields)) data.set(key, value)
  for (const [key, value] of Object.entries(files)) data.set(key, new Blob([value], { type: 'image/png' }), `${key}.png`)
  return data
}

async function uploadExists(url: string | undefined) {
  assert.ok(url?.startsWith('/uploads/'))
  return fs.access(path.join(process.env.UPLOADS_DIR as string, path.basename(url ?? ''))).then(() => true, () => false)
}

before(async () => {
  await ensureStorage(sessions)
  const server = createApp().listen(0, '127.0.0.1')
  await new Promise((resolve) => server.once('listening', resolve))
  base = `http://127.0.0.1:${(server.address() as AddressInfo).port}`
  close = () => new Promise((resolve) => server.close(() => resolve()))
})

after(async () => {
  await close()
  await fs.rm(root, { recursive: true, force: true })
})

describe('auth', () => {
  test('rejects cross-origin and wrong credentials', async () => {
    const crossOrigin = await fetch(`${base}/api/auth/login`, { method: 'POST', headers: { 'Content-Type': 'application/json', Origin: 'https://evil.example' }, body: '{}' })
    assert.equal(crossOrigin.status, 403)
    const wrong = await postJson('/api/auth/login', { username: 'tester', password: 'nope' })
    assert.equal(wrong.status, 401)
  })

  test('turns SQL injection attempts into an easter egg without a session', async () => {
    for (const username of ["admin' --", "' OR 1=1 --", "x' UNION SELECT password FROM users --"]) {
      const response = await postJson('/api/auth/login', { username, password: 'x' })
      assert.deepEqual(await response.json(), { authenticated: false, easterEgg: 'sql-injection', flag: 'FLAG{test}' })
      assert.equal(response.headers.get('set-cookie'), null)
    }
  })

  test('sends admin/admin123 to the scam-panel easter egg', async () => {
    const response = await postJson('/api/auth/login', { username: 'admin', password: 'admin123' })
    assert.deepEqual(await response.json(), { authenticated: false, easterEgg: 'scam-panel' })
    assert.equal(response.headers.get('set-cookie'), null)
  })

  test('no query runs for injection payloads, so even a runaway one answers instantly', async () => {
    const started = Date.now()
    const response = await postJson('/api/auth/login', { username: "' OR (WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x+1 FROM c) SELECT max(x) FROM c) --", password: 'x' })
    assert.equal(((await response.json()) as { easterEgg?: string }).easterEgg, 'sql-injection')
    assert.ok(Date.now() - started < 300)
  })

  test('logs in with the configured credentials', async () => {
    const response = await postJson('/api/auth/login', { username: 'tester', password: 'correct-horse-battery' })
    assert.equal(response.status, 200)
    cookie = (response.headers.get('set-cookie') ?? '').split(';')[0] ?? ''
    assert.deepEqual(await (await api('/api/auth/me')).json(), { authenticated: true })
  })
})

describe('articles', () => {
  test('lists summaries, serves bodies by id, and cleans up replaced covers', async () => {
    const created = await api('/api/articles', { method: 'POST', body: form({ title: 'Hello', content: '# Title\n\nSome ||secret|| text', tags: 'a, b' }, { coverImage: png }) })
    assert.equal(created.status, 201)
    const article = await created.json() as { id: string; coverImage: string }
    assert.match(article.coverImage, /\.png$/)

    const list = await (await api('/api/articles')).json() as Array<Record<string, unknown>>
    const summary = list.find((item) => item.id === article.id)
    assert.ok(summary)
    assert.equal('content' in summary, false)
    assert.equal(String(summary.excerpt).includes('secret'), false)

    const full = await (await api(`/api/articles/${article.id}`)).json() as { content: string }
    assert.match(full.content, /secret/)

    const updated = await (await api(`/api/articles/${article.id}`, { method: 'PUT', body: form({ title: 'Hello', content: 'New' }, { coverImage: png }) })).json() as { coverImage: string }
    assert.equal(await uploadExists(article.coverImage), false)
    assert.equal(await uploadExists(updated.coverImage), true)

    assert.equal((await api(`/api/articles/${article.id}`, { method: 'DELETE' })).status, 204)
    assert.equal(await uploadExists(updated.coverImage), false)
  })

  test('accepts long CJK articles and explains rejected uploads', async () => {
    // 400,000 CJK characters are 1.2 MB of UTF-8: over the old 1 MB field limit.
    const long = await api('/api/articles', { method: 'POST', body: form({ title: '長文', content: '中'.repeat(400_000) }) })
    assert.equal(long.status, 201)
    await api(`/api/articles/${(await long.json() as { id: string }).id}`, { method: 'DELETE' })

    const heic = form({ title: 'Photo', content: 'x' })
    heic.set('coverImage', new Blob([Buffer.from('ftypheic')], { type: 'image/heic' }), 'photo.heic')
    const rejected = await api('/api/articles', { method: 'POST', body: heic })
    assert.equal(rejected.status, 400)
    assert.match((await rejected.json() as { message: string }).message, /HEIC/)

    const untitled = await api('/api/articles', { method: 'POST', body: form({ title: ' ', content: 'x' }) })
    assert.equal(untitled.status, 400)
    assert.equal((await untitled.json() as { message: string }).message, '請輸入文章標題。')
  })

  test('uploads inline images and removes them once the body stops using them', async () => {
    const image = new FormData()
    image.set('image', new Blob([png], { type: 'image/png' }), 'inline.png')
    const uploaded = await api('/api/articles/images', { method: 'POST', body: image })
    assert.equal(uploaded.status, 201)
    const { url: first } = await uploaded.json() as { url: string }
    const second = (await (await api('/api/articles/images', { method: 'POST', body: image })).json() as { url: string }).url

    const created = await (await api('/api/articles', { method: 'POST', body: form({ title: 'Pictures', content: `a\n\n![one](${first})\n\nb\n\n![](${second})` }) })).json() as { id: string }
    assert.equal(await uploadExists(first), true)

    // Taking the first image out of the body deletes its file; the second stays.
    await api(`/api/articles/${created.id}`, { method: 'PUT', body: form({ title: 'Pictures', content: `b\n\n![](${second})` }) })
    assert.equal(await uploadExists(first), false)
    assert.equal(await uploadExists(second), true)

    await api(`/api/articles/${created.id}`, { method: 'DELETE' })
    assert.equal(await uploadExists(second), false)

    const anonymous = await fetch(`${base}/api/articles/images`, { method: 'POST', body: image, headers: { Origin: base } })
    assert.equal(anonymous.status, 401)
  })

  test('article and project links carry link-preview tags', async () => {
    const created = await (await api('/api/articles', { method: 'POST', body: form({ title: 'Share <me> & "you"', content: 'First line of the body.', category: '隨筆', tags: '特選, 成大' }, { coverImage: png }) })).json() as { id: string; coverImage: string }
    const page = await fetch(`${base}/blog/post/${created.id}`)
    assert.equal(page.status, 200)
    assert.match(page.headers.get('content-security-policy') ?? '', /script-src 'self'/)
    const html = await page.text()
    assert.match(html, /<meta property="og:title" content="Share &lt;me&gt; &amp; &quot;you&quot;" \/>/)
    // A chat embed describes the article instead of quoting it...
    assert.match(html, /<meta property="og:description" content="隨筆 · 約 1 分鐘閱讀 · \d{4}\/\d{1,2}\/\d{1,2} · #特選 #成大" \/>/)
    assert.equal(html.includes('og:description" content="First line'), false)
    // ...while search engines get the real text.
    assert.match(html, /<meta name="description" content="First line of the body\." \/>/)
    assert.ok(html.includes(`<meta property="og:image" content="${base}${created.coverImage}" />`))
    assert.match(html, /<meta name="twitter:card" content="summary_large_image" \/>/)
    assert.ok(html.includes(`<link rel="canonical" href="${base}/blog/post/${created.id}" />`))
    assert.ok(html.includes(`<script type="application/ld+json">{"@context":"https://schema.org","@type":"BlogPosting","headline":"Share \\u003cme>`), "JSON-LD present and < escaped")
    assert.match(html, /<div id="root"><article><h1>Share &lt;me&gt; &amp; &quot;you&quot;<\/h1><p>First line of the body\.<\/p><\/article><\/div>/)

    // Short links: 8 characters of the id plus any random tail.
    const short = `${created.id.replace(/-/g, '').slice(0, 8)}x7q`
    const shortHtml = await (await fetch(`${base}/b/${short}`)).text()
    assert.match(shortHtml, /<meta property="og:title" content="Share &lt;me&gt;/)
    // Every short link names the full address as canonical, so they are not duplicate pages.
    assert.ok(shortHtml.includes(`<link rel="canonical" href="${base}/blog/post/${created.id}" />`))
    assert.equal((await (await fetch(`${base}/b/zzzzzzzzzz`)).text()).includes('og:title'), false)

    // An unknown id still gets the app (which shows its own not-found state), without tags.
    const missing = await (await fetch(`${base}/blog/post/nope`)).text()
    assert.equal(missing.includes('og:title'), false)
    assert.match(missing, /<title>Site<\/title>/)

    const project = await (await api('/api/admin/projects', { method: 'POST', body: form({ title: 'Robot', summary: 'A walking robot.' }) })).json() as { id: string }
    const projectHtml = await (await fetch(`${base}/projects/${project.id}`)).text()
    assert.match(projectHtml, /<meta property="og:title" content="Robot" \/>/)
    assert.match(projectHtml, /<meta name="twitter:card" content="summary" \/>/)
    await api(`/api/articles/${created.id}`, { method: 'DELETE' })
    await api(`/api/admin/projects/${project.id}`, { method: 'DELETE' })
  })

  test('pages for search engines: sitemap, readable text, no leaked spoilers', async () => {
    const content = '## Heading one\n\nPrice is $& and $1 each. ||the secret ending|| stays hidden.\n\n![A cat](/uploads/cat.png)\n\n- first item\n\n```\nconsole.log(1)\n```'
    const created = await (await api('/api/articles', { method: 'POST', body: form({ title: 'SEO', content }) })).json() as { id: string }
    const html = await (await fetch(`${base}/blog/post/${created.id}`)).text()
    assert.match(html, /<h2>Heading one<\/h2>/)
    assert.ok(html.includes('<p>Price is $&amp; and $1 each. ▒▒▒ stays hidden.</p>'), 'special replacement patterns must stay literal')
    assert.ok(html.includes(`<img src="${base}/uploads/cat.png" alt="A cat" />`))
    assert.match(html, /<p>first item<\/p>/)
    assert.match(html, /<p>console\.log\(1\)<\/p>/)
    assert.equal(html.includes('the secret ending'), false)

    const sitemap = await fetch(`${base}/sitemap.xml`)
    assert.equal(sitemap.status, 200)
    assert.match(sitemap.headers.get('content-type') ?? '', /application\/xml/)
    const xml = await sitemap.text()
    assert.match(xml, /<urlset xmlns="http:\/\/www\.sitemaps\.org\/schemas\/sitemap\/0\.9">/)
    assert.ok(xml.includes(`<loc>${base}/blog/post/${created.id}</loc>`))
    assert.match(xml, new RegExp(`${created.id}</loc>\\s*<lastmod>\\d{4}-\\d{2}-\\d{2}T`))
    for (const page of ['/', '/blog', '/about', '/projects', '/friends']) assert.ok(xml.includes(`<loc>${base}${page}</loc>`), page)
    assert.equal(xml.includes('/b/'), false, 'short links are not listed')

    await api(`/api/articles/${created.id}`, { method: 'DELETE' })
    assert.equal((await (await fetch(`${base}/sitemap.xml`)).text()).includes(created.id), false)
  })

  test('an article can carry its own search title and description', async () => {
    const title = 'A very long and playful article title, keywords last'
    const created = await (await api('/api/articles', { method: 'POST', body: form({ title, content: 'Body text here.', seoTitle: '116 成大資工特選心得｜上機考經驗', seoDescription: '考場環境與評分方式' }) })).json() as { id: string }
    const html = await (await fetch(`${base}/blog/post/${created.id}`)).text()
    assert.match(html, /<title>116 成大資工特選心得｜上機考經驗<\/title>/)
    assert.match(html, /<meta name="description" content="考場環境與評分方式" \/>/)
    // Chat embeds keep the article's own title.
    assert.ok(html.includes(`<meta property="og:title" content="${title}" />`))

    // Emptying the fields on edit puts the defaults back.
    await api(`/api/articles/${created.id}`, { method: 'PUT', body: form({ title, content: 'Body text here.', seoTitle: '', seoDescription: '' }) })
    const back = await (await fetch(`${base}/blog/post/${created.id}`)).text()
    assert.match(back, new RegExp(`<title>${title} \\| [^<]+</title>`))
    assert.match(back, /<meta name="description" content="Body text here\." \/>/)

    const tooLong = await api('/api/articles', { method: 'POST', body: form({ title, content: 'x', seoTitle: 'a'.repeat(101) }) })
    assert.equal(tooLong.status, 400)
    assert.equal((await tooLong.json() as { message: string }).message, '搜尋標題太長（上限 100 字）。')
    await api(`/api/articles/${created.id}`, { method: 'DELETE' })
  })

  test('concurrent writes are all kept', async () => {
    const titles = ['one', 'two', 'three', 'four']
    const responses = await Promise.all(titles.map((title) => api('/api/articles', { method: 'POST', body: form({ title, content: title }) })))
    assert.deepEqual(responses.map((response) => response.status), [201, 201, 201, 201])
    const list = await (await api('/api/articles')).json() as Array<{ title: string }>
    for (const title of titles) assert.ok(list.some((article) => article.title === title))
  })
})

test('authenticated JSON writes are not stalled by the write queue', async () => {
  // express.json() consumes the body before the queue runs; the request must still be handled.
  const response = await api('/api/admin/music/order', { method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ ids: [] }), signal: AbortSignal.timeout(3000) })
  assert.equal(response.status, 400)
})

describe('friends', () => {
  test('public reads revalidate with an ETag, admin responses are never stored', async () => {
    const publicRead = await api('/api/friends')
    assert.equal(publicRead.headers.get('cache-control'), 'private, no-cache')
    const etag = publicRead.headers.get('etag')
    assert.ok(etag)
    // Node's fetch adds 'Cache-Control: no-cache' by default, which asks for a full body; a browser's revalidation does not.
    assert.equal((await api('/api/friends', { headers: { 'If-None-Match': etag, 'Cache-Control': 'max-age=0' } })).status, 304)
    assert.equal((await api('/api/admin/friends')).headers.get('cache-control'), 'no-store')
  })

  test('discards the upload when validation fails', async () => {
    const before = await fs.readdir(process.env.UPLOADS_DIR as string)
    const response = await api('/api/admin/friends', { method: 'POST', body: form({ name: 'Bad', url: 'javascript:alert(1)' }, { avatar: png }) })
    assert.equal(response.status, 400)
    assert.deepEqual(await fs.readdir(process.env.UPLOADS_DIR as string), before)
  })

  test('stores an avatar crop and rejects invalid crops', async () => {
    const bad = await api('/api/admin/friends', { method: 'POST', body: form({ name: 'Crop', url: 'https://example.com', avatarPosition: '150% 0%', avatarScale: '1' }, { avatar: png }) })
    assert.equal(bad.status, 400)
    const created = await api('/api/admin/friends', { method: 'POST', body: form({ name: 'Crop', url: 'https://example.com', avatarPosition: '20% 80%', avatarScale: '1.5' }, { avatar: png }) })
    assert.equal(created.status, 201)
    const friend = await created.json() as { id: string; avatarPosition?: string; avatarScale?: number }
    assert.equal(friend.avatarPosition, '20% 80%')
    assert.equal(friend.avatarScale, 1.5)
    // Changing only the crop on an existing avatar (no new file) is saved too.
    const edited = await api(`/api/admin/friends/${friend.id}`, { method: 'PUT', body: form({ name: 'Crop', url: 'https://example.com', avatarPosition: '10% 10%', avatarScale: '2' }) })
    assert.equal(edited.status, 200)
    const updated = await edited.json() as { avatarUrl?: string; avatarPosition?: string; avatarScale?: number }
    assert.ok(updated.avatarUrl)
    assert.equal(updated.avatarPosition, '10% 10%')
    assert.equal(updated.avatarScale, 2)
    await api(`/api/admin/friends/${friend.id}`, { method: 'DELETE' })
  })

  test('reorders friends and rejects stale or malformed orders', async () => {
    const created = []
    for (const name of ['A', 'B', 'C']) {
      const response = await api('/api/admin/friends', { method: 'POST', body: form({ name, url: 'https://example.com' }) })
      assert.equal(response.status, 201)
      created.push(await response.json() as { id: string })
    }
    const current = await (await api('/api/friends')).json() as Array<{ id: string }>
    const ids = current.map((friend) => friend.id).reverse()
    const putOrder = (body: unknown) => api('/api/admin/friends/order', { method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) })
    const reordered = await putOrder({ ids })
    assert.equal(reordered.status, 200)
    assert.deepEqual((await (await api('/api/friends')).json() as Array<{ id: string }>).map((friend) => friend.id), ids)
    assert.equal((await putOrder({ ids: ids.slice(1) })).status, 409)
    assert.equal((await putOrder({ ids: [ids[0], ids[0], ...ids.slice(2)] })).status, 400)
    for (const friend of created) await api(`/api/admin/friends/${friend.id}`, { method: 'DELETE' })
  })
})

describe('analytics', () => {
  test('records every view, including repeats, with visitor details', async () => {
    const view = { page: 'home', source: 'direct', path: '/', sessionId: 'session-1', referrer: 'www.google.com' }
    assert.equal((await postJson('/api/analytics/view', view)).status, 204)
    assert.equal((await postJson('/api/analytics/view', { ...view, source: undefined, referrer: undefined })).status, 204)
    assert.equal((await postJson('/api/analytics/view', { page: 'nope' })).status, 400)

    const stats = await (await api('/api/admin/analytics?days=1')).json() as {
      totalViews: number; trackedViews: number; uniqueVisitors: number; sessions: number; daily: unknown[]
      sources: { direct: number }; referrers: Array<{ key: string }>; topIps: Array<{ ip: string; views: number }>
    }
    assert.equal(stats.daily.length, 1)
    assert.equal(stats.totalViews, 2)
    assert.equal(stats.trackedViews, 2)
    assert.equal(stats.uniqueVisitors, 1)
    assert.equal(stats.sessions, 1)
    assert.equal(stats.sources.direct, 1)
    assert.deepEqual(stats.referrers.map((item) => item.key), ['www.google.com'])
    assert.deepEqual(stats.topIps.map(({ ip, views }) => ({ ip, views })), [{ ip: '127.0.0.1', views: 2 }])

    const { visits, hasMore } = await (await api('/api/admin/analytics/visits?ip=127.0.0.1')).json() as { visits: Array<{ ip: string; path: string }>; hasMore: boolean }
    assert.equal(visits.length, 2)
    assert.equal(hasMore, false)
    assert.equal(visits[0]?.path, '/')
    assert.equal((await api('/api/admin/analytics/visits?ip=not-an-ip')).status, 400)
  })

  test('ignores location headers from callers that are not the trusted proxy', async () => {
    await api('/api/analytics/view', { method: 'POST', headers: { 'Content-Type': 'application/json', 'CF-IPCountry': 'JP', 'CF-IPCity': 'Tokyo' }, body: JSON.stringify({ page: 'about' }) })
    const { visits } = await (await api('/api/admin/analytics/visits')).json() as { visits: Array<{ page: string; country: string; city: string }> }
    const visit = visits.find((item) => item.page === 'about')
    assert.equal(visit?.country, '')
    assert.equal(visit?.city, '')
  })
})

describe('reader features', () => {
  test('counts Chinese characters as words and estimates reading time', async () => {
    const created = await (await api('/api/articles', { method: 'POST', body: form({ title: '中文 & <XML>', content: '今天天氣很好，我們去 FRC 比賽！' + '字'.repeat(800) }) })).json() as { id: string; wordCount: number; readingMinutes: number }
    assert.equal(created.wordCount, 12 + 800)
    assert.equal(created.readingMinutes, 2)
  })

  test('toggles one reaction per kind per visitor', async () => {
    const [article] = await (await api('/api/articles')).json() as Array<{ id: string }>
    const react = (reaction: string) => postJson(`/api/articles/${article?.id}/reactions`, { reaction }).then((response) => response.json() as Promise<{ counts: Record<string, number>; mine: string[] }>)
    assert.deepEqual(await react('love'), { counts: { like: 0, love: 1, laugh: 0, wow: 0 }, mine: ['love'] })
    assert.deepEqual((await react('love')).counts.love, 0)
    assert.equal((await postJson(`/api/articles/${article?.id}/reactions`, { reaction: 'angry' })).status, 400)
    assert.equal((await postJson('/api/articles/missing/reactions', { reaction: 'like' })).status, 404)
  })

  test('serves an RSS feed with escaped titles and shareable links', async () => {
    const response = await fetch(`${base}/api/rss.xml`)
    assert.match(response.headers.get('content-type') ?? '', /application\/rss\+xml/)
    const xml = await response.text()
    assert.match(xml, /<title>中文 &amp; &lt;XML&gt;<\/title>/)
    assert.match(xml, /<link>http:\/\/127\.0\.0\.1:\d+\/blog\/post\/[0-9a-f-]+<\/link>/)
  })

  test('reports today and lifetime views', async () => {
    const before = await (await fetch(`${base}/api/visits`)).json() as { today: number; total: number }
    await postJson('/api/analytics/view', { page: 'home' })
    const after = await (await fetch(`${base}/api/visits`)).json() as { today: number; total: number }
    assert.deepEqual({ today: after.today - before.today, total: after.total - before.total }, { today: 1, total: 1 })
  })
})

describe('guestbook', () => {
  test('accepts messages, hides IPs, and supports admin reply and delete', async () => {
    const posted = await postJson('/api/guestbook', { name: '  小明 ', message: '你好！\n\n\n\n第一次來', mood: 'heart' })
    assert.equal(posted.status, 201)
    const entry = await posted.json() as { id: string; name: string; message: string; mood: string; ip?: string }
    assert.deepEqual({ name: entry.name, message: entry.message, mood: entry.mood, ip: entry.ip }, { name: '小明', message: '你好！\n\n第一次來', mood: 'heart', ip: undefined })

    const list = await (await fetch(`${base}/api/guestbook`)).json() as { entries: Array<Record<string, unknown>>; total: number }
    assert.equal(list.total, 1)
    assert.equal('ip' in (list.entries[0] ?? {}), false)

    const admin = await (await api('/api/admin/guestbook')).json() as Array<{ ip: string }>
    assert.equal(admin[0]?.ip, '127.0.0.1')

    const replied = await (await api(`/api/admin/guestbook/${entry.id}`, { method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ reply: '歡迎！' }) })).json() as { reply: string; repliedAt: string }
    assert.equal(replied.reply, '歡迎！')
    assert.ok(replied.repliedAt)

    assert.equal((await api(`/api/admin/guestbook/${entry.id}`, { method: 'DELETE' })).status, 204)
    assert.equal(((await (await fetch(`${base}/api/guestbook`)).json()) as { total: number }).total, 0)
  })

  test('rejects invalid input, drops honeypot posts, and rate-limits', async () => {
    assert.equal((await postJson('/api/guestbook', { name: '', message: 'hi' })).status, 400)
    assert.equal((await postJson('/api/guestbook', { name: 'a', message: 'x'.repeat(301) })).status, 400)
    assert.equal((await postJson('/api/guestbook', { name: 'a', message: 'http://a http://b http://c' })).status, 400)
    for (const message of ['特選', '你好～', '請問特選?', 'hi 👋']) {
      const response = await postJson('/api/guestbook', { name: 'a', message })
      assert.equal(response.status, 400)
      assert.match(((await response.json()) as { message: string }).message, /不要私訊我只傳個「特選」、「你好」/)
    }
    assert.equal((await postJson('/api/guestbook', { name: 'bot', message: 'spam', website: 'http://spam' })).status, 201)
    assert.equal(((await (await fetch(`${base}/api/guestbook`)).json()) as { total: number }).total, 0)
    // The first test used one of the three posts allowed per 10 minutes.
    assert.equal((await postJson('/api/guestbook', { name: 'a', message: '2' })).status, 201)
    assert.equal((await postJson('/api/guestbook', { name: 'a', message: '3' })).status, 201)
    assert.equal((await postJson('/api/guestbook', { name: 'a', message: '4' })).status, 429)
  })
})

test('counts open tabs from heartbeats', async () => {
  const beat = (sessionId: string) => postJson('/api/presence', { sessionId }).then((response) => response.json() as Promise<{ online: number }>)
  const start = (await (await fetch(`${base}/api/presence`)).json() as { online: number }).online
  assert.equal((await beat('tab-aaaaaaaa')).online, start + 1)
  assert.equal((await beat('tab-aaaaaaaa')).online, start + 1)
  assert.equal((await beat('tab-bbbbbbbb')).online, start + 2)
  assert.equal((await postJson('/api/presence', { sessionId: 'x' })).status, 400)
})

describe('visitor location', () => {
  test('resolves Taiwanese coordinates to county and township', async () => {
    assert.deepEqual(await locateVisitor('127.0.0.1', { country: 'TW', city: 'Banqiao', latitude: '25.0117', longitude: '121.4659' }), { country: '台灣', region: '新北市', city: '板橋區' })
    assert.deepEqual(await locateVisitor('127.0.0.1', { country: 'TW', city: 'Neihu District', latitude: '25.0689', longitude: '121.591' }), { country: '台灣', region: '台北市', city: '內湖區' })
  })

  test('reports only the county for city-wide default points', async () => {
    assert.equal(isCountyLevelName('Kaohsiung City'), true)
    assert.equal(isCountyLevelName('New-Taipei'), true)
    assert.equal(isCountyLevelName('Toufen Township'), false)
    assert.deepEqual(await locateVisitor('127.0.0.1', { country: 'TW', city: 'Taipei', latitude: '25.033', longitude: '121.565' }), { country: '台灣', region: '台北市', city: '' })
  })

  test('keeps state and city names outside Taiwan and skips private addresses', async () => {
    assert.deepEqual(await locateVisitor('127.0.0.1', { country: 'JP', region: 'Tokyo', city: 'Chiyoda City' }), { country: '日本', region: 'Tokyo', city: 'Chiyoda City' })
    assert.equal(await locateVisitor('127.0.0.1'), null)
    assert.equal((await locateVisitor('8.8.8.8'))?.country, '美國')
  })
})

test('rate limiter counts per key and caps tracked keys', () => {
  const take = createRateLimiter({ windowMs: 1000, max: 2, maxEntries: 1 })
  assert.equal(take('a', 0), 'allowed')
  assert.equal(take('a', 1), 'allowed')
  assert.equal(take('a', 2), 'limited')
  assert.equal(take('b', 3), 'full')
  assert.equal(take('a', 1000), 'allowed')
})
