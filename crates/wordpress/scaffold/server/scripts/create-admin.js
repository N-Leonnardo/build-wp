// npm run create-admin: make an admin account from the terminal (the admin portal also asks for
// one on its first visit). Reads ADMIN_NAME, ADMIN_EMAIL and ADMIN_PASSWORD, or asks.
import bcrypt from 'bcryptjs';
import mongoose from 'mongoose';
import readline from 'node:readline/promises';
import { config } from '../src/config.js';
import { User } from '../src/models/index.js';

const rl = readline.createInterface({ input: process.stdin, output: process.stdout });
const ask = async (q, env) => process.env[env] || (await rl.question(q)).trim();

await mongoose.connect(config.mongoUri);
try {
  const name = await ask('Name: ', 'ADMIN_NAME');
  const email = (await ask('Email: ', 'ADMIN_EMAIL')).toLowerCase();
  const password = await ask('Password (12+ characters): ', 'ADMIN_PASSWORD');
  if (!name || !email.includes('@') || password.length < 12) throw new Error('A name, an email and a password of at least 12 characters are needed.');
  if (await User.exists({ email })) throw new Error('A user with this email already exists.');
  await User.create({ name, email, role: 'admin', passwordHash: await bcrypt.hash(password, 12) });
  console.log(`Admin ${email} created. Sign in at /admin.`);
} catch (e) {
  console.error(e.message);
  process.exitCode = 1;
} finally {
  rl.close();
  await mongoose.disconnect();
}
