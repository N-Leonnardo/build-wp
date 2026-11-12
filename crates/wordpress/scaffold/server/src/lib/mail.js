// Email for form submissions, when SMTP is set in .env. Without it, submissions are only stored
// (and shown in the admin portal's inbox).
import nodemailer from 'nodemailer';
import { config } from '../config.js';

let transport = null;

export function mailEnabled() {
  return Boolean(config.smtp.host && config.smtp.to && config.smtp.from);
}

export async function sendMail({ subject, text, replyTo }) {
  if (!mailEnabled()) return false;
  transport ??= nodemailer.createTransport({
    host: config.smtp.host,
    port: config.smtp.port,
    secure: config.smtp.port === 465,
    auth: config.smtp.user ? { user: config.smtp.user, pass: config.smtp.password } : undefined,
  });
  await transport.sendMail({ from: config.smtp.from, to: config.smtp.to, subject: subject.replace(/[\r\n]+/g, ' ').slice(0, 200), text, replyTo });
  return true;
}
