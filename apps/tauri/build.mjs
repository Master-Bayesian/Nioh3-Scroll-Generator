import { build } from 'esbuild';
import { cp, mkdir, readFile, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { withDarkTheme, arcTone } from '../workshop/dark-theme.mjs';
// The Nexus Mods edition has no online panel: one module stands in for all of them.
const nexus = process.env.NIOH3_EDITION === 'nexus';
if (!nexus && process.env.NIOH3_EDITION) throw new Error('Unknown NIOH3_EDITION');
const offlinePanels = {name: 'nexus-stubs', setup(build) {
  build.onResolve({filter: /^\.\/(?:Updates|VisualAddonPanel|SettingsSupport|SupportPrompt)$/},
    () => ({path: resolve('apps/workshop/nexus-stubs.tsx')}));
  build.onLoad({filter: /[\\/]workshop[\\/]catalog\.json$/}, async ({path}) => {
    const {github: _github, qq: _qq, qqInvite: _qqInvite, ...catalog} = JSON.parse(await readFile(path, 'utf8'));
    return {contents: JSON.stringify(catalog), loader: 'json'};
  });
}};
await mkdir('apps/tauri/dist', { recursive: true });
await cp('apps/workshop/assets/skill-maps', 'apps/tauri/dist/assets/skill-maps', {recursive: true});
await build({entryPoints:['apps/tauri/entry.ts'],outfile:'apps/tauri/dist/app.js',bundle:true,platform:'browser',format:'esm',minify:true,jsx:'transform',jsxFactory:'localizedElement',tsconfigRaw:{compilerOptions:{jsx:'react',jsxFactory:'localizedElement'}},inject:['apps/workshop/presentation-jsx.ts'],loader:{'.woff2':'dataurl'},define:{'process.env.NODE_ENV':'"production"',NIOH3_NEXUS_EDITION:String(nexus)},plugins:nexus?[offlinePanels]:[]});
if (nexus) {
  const script = await readFile('apps/tauri/dist/app.js', 'utf8');
  const found = ['github.com', 'qm.qq.com', '1106302479', 'ko-fi.com', 'masterbayesian.com', 'telemetry:ping', 'review:link'].filter(text => script.includes(text));
  if (found.length) throw new Error('The Nexus edition still contains: ' + found.join(', '));
}
// The dark theme (#14) is derived from the built light stylesheet, as the
// browser build does; without it the 深色 setting changed nothing here.
await writeFile('apps/tauri/dist/app.css', withDarkTheme(await readFile('apps/tauri/dist/app.css', 'utf8'), arcTone));
await writeFile('apps/tauri/dist/index.html', '<!doctype html><html lang="zh-CN"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>独脚踏鞴工作室</title><link rel="stylesheet" href="app.css"></head><body><div id="root"></div><script type="module" src="app.js"></script></body></html>');
