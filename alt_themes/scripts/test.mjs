import { build } from 'esbuild';
import { mkdir, rm } from 'node:fs/promises';
await mkdir('out-tsc',{recursive:true});
await build({entryPoints:['scripts/state.test.ts'],outfile:'out-tsc/state.test.mjs',bundle:true,platform:'node',format:'esm',packages:'external',tsconfig:'tsconfig.json'});
try { await import('../out-tsc/state.test.mjs'); }
finally { await rm('out-tsc/state.test.mjs',{force:true}); }
