import './setup-env.js';
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import { after, before, beforeEach, test } from 'node:test';
import { MongoMemoryServer } from 'mongodb-memory-server';
import mongoose from 'mongoose';
import request from 'supertest';
import { createApp } from '../src/app.js';
import { config } from '../src/config.js';
import { allowsPage, readPageScope } from '../src/lib/pageScope.js';
import { schema, setSchema } from '../src/lib/schema.js';
import { Content, Term } from '../src/models/index.js';

let mongo;
let app;
let initialSchema;
let hiddenId;
const scopeFile = path.join(config.contentDir, 'page-scope.json');
const scope = (pages) => ({ version: 1, pages: pages.map(([route, paged = false]) => ({ path: route, paged })) });
const writeScope = (pages) => fs.writeFile(scopeFile, JSON.stringify(scope(pages)));
const resolve = (route, query = {}) => request(app).get('/api/resolve').query({ _path: route, ...query });

before(async () => {
  let uri = process.env.TEST_MONGODB_URI;
  if (!uri) { mongo = await MongoMemoryServer.create(); uri = mongo.getUri(); }
  await mongoose.connect(uri);
  await mongoose.connection.dropDatabase();
  await Promise.all(mongoose.modelNames().map((name) => mongoose.model(name).syncIndexes()));
  setSchema(null);
  initialSchema = schema();
  app = createApp();
  const term = await Term.create({ wpId: 1, taxonomy: 'category', name: 'News', slug: 'news', path: '/category/news/' });
  const docs = await Content.create([
    { wpId: 2, type: 'page', title: 'Selected', path: '/selected/', status: 'publish' },
    { wpId: 3, type: 'page', title: 'Unselected', path: '/hidden/', status: 'publish' },
    { wpId: 4, type: 'page', title: 'Blog', path: '/blog/', status: 'publish' },
    { wpId: 5, type: 'page', title: 'Plain permalink', path: '/plain/', status: 'publish' },
    { wpId: 6, type: 'page', title: 'Front', path: '/front/', status: 'publish' },
    { wpId: 20, type: 'post', title: 'Example post', path: '/example/', status: 'publish', terms: [term._id], authorSlug: 'writer', authorName: 'Writer', publishedAt: new Date('2024-05-21T12:00:00Z') },
    { wpId: 21, type: 'post', title: 'Another post', path: '/another/', status: 'publish' },
    { wpId: 22, type: 'event', title: 'Dynamic event', path: '/event/launch/', status: 'publish' },
  ]);
  hiddenId = String(docs[1]._id);
});

beforeEach(async () => {
  setSchema({ ...initialSchema, site: { ...initialSchema.site, showOnFront: 'posts', pageForPosts: 4, pageOnFront: null } });
  await writeScope([['/selected/'], ['/blog/', true], ['/?page_id=5']]);
});

after(async () => {
  await fs.rm(scopeFile, { force: true });
  await mongoose.disconnect();
  await mongo?.stop();
});

test('only selected Page routes resolve; imported and newly-created pages cannot leak through the fallback', async () => {
  for (const route of ['/selected', '/selected/']) {
    const response = await resolve(route);
    assert.equal(response.status, 200);
    assert.equal(response.body.data.wpId, 2);
  }
  for (const [route, query] of [['/hidden/'], ['/', { page_id: '3' }], ['/', { p: '3' }], ['/selected/', { page_id: '3' }], ['/hidden/', { preview: 'true' }]]) {
    const response = await resolve(route, query);
    assert.equal(response.status, 404, JSON.stringify({ route, query, result: response.body }));
    assert.equal(response.body.template, '404');
    assert.ok(!JSON.stringify(response.body).includes('Unselected'));
  }
  await Content.create({ wpId: 7, type: 'page', title: 'Created later', path: '/new-page/', status: 'publish' });
  assert.equal((await resolve('/new-page/')).status, 404);
});

test('plain permalink queries stay distinct from home, each other and their pretty aliases', async () => {
  assert.equal((await resolve('/', { page_id: '5' })).body.data.wpId, 5);
  assert.equal((await resolve('/?page_id=5')).body.data.wpId, 5, 'direct full-address callers also work');
  assert.equal((await resolve('/plain/')).status, 404, 'only the approved address is recreated');
  assert.equal((await resolve('/')).status, 404);
  assert.equal((await resolve('/', { page_id: '2' })).status, 404);
  await writeScope([['/']]);
  assert.equal((await resolve('/')).status, 200);
  assert.equal((await resolve('/', { page_id: '3' })).status, 404, 'approving / does not approve every plain permalink');
});

test('approved blog/home preserve path and query pagination, without granting ordinary Page pagination', async () => {
  for (const [route, query, page] of [['/blog/', {}, 1], ['/blog/page/2/', {}, 2], ['/blog', { paged: '3' }, 3], ['/blog/', { page: '4' }, 4]]) {
    const response = await resolve(route, query);
    assert.equal(response.status, 200);
    assert.equal(response.body.template, 'home');
    assert.equal(response.body.data.pagination.page, page);
  }
  assert.equal((await resolve('/selected/page/2/')).status, 404);
  assert.equal((await resolve('/page/2/')).status, 404, 'home is not implicitly selected');
  await writeScope([['/', true]]);
  assert.equal((await resolve('/page/2/')).body.data.pagination.page, 2);
  assert.equal((await resolve('/', { paged: '3' })).body.data.pagination.page, 3);
  await writeScope([['/?page_id=4', true]]);
  assert.equal((await resolve('/', { page_id: '4', paged: '2' })).body.data.pagination.page, 2);
  assert.equal((await resolve('/page/3/', { page_id: '4' })).body.data.pagination.page, 3);
  assert.equal((await resolve('/')).status, 404);
});

test('a configured static front page is not synthesized or publicly exposed when unselected', async () => {
  setSchema({ ...initialSchema, site: { ...initialSchema.site, showOnFront: 'page', pageOnFront: 6 } });
  assert.equal((await resolve('/')).status, 404);
  await writeScope([['/']]);
  assert.equal((await resolve('/')).body.template, 'front-page');
  assert.equal((await resolve('/front/')).status, 404);
  await writeScope([]);
  assert.equal((await resolve('/')).status, 404);
  setSchema({ ...initialSchema, site: { ...initialSchema.site, showOnFront: 'page', pageOnFront: 999 } });
  assert.equal((await resolve('/')).status, 404, 'a missing imported front page must not synthesize an unselected home');
});

test('dynamic posts, non-example posts, custom types, archives and search are not blanket blocked', async () => {
  await writeScope([]);
  setSchema({ ...initialSchema, types: [...initialSchema.types, { slug: 'event', label: 'Events', hasArchive: true, archivePath: '/events/' }] });
  for (const [route, query, template] of [
    ['/example/', {}, 'single-post'], ['/another/', {}, 'single-post'],
    ['/', { p: '20' }, 'single-post'], ['/event/launch/', {}, 'single-event'], ['/events/page/2/', {}, 'archive-event'],
    ['/category/news/page/2/', {}, 'category'], ['/author/writer/', {}, 'author'],
    ['/2024/05/', {}, 'date'], ['/', { s: 'Example' }, 'search'],
  ]) {
    const response = await resolve(route, query);
    assert.equal(response.status, 200, JSON.stringify(response.body));
    assert.equal(response.body.template, template);
  }
});

test('malformed, unsupported, oversized and unreadable scope fail closed for Page/home, not posts', async () => {
  for (const input of ['{', 'null', '{}', '{"version":2,"pages":[]}', '{"version":1,"pages":[{"path":"/","paged":true},{}]}', JSON.stringify(scope([['https://example.test/']])), JSON.stringify(scope([['//foreign/']])), ' '.repeat(4 * 1024 * 1024 + 1)]) {
    await fs.writeFile(scopeFile, input);
    assert.equal((await resolve('/selected/')).status, 404);
    assert.equal((await resolve('/')).status, 404);
    assert.equal((await resolve('/example/')).status, 200);
  }
  await fs.rm(scopeFile);
  await fs.mkdir(scopeFile);
  assert.equal((await resolve('/selected/')).status, 404);
  await fs.rmdir(scopeFile);
  await fs.symlink(path.join(config.contentDir, 'missing-scope.json'), scopeFile);
  assert.equal((await resolve('/selected/')).status, 404, 'a broken scope link is not legacy absence');
  await fs.rm(scopeFile);
  await writeScope([]);
  assert.equal((await resolve('/selected/')).status, 404);
});

test('missing scope alone keeps legacy scaffold routing', async () => {
  await fs.rm(scopeFile);
  assert.equal(readPageScope(), null);
  assert.equal((await resolve('/hidden/')).status, 200);
  assert.equal((await resolve('/')).body.template, 'home');
});

test('query identity and pagination validation are conservative and order independent', () => {
  const selected = scope([['/?page_id=5&lang=en'], ['/blog/?lang=en', true]]);
  assert.equal(allowsPage(selected, '/', { lang: 'en', page_id: '5' }), true);
  assert.equal(allowsPage(selected, '/', { page_id: '5' }), false);
  assert.equal(allowsPage(selected, '/blog/page/2/', { lang: 'en' }), true);
  assert.equal(allowsPage(selected, '/blog/', { lang: 'en', paged: '-1' }), false);
  assert.equal(allowsPage(selected, '/blog/page/0/', { lang: 'en' }), false);
  assert.equal(allowsPage(selected, '/blog/', { lang: 'en', paged: ['1', '2'] }), false);
  assert.equal(allowsPage(selected, '/blog/', { lang: 'en', page_id: '3' }), false);
  assert.equal(allowsPage(scope([['/?page_id=5&ref=why?yes']]), '/', { page_id: '5', ref: 'why?yes' }), true);
});

test('scope does not remove source data or prevent admin editing and API access', async () => {
  await writeScope([]);
  const publicData = await request(app).get('/api/content?type=page');
  assert.equal(publicData.status, 200);
  assert.ok(publicData.body.items.some((item) => item.wpId === 3));
  const agent = request.agent(app);
  const setup = await agent.post('/api/admin/setup').send({ name: 'Scope editor', email: 'scope@example.test', password: 'synthetic-scope-passphrase' });
  assert.equal(setup.status, 201);
  const staffCsrf = setup.body.csrfToken;
  const items = await agent.get('/api/admin/content?type=page');
  assert.equal(items.status, 200);
  assert.ok(items.body.items.some((item) => item.wpId === 3));
  const updated = await agent.put(`/api/admin/content/${hiddenId}`).set('X-CSRF-Token', staffCsrf).send({ title: 'Still editable' });
  assert.equal(updated.status, 200);
  assert.equal(updated.body.title, 'Still editable');
  assert.equal((await agent.get('/api/resolve').query({ _path: '/', page_id: '3', preview: 'true' })).status, 404, 'staff preview is not an implicit public-page approval');
});

test('client matching keeps plain permalink Pages separate from /, dynamic posts and search', async () => {
  // Exercise the shipped matcher itself, with only React lazy and its generated entries replaced.
  // A data module avoids requiring a client build or importing JSX in Node's test runner.
  const original = await fs.readFile(new URL('../../client/src/site/staticPages.js', import.meta.url), 'utf8');
  const testSource = original
    .replace("import { lazy } from 'react';", 'const lazy = (load) => load;')
    .replace("import { pages } from './pages/index.js';", `const pages = ${JSON.stringify([
      { path: '/', paged: false }, { path: '/?page_id=5', paged: false },
      { path: '/blog/', paged: true }, { path: '/?page_id=4&lang=en', paged: true },
      { path: '/?page_id=5&ref=why?yes', paged: false },
    ])};`);
  const { findPage } = await import(`data:text/javascript;base64,${Buffer.from(testSource).toString('base64')}`);
  assert.equal(findPage('/').entry.path, '/');
  assert.equal(findPage('/', '?page_id=5').entry.path, '/?page_id=5');
  assert.equal(findPage('/', '?ref=why%3Fyes&page_id=5').entry.path, '/?page_id=5&ref=why?yes');
  assert.equal(findPage('/', '?page_id=3'), null);
  assert.equal(findPage('/', '?p=20'), null);
  assert.equal(findPage('/', '?s=hello'), null);
  assert.equal(findPage('/blog/page/2/').page, 2);
  assert.equal(findPage('/blog', '?paged=3').page, 3);
  assert.equal(findPage('/', '?lang=en&page_id=4&paged=2').page, 2);
  assert.equal(findPage('/blog', '?page_id=3'), null);
  assert.equal(findPage('/blog', '?paged=-1'), null);
  assert.equal(findPage('/blog/page/0/'), null);
  assert.equal(findPage('/page/2/'), null);
});