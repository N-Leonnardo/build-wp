// npm run seed [-- --update]: load content/ into MongoDB. --update overwrites items edited since.
import mongoose from 'mongoose';
import { config } from '../src/config.js';
import { seed } from '../src/seed/index.js';

const update = process.argv.includes('--update');
await mongoose.connect(config.mongoUri);
try {
  const report = await seed({ update });
  console.log(report ? JSON.stringify(report.counts, null, 2) : 'Nothing to load: content/ has no export.');
} finally {
  await mongoose.disconnect();
}
