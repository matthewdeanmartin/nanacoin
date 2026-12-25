import { defineConfig } from 'vitest/config';

export default defineConfig({
  test: { execArgv: ['--no-experimental-webstorage'], coverage: { provider: 'v8', reportsDirectory: 'coverage/demo' } },
});
