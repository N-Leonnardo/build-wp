import './setup-env.js';
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import { after, before, test } from 'node:test';
import { MongoMemoryServer } from 'mongodb-memory-server';
import mongoose from 'mongoose';
import request from 'supertest';
import { createApp } from '../src/app.js';
import { config } from '../src/config.js';
import { Content, User } from '../src/models/index.js';
import { seed } from '../src/seed/index.js';
import { setSchema } from '../src/lib/schema.js';

let mongo;
let app;
const PASSWORD = 'synthetic-test-passphrase';
function browser() {
  let agent;
  let csrf;
  const send = (method) => async (url, body) => {
    agent ??= request.agent(app);
    let req = agent[method](url);
    if (csrf) req = req.set('X-CSRF-Token', csrf);
    const response = await (body ? req.send(body) : req);
    for (const cookie of response.headers['set-cookie'] ?? []) {
      const match = cookie.match(/^bwp_csrf=([^;]*)/);
      if (match) csrf = match[1];
    }
    return response;
  };
  return { get: send('get'), post: send('post'), put: send('put'), del: send('delete') };
}
const admin = browser();
let adminId;
async function login(client, email, password = PASSWORD) {
  const result = await client.post('/api/auth/login', { email, password });
  assert.equal(result.status, 200, JSON.stringify(result.body));
}
async function create(email, role = 'editor', status = 'active') {
  const result = await admin.post('/api/admin/users', { name: 'Synthetic account', email, password: PASSWORD, role, status });
  assert.equal(result.status, 201, JSON.stringify(result.body));
  assert.ok(!('passwordHash' in result.body) && !('tokenVersion' in result.body));
  return result.body;
}
before(async () => {
  let uri = process.env.TEST_MONGODB_URI;
  if (!uri) { mongo = await MongoMemoryServer.create(); uri = mongo.getUri(); }
  await mongoose.connect(uri);
  await mongoose.connection.dropDatabase();
  await Promise.all(mongoose.modelNames().map((n) => mongoose.model(n).syncIndexes()));
  app = createApp();
  const result = await admin.post('/api/admin/setup', { name: 'Synthetic administrator', email: 'owner@example.test', password: PASSWORD });
  assert.equal(result.status, 201);
  adminId = result.body.user.id;
});
after(async () => { await mongoose.disconnect(); await mongo?.stop(); });

test('create/list/update users are real, validated, unique, and never leak credential fields', async () => {
  const user = await create(' EDITOR@example.test ');
  assert.equal(user.email, 'editor@example.test');
  assert.equal(user.status, 'active');
  assert.equal((await admin.post('/api/admin/users', { name: 'Duplicate', email: 'editor@example.test', password: PASSWORD, role: 'editor' })).status, 409);
  for (const patch of [{ role: 'superuser' }, { password: 'short' }, { name: '' }, { email: 'not-an-email' }, { status: 'pending' }, { tokenVersion: 0 }, {}]) {
    assert.equal((await admin.put(`/api/admin/users/${user._id}`, patch)).status, 400);
  }
  const updated = await admin.put(`/api/admin/users/${user._id}`, { name: 'Updated account', email: 'edited@example.test', role: 'author', status: 'active' });
  assert.equal(updated.status, 200);
  assert.equal(updated.body.name, 'Updated account');
  assert.equal(updated.body.email, 'edited@example.test');
  assert.equal((await admin.put(`/api/admin/users/${user._id}`, { email: 'owner@example.test' })).status, 409);
  const list = await admin.get('/api/admin/users');
  assert.ok(list.body.items.some((u) => u._id === user._id));
  assert.ok(list.body.items.every((u) => !('passwordHash' in u) && !('tokenVersion' in u)));
  assert.equal((await admin.put('/api/admin/users/not-an-id', { name: 'X' })).status, 400);
  assert.equal((await admin.del('/api/admin/users/000000000000000000000000')).status, 404);
});

test('non-admin and anonymous accounts cannot create, edit, list, reset or delete users', async () => {
  const user = await create('restricted@example.test', 'editor');
  const editor = browser();
  await login(editor, user.email);
  for (const client of [editor, browser()]) {
    const expected = client === editor ? 403 : 401;
    assert.equal((await client.get('/api/admin/users')).status, expected);
    assert.equal((await client.post('/api/admin/users', { name: 'X', email: 'x@example.test', role: 'admin', password: PASSWORD })).status, expected);
    assert.equal((await client.put(`/api/admin/users/${user._id}`, { password: PASSWORD })).status, expected);
    assert.equal((await client.del(`/api/admin/users/${user._id}`)).status, expected);
  }
});

test('self-deletion/demotion/disable and last-active-admin changes are server-enforced', async () => {
  assert.equal((await admin.del(`/api/admin/users/${adminId}`)).status, 400);
  assert.equal((await admin.put(`/api/admin/users/${adminId}`, { role: 'editor' })).status, 400);
  assert.equal((await admin.put(`/api/admin/users/${adminId}`, { status: 'disabled' })).status, 400);
  // Even an already-authenticated actor made disabled out of band cannot remove the final admin.
  const stale = await create('stale@example.test', 'admin');
  const client = browser(); await login(client, stale.email);
  await User.updateOne({ _id: stale._id }, { $set: { status: 'disabled' } });
  assert.equal((await client.del(`/api/admin/users/${adminId}`)).status, 401);
  assert.equal(await User.countDocuments({ role: 'admin', status: 'active' }), 1);
  // Disabled admins don't count towards the guard, but may be removed safely.
  assert.equal((await admin.del(`/api/admin/users/${stale._id}`)).status, 200);
});

test('password reset invalidates existing sessions and old passwords; no-op edits keep sessions', async () => {
  const user = await create('reset@example.test');
  const client = browser(); await login(client, user.email);
  assert.equal((await admin.put(`/api/admin/users/${user._id}`, { role: 'editor', status: 'active', name: 'Renamed' })).status, 200);
  assert.equal((await client.get('/api/admin/stats')).status, 200);
  const changed = await admin.put(`/api/admin/users/${user._id}`, { password: 'new-synthetic-passphrase' });
  assert.equal(changed.status, 200);
  assert.equal((await client.get('/api/admin/stats')).status, 401);
  assert.equal((await browser().post('/api/auth/login', { email: user.email, password: PASSWORD })).status, 401);
  await login(client, user.email, 'new-synthetic-passphrase');
});

test('role/email/status changes revoke sessions, disabled users cannot sign in, deleted users lose access', async () => {
  const user = await create('revoke@example.test');
  const client = browser(); await login(client, user.email);
  await admin.put(`/api/admin/users/${user._id}`, { role: 'author' });
  assert.equal((await client.get('/api/admin/stats')).status, 401);
  await login(client, user.email);
  await admin.put(`/api/admin/users/${user._id}`, { email: 'renamed@example.test' });
  assert.equal((await client.get('/api/admin/stats')).status, 401);
  await login(client, 'renamed@example.test');
  await admin.put(`/api/admin/users/${user._id}`, { status: 'disabled' });
  assert.equal((await client.get('/api/admin/stats')).status, 401);
  assert.equal((await browser().post('/api/auth/login', { email: 'renamed@example.test', password: PASSWORD })).status, 401);
  await admin.put(`/api/admin/users/${user._id}`, { status: 'active' });
  await login(client, 'renamed@example.test');
  const content = await client.post('/api/admin/content', { type: 'post', title: 'Retained authored content' });
  assert.equal(content.status, 201);
  assert.equal((await admin.del(`/api/admin/users/${user._id}`)).status, 200);
  assert.equal((await client.get('/api/admin/stats')).status, 401);
  assert.ok(await Content.exists({ _id: content.body._id }));
});

test('simultaneous mutual admin demotions cannot remove both administrators', async () => {
  const peer = await create('peer@example.test', 'admin');
  const second = browser(); await login(second, peer.email);
  const results = await Promise.all([
    admin.put(`/api/admin/users/${peer._id}`, { role: 'editor' }),
    second.put(`/api/admin/users/${adminId}`, { role: 'editor' }),
  ]);
  assert.equal(results.filter((r) => r.status === 200).length, 1);
  assert.ok(results.some((r) => [400, 401, 403].includes(r.status)));
  assert.equal(await User.countDocuments({ role: 'admin', status: 'active' }), 1);
  // Restore fixtures through the surviving real admin, not a bypassing API.
  const winner = results[0].status === 200 ? admin : second;
  const loserId = results[0].status === 200 ? peer._id : adminId;
  assert.equal((await winner.put(`/api/admin/users/${loserId}`, { role: 'admin' })).status, 200);
  await login(admin, 'owner@example.test');
  assert.equal((await admin.del(`/api/admin/users/${peer._id}`)).status, 200);
});

test('safe re-seed preserves canonical titles, title maps, nested ACF, edits and actual accounts', async () => {
  const dir = config.contentDir;
  await fs.mkdir(path.join(dir, 'posts'), { recursive: true });
  await fs.mkdir(path.join(dir, 'db'), { recursive: true });
  await fs.writeFile(path.join(dir, 'types.json'), JSON.stringify({ page: {} }));
  const data = [{ id: 501, type: 'page', post_title: 'Canonical &amp; title', title: { rendered: 'Not an ACF heading' }, slug: 'canonical', status: 'publish', link: '/canonical/', acf: { hero: { title: 'Hero heading', blocks: [{ title: 'Nested heading' }] } }, title_map: { '/acf/hero/title': 'Hero heading', '/acf/hero/blocks/0/title': 'Nested heading' }, acf_raw: { field_hero: { field_title: 'Hero heading' } } }];
  await fs.writeFile(path.join(dir, 'posts/page.json'), JSON.stringify(data));
  await fs.writeFile(path.join(dir, 'db/postmeta.json'), JSON.stringify({ 501: { build_wp_import: { post_title: 'Canonical &amp; title', title_map: data[0].title_map } } }));
  const accounts = (await User.find().sort({ _id: 1 }).lean()).map((u) => ({ id: String(u._id), hash: u.passwordHash, version: u.tokenVersion, role: u.role }));
  await seed();
  let page = await Content.findOne({ wpId: 501 }).lean();
  assert.equal(page.title, 'Canonical & title');
  assert.equal(page.postTitle, 'Canonical & title');
  assert.deepEqual(page.titleMap, data[0].title_map);
  assert.deepEqual(page.importMeta.acf_raw, data[0].acf_raw);
  assert.equal(page.fields.hero.blocks[0].title, 'Nested heading');
  await Content.updateOne({ _id: page._id }, { $set: { title: 'Local edit', 'fields.hero.title': 'Edited hero' } });
  await seed();
  page = await Content.findById(page._id).lean();
  assert.equal(page.title, 'Local edit');
  assert.equal(page.fields.hero.title, 'Edited hero');
  assert.equal(await Content.countDocuments({ wpId: 501 }), 1);
  await seed({ update: true });
  page = await Content.findById(page._id).lean();
  assert.equal(page.title, 'Canonical & title');
  assert.equal(page.fields.hero.title, 'Hero heading');
  assert.deepEqual((await User.find().sort({ _id: 1 }).lean()).map((u) => ({ id: String(u._id), hash: u.passwordHash, version: u.tokenVersion, role: u.role })), accounts);
  // Editorial saves cannot overwrite provenance with a submitted titleMap/importMeta.
  const saved = await admin.put(`/api/admin/content/${page._id}`, { title: 'New editorial title', fields: page.fields, titleMap: {}, importMeta: {} });
  assert.equal(saved.status, 200);
  assert.equal(saved.body.postTitle, 'Canonical & title');
  assert.deepEqual(saved.body.titleMap, data[0].title_map);
  await fs.rm(path.join(dir, 'types.json'));
  setSchema(null);
});