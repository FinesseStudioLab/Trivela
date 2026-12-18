import 'dotenv/config';
import { startServer } from './index.js';
import { log } from './middleware/logger.js';

startServer().catch((error) => {
  log.error({ err: error }, 'Failed to start server');
  process.exit(1);
});
