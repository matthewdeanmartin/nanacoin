import { defineConfig } from 'vitest/config';

// Angular supplies compilation, jsdom and test discovery. Only customize coverage output.
export default defineConfig({
  test: { execArgv: ['--no-experimental-webstorage'], coverage: { provider: 'v8', reportsDirectory: 'coverage/live' } },
});
