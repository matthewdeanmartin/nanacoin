import { spawnSync } from 'node:child_process';
import { copyFileSync, mkdirSync } from 'node:fs';
const themes = ['pocket','gazette','workshop','orbit','terminal','bazaar'];
for (const theme of themes) {
  const result = spawnSync(process.execPath, ['node_modules/@angular/cli/bin/ng.js','build',theme], {stdio:'inherit'});
  if (result.status !== 0) process.exit(result.status ?? 1);
  // A flat static tree: each folder can also be deployed by itself.
  const { readdirSync } = await import('node:fs');
  for (const file of readdirSync(`dist/${theme}/browser`)) copyFileSync(`dist/${theme}/browser/${file}`,`dist/${theme}/${file}`);
}
mkdirSync('dist',{recursive:true});
copyFileSync('index.html','dist/index.html');
console.log('\nSix independent Angular sites built. Serve dist/ to open the comparison gallery.');
