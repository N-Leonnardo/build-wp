// The admin portal's contract, end to end against an in-memory MongoDB: first-run setup, sign in,
// CSRF, roles, content with WordPress addresses, the resolver, comments, forms and members.
import './setup-env.js';
import assert from 'node:assert/strict';
import { after, before, describe, test } from 'node:test';
import { MongoMemoryServer } from 'mongodb-memory-server';
import mongoose from 'mongoose';
import request from 'supertest';
import { createApp } from '../src/app.js';
import { Content, Form } from '../src/models/index.js';
import { setSchema } from '../src/lib/schema.js';

let mongo;
let app;

before(async () => {
  // A real MongoDB when given (TEST_MONGODB_URI, as CI or Docker does), else one in memory.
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

/// A browser session: cookies kept, the CSRF token echoed. (The agent starts on first use, after
/// the app exists.)
function browser() {
  let agent = null;
  let csrf = null;
  const remember = (res) => {
    for (const c of [].concat(res.headers['set-cookie'] ?? [])) {
      const m = c.match(/^bwp_csrf=([^;]*)/);
      if (m) csrf = m[1];
    }
    return res;
  };
  const send = (method) => (url, body) => {
    agent ??= request.agent(app);
    let req = agent[method](url);
    if (csrf) req = req.set('X-CSRF-Token', csrf);
    return (body ? req.send(body) : req).then(remember);
  };
  return {
    get: send('get'),
    post: send('post'),
    put: send('put'),
    del: send('delete'),
    get raw() {
      agent ??= request.agent(app);
      return agent;
    },
  };
}

describe('admin portal', () => {
  const admin = browser();
  let postId;

  test('asks for the first admin, once', async () => {
    assert.equal((await admin.get('/api/admin/setup')).body.needed, true);
    const weak = await admin.post('/api/admin/setup', { name: 'Ada', email: 'ada@example.com', password: 'short' });
    assert.equal(weak.status, 400);
    const ok = await admin.post('/api/admin/setup', { name: 'Ada', email: 'ada@example.com', password: 'correct horse battery' });
    assert.equal(ok.status, 201, JSON.stringify(ok.body));
    assert.equal((await admin.get('/api/admin/setup')).body.needed, false);
    const again = await browser().post('/api/admin/setup', { name: 'Eve', email: 'eve@example.com', password: 'correct horse battery' });
    assert.equal(again.status, 409);
  });

  test('refuses staff routes without a session and wrong passwords', async () => {
    const stranger = browser();
    assert.equal((await stranger.get('/api/admin/stats')).status, 401);
    assert.equal((await stranger.post('/api/auth/login', { email: 'ada@example.com', password: 'wrong password!' })).status, 401);
    assert.equal((await stranger.post('/api/auth/login', { email: { $ne: '' }, password: 'x' })).status, 400, 'operators are stripped');
  });

  test('needs the CSRF token for changes', async () => {
    const res = await admin.raw.post('/api/admin/content').send({ type: 'post', title: 'No token' });
    assert.equal(res.status, 403);
  });

  test('creates a post at its permalink and resolves it', async () => {
    const res = await admin.post('/api/admin/content', { type: 'post', title: 'Hello World', status: 'publish', content: '<p>Hi<script>alert(1)</script><img src=x onerror="alert(1)"></p>' });
    assert.equal(res.status, 201, JSON.stringify(res.body));
    postId = res.body._id;
    assert.equal(res.body.slug, 'hello-world');
    assert.equal(res.body.path, '/hello-world/');
    assert.ok(!res.body.content.includes('<script') && !res.body.content.includes('onerror'), res.body.content);
    const resolved = await request(app).get('/api/resolve').query({ _path: '/hello-world/' });
    assert.equal(resolved.status, 200);
    assert.equal(resolved.body.template, 'single-post');
    assert.deepEqual(resolved.body.fallbacks, ['single-post', 'single', 'singular', 'index']);
    assert.equal(resolved.body.data.title, 'Hello World');
    assert.match(resolved.body.bodyClass, /single-post/);
    const bare = await request(app).get('/api/resolve').query({ _path: '/hello-world' });
    assert.equal(bare.body.template, 'single-post', 'with or without the trailing slash');
  });

  test('keeps slugs unique and pages nested', async () => {
    const parent = await admin.post('/api/admin/content', { type: 'page', title: 'About', status: 'publish' });
    const child = await admin.post('/api/admin/content', { type: 'page', title: 'Team', status: 'publish', parent: parent.body._id });
    assert.equal(child.body.path, '/about/team/');
    const dup = await admin.post('/api/admin/content', { type: 'post', title: 'Hello World', status: 'publish' });
    assert.equal(dup.body.slug, 'hello-world-2');
    const page = await request(app).get('/api/resolve').query({ _path: '/about/team/' });
    assert.equal(page.body.template, 'page');
  });

  test('drafts stay hidden and 404s are answered', async () => {
    const draft = await admin.post('/api/admin/content', { type: 'post', title: 'Secret plan', status: 'draft' });
    assert.equal((await request(app).get('/api/resolve').query({ _path: draft.body.path })).status, 404);
    const missing = await request(app).get('/api/resolve').query({ _path: '/nope/' });
    assert.equal(missing.status, 404);
    assert.equal(missing.body.template, '404');
  });

  test('searches published content', async () => {
    await Content.syncIndexes();
    const res = await request(app).get('/api/resolve').query({ _path: '/', s: 'hello' });
    assert.equal(res.body.template, 'search');
    assert.ok(res.body.data.items.length >= 1);
  });

  test('authors edit only their own posts and never users', async () => {
    const made = await admin.post('/api/admin/users', { name: 'Al', email: 'al@example.com', role: 'author', password: 'another long password' });
    assert.equal(made.status, 201, JSON.stringify(made.body));
    assert.ok(!('passwordHash' in made.body));
    const author = browser();
    assert.equal((await author.post('/api/auth/login', { email: 'al@example.com', password: 'another long password' })).status, 200);
    assert.equal((await author.get('/api/admin/users')).status, 403);
    assert.equal((await author.put(`/api/admin/content/${postId}`, { title: 'Mine now' })).status, 403);
    const own = await author.post('/api/admin/content', { type: 'post', title: 'By Al', status: 'publish' });
    assert.equal(own.status, 201);
    assert.equal((await author.post('/api/admin/content', { type: 'page', title: 'Al page' })).status, 403);
  });

  test('comments wait for approval', async () => {
    await Content.updateOne({ _id: postId }, { $set: { commentStatus: 'open' } });
    const visitor = browser();
    const c = await visitor.post('/api/comments', { post: postId, authorName: 'Vi', authorEmail: 'vi@example.com', content: 'Nice <b>post</b>' });
    assert.equal(c.status, 201, JSON.stringify(c.body));
    assert.equal(c.body.status, 'pending');
    assert.equal((await request(app).get(`/api/content/${postId}/comments`)).body.comments.length, 0);
    const approve = await admin.put(`/api/admin/comments/${c.body.id}`, { status: 'approved' });
    assert.equal(approve.status, 200);
    const shown = (await request(app).get(`/api/content/${postId}/comments`)).body.comments;
    assert.equal(shown.length, 1);
    assert.ok(shown[0].content.includes('&lt;b&gt;'), 'visitor text is escaped');
    // Spam leaves the site; the pending list is what's left to moderate.
    const spam = await visitor.post('/api/comments', { post: postId, authorName: 'Bot', authorEmail: 'bot@example.com', content: 'Buy now' });
    assert.equal((await admin.get('/api/admin/comments?status=pending')).body.items.length, 1);
    assert.equal((await admin.put(`/api/admin/comments/${spam.body.id}`, { status: 'spam' })).status, 200);
    assert.equal((await admin.get('/api/admin/comments?status=pending')).body.items.length, 0);
    assert.equal((await admin.get('/api/admin/comments?status=spam')).body.items.length, 1);
    assert.equal((await admin.del(`/api/admin/comments/${spam.body.id}`)).status, 200);
    assert.equal((await admin.get('/api/admin/comments?status=spam')).body.items.length, 0);
    // With moderation off, comments show at once.
    await admin.put('/api/admin/settings', { commentModeration: false });
    const direct = await visitor.post('/api/comments', { post: postId, authorName: 'Vi', authorEmail: 'vi@example.com', content: 'Second thought' });
    assert.equal(direct.body.status, 'approved');
    await admin.put('/api/admin/settings', { commentModeration: true });
  });

  test('forms validate, store and export submissions', async () => {
    await Form.create({ key: 'contact', title: 'Contact', fields: [{ name: 'your-email', type: 'email', required: true }, { name: 'topic', type: 'select', options: ['Sales', 'Support'] }] });
    const bad = await request(app).post('/api/forms/contact/submit').send({ data: { 'your-email': 'nope', topic: 'Other' } });
    assert.equal(bad.status, 422);
    assert.ok(bad.body.fields['your-email'] && bad.body.fields.topic);
    const good = await request(app).post('/api/forms/contact/submit').send({ data: { 'your-email': 'a@b.co', topic: 'Sales' } });
    assert.equal(good.status, 200);
    const forms = await admin.get('/api/admin/forms');
    assert.equal(forms.body.items[0].unread, 1);
    const csv = await admin.get(`/api/admin/submissions/export.csv?form=${forms.body.items[0]._id}`);
    assert.match(csv.text, /a@b\.co/);
  });

  test('members sign up only when the site allows it', async () => {
    const res = await request(app).post('/api/auth/register').send({ name: 'Mo', email: 'mo@example.com', password: 'long enough pw' });
    assert.equal(res.status, 403);
    await admin.put('/api/admin/settings', { usersCanRegister: true });
    const ok = await browser().post('/api/auth/register', { name: 'Mo', email: 'mo@example.com', password: 'long enough pw' });
    assert.equal(ok.status, 201);
    assert.equal(ok.body.user.role, 'member');
    const member = browser();
    await member.post('/api/auth/login', { email: 'mo@example.com', password: 'long enough pw' });
    assert.equal((await member.get('/api/admin/stats')).status, 403, 'members never reach the admin API');
  });

  test('the last admin stays', async () => {
    const users = (await admin.get('/api/admin/users')).body.items;
    const me = users.find((u) => u.email === 'ada@example.com');
    assert.equal((await admin.put(`/api/admin/users/${me._id}`, { role: 'editor' })).status, 400);
    assert.equal((await admin.del(`/api/admin/users/${me._id}`)).status, 400);
  });
});
