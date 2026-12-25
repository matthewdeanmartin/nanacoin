import { defineConfig } from 'vitest/config';

export default defineConfig({
  test: {
    // Node's own localStorage needs a flag and hides jsdom's.
    execArgv: ['--no-experimental-webstorage'],
  },
});
