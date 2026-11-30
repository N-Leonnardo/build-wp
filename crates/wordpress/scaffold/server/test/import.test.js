// Uploading the Build WP Site Exporter JSON from the admin portal: admins only, CSRF, a bad file
// says why, and a good one loads pages, posts, terms and media into the database.
import './setup-env.js';
import assert from 'node:assert/strict';
import { after, before, describe, test } from 'node:test';
import { MongoMemoryServer } from 'mongodb-memory-server';
import mongoose from 'mongoose';
import request from 'supertest';
import { createApp } from '../src/app.js';
import { Content, Media, Term } from '../src/models/index.js';
import { setSchema } from '../src/lib/schema.js';
import { toSeedFiles } from '../src/lib/wpImport.js';

let mongo;
let app;

before(async () => {
  let uri = process.env.TEST_MONGODB_URI;
  if (!uri) {
    mongo = await MongoMemoryServer.create();
    uri = mongo.getUri();
  }
  await mongoose.connect(uri);
  await mongoose.connection.dropDatabase();
  await Promise.all(mongoose.modelNames().map((n) => mongoose.model(n).syncIndexes()));
  setSchema(null);
  app = createApp();
});

after(async () => {
  await mongoose.disconnect();
  await mongo?.stop();
});

const exportFile = {
  format: 'build-wp',
  version: 1,
  site: { name: 'Test site', url: 'http://example.local/' },
  types: { post: { slug: 'post', name: 'Posts' }, page: { slug: 'page', name: 'Pages' } },
  taxonomies: { category: { slug: 'category', name: 'Categories', rest_base: 'categories', types: ['post'] } },
  settings: { title: 'Test site' },
  posts: [
    { id: 10, type: 'page', slug: 'about', status: 'publish', post_title: 'About', title: 'About', content: { raw: '<p>About us</p>', rendered: '<p>About us</p>' }, link: 'http://example.local/about/', terms: [], acf: [], meta: { api_token: 'secret' } },
    { id: 11, type: 'post', slug: 'hello', status: 'publish', post_title: 'Hello', title: 'Hello', content: { raw: '<p>Hi</p>' }, link: 'http://example.local/hello/', terms: { category: [3] } },
  ],
  media: [{ id: 20, title: 'Logo', source_url: 'http://example.local/wp-content/uploads/2025/08/logo.svg', mime_type: 'image/svg+xml', media_details: [] }],
  terms: [{ id: 3, taxonomy: 'category', name: 'News', slug: 'news', link: 'http://example.local/category/news/' }],
  users: [{ id: 1, name: 'Editor', slug: 'editor', password: 'nope' }],
  acf_fields: [],
  menus: { menus: [], items: [], locations: {} },
  warnings: [],
};

function admin() {
  let agent = null;
  let csrf = null;
  const remember = (res) => {
    for (const c of [].concat(res.headers['set-cookie'] ?? [])) {
      const m = c.match(/^bwp_csrf=([^;]*)/);
      if (m) csrf = m[1];
    }
    return res;
  };
  return {
    // Started on first use, after the app exists.
    get agent() {
      agent ??= request.agent(app);
      return agent;
    },
    get csrf() {
      return csrf;
    },
    remember,
  };
}

describe('WordPress export import', () => {
  const a = admin();

  test('the converter drops secret-looking keys and accepts PHP empty lists', () => {
    const { files } = toSeedFiles(structuredClone(exportFile));
    assert.equal(files['posts/page.json'][0].meta.api_token, undefined);
    assert.deepEqual(files['media.json'][0].media_details, { sizes: {} });
    assert.deepEqual(files['posts/post.json'][0].categories, [3]);
    assert.equal(files['authors.json'][0].password, undefined);
  });

  test('only a signed-in admin can import', async () => {
    const res = await request(app).post('/api/admin/import').attach('file', Buffer.from('{}'), 'export.json');
    assert.ok([401, 403].includes(res.status), String(res.status));
  });

  test('an admin signs up', async () => {
    const res = a.remember(await a.agent.post('/api/admin/setup').send({ name: 'Admin', email: 'admin@example.com', password: 'a-long-password-1' }));
    assert.equal(res.status, 201);
  });

  test('a file that is not an export says why', async () => {
    const res = await a.agent.post('/api/admin/import').set('X-CSRF-Token', a.csrf).attach('file', Buffer.from('{"hello":1}'), 'export.json');
    assert.equal(res.status, 400);
    assert.match(res.body.error, /Build WP Site Exporter v1/);
    const bad = await a.agent.post('/api/admin/import').set('X-CSRF-Token', a.csrf).attach('file', Buffer.from('not json'), 'export.json');
    assert.equal(bad.status, 400);
    assert.match(bad.body.error, /valid JSON/);
  });

  test('an export loads pages, posts, terms and media', async () => {
    const res = await a.agent
      .post('/api/admin/import')
      .set('X-CSRF-Token', a.csrf)
      .field('update', 'false')
      .attach('file', Buffer.from(JSON.stringify(exportFile)), 'buildwp-site-export.json');
    assert.equal(res.status, 200, JSON.stringify(res.body));
    assert.equal(res.body.counts['content:page'], 1);
    assert.equal(res.body.counts['content:post'], 1);
    assert.equal(res.body.missingUploads, 1);
    const page = await Content.findOne({ wpId: 10 }).lean();
    assert.equal(page.title, 'About');
    assert.equal(page.path, '/about/');
    assert.equal(page.fields.api_token, undefined);
    const post = await Content.findOne({ wpId: 11 }).lean();
    const news = await Term.findOne({ wpId: 3 }).lean();
    assert.deepEqual(post.terms.map(String), [String(news._id)]);
    assert.equal(await Media.countDocuments({ wpId: 20 }), 1);
  });

  test('importing again keeps edits unless asked to overwrite', async () => {
    await Content.updateOne({ wpId: 10 }, { $set: { title: 'Edited' } });
    const send = (update) =>
      a.agent.post('/api/admin/import').set('X-CSRF-Token', a.csrf).field('update', update).attach('file', Buffer.from(JSON.stringify(exportFile)), 'export.json');
    assert.equal((await send('false')).status, 200);
    assert.equal((await Content.findOne({ wpId: 10 }).lean()).title, 'Edited');
    assert.equal((await send('true')).status, 200);
    assert.equal((await Content.findOne({ wpId: 10 }).lean()).title, 'About');
  });
});
