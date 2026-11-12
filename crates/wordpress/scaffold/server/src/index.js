// Starts the API: connects to MongoDB, loads the exported content on a first start when asked
// (SEED_ON_START=true, as Docker does), then listens.
import mongoose from 'mongoose';
import { createApp } from './app.js';
import { config } from './config.js';
import { seed } from './seed/index.js';

async function main() {
  await mongoose.connect(config.mongoUri);
  if (config.seedOnStart) {
    const report = await seed({ onlyIfEmpty: true });
    if (report) console.log('[seed]', JSON.stringify(report.counts));
  }
  const app = createApp();
  const server = app.listen(config.port, () => console.log(`API listening on http://127.0.0.1:${config.port}`));
  const stop = () => server.close(() => mongoose.disconnect().finally(() => process.exit(0)));
  process.on('SIGTERM', stop);
  process.on('SIGINT', stop);
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
