// Builds adblock-resources.json the way Brave builds its "Ad Block Resources" component
// (brave/brave-core-crx-packager, lib/adBlockRustUtils.js, generateResources):
//   1. uBlock Origin's redirect resources (src/js/redirect-resources.js + web_accessible_resources),
//      minus google-ima-dai.js, as Brave does;
//   2. Brave's own resources (brave/adblock-resources dist/resources.json);
//   3. uBlock Origin's scriptlets (src/js/resources/scriptlets.js), each function's source text.
// Output: a JSON array of adblock-rust `Resource` objects.
//
// Difference from Brave, kept deliberately: scriptlets uBlock Origin marks `requiresTrust` get
// permission 1, so only the lists Shunno trusts (the same ones Brave gives permission_mask 1) can
// use them; Brave relies on its list permissions alone.
//
// This file is not shipped in the browser. CI runs it and publishes the result next to the EXE;
// the browser downloads it with the filter lists. uBlock Origin's code is GPL-3.0 and Brave's
// resources are MPL-2.0; the JSON keeps each resource's source text intact.
//
// Usage: node scripts/build_adblock_resources.mjs <uBlock checkout> <brave resources.json> <out.json>

import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

const [uboRoot, braveJson, outPath] = process.argv.slice(2);
if (!uboRoot || !braveJson || !outPath) {
  console.error('usage: build_adblock_resources.mjs <uBlock dir> <brave resources.json> <out.json>');
  process.exit(2);
}

const mimeFor = (name) => {
  const ext = path.extname(name).toLowerCase();
  return {
    '.js': 'application/javascript',
    '.css': 'text/css',
    '.html': 'text/html',
    '.txt': 'text/plain',
    '.json': 'application/json',
    '.xml': 'text/xml',
    '.gif': 'image/gif',
    '.png': 'image/png',
    '.jpg': 'image/jpeg',
    '.mp3': 'audio/mp3',
    '.mp4': 'video/mp4',
    '.svg': 'image/svg+xml',
  }[ext] || 'application/octet-stream';
};

const out = [];
const names = new Set();
const add = (r) => {
  if (names.has(r.name)) return;
  names.add(r.name);
  out.push(r);
};

// 1. Redirect resources.
const war = path.join(uboRoot, 'src', 'web_accessible_resources');
const { default: redirectMap } = await import(pathToFileURL(path.join(uboRoot, 'src', 'js', 'redirect-resources.js')).href);
for (const [name, props] of redirectMap) {
  if (name === 'google-ima-dai.js') continue;
  const file = path.join(war, name);
  if (!fs.existsSync(file)) continue;
  const aliases = [];
  if (props && props.alias) aliases.push(...(Array.isArray(props.alias) ? props.alias : [props.alias]));
  add({
    name,
    aliases,
    kind: { mime: mimeFor(name) },
    content: fs.readFileSync(file).toString('base64'),
  });
}

// 2. Brave's resources.
for (const r of JSON.parse(fs.readFileSync(braveJson, 'utf8'))) add(r);

// 3. uBlock Origin's scriptlets.
const { builtinScriptlets } = await import(pathToFileURL(path.join(uboRoot, 'src', 'js', 'resources', 'scriptlets.js')).href);
const byName = new Map(builtinScriptlets.map((s) => [s.name, s]));
for (const s of builtinScriptlets) {
  for (const dep of s.dependencies ?? []) {
    if (!byName.has(dep)) console.warn(`uBO scriptlet ${s.name} is missing dependency ${dep}`);
  }
}
let trusted = 0;
for (const s of builtinScriptlets) {
  const r = {
    name: s.name,
    aliases: s.aliases ?? [],
    kind: { mime: 'application/javascript' },
    content: Buffer.from(s.fn.toString()).toString('base64'),
    dependencies: s.dependencies ?? [],
  };
  if (s.requiresTrust) {
    r.permission = 1;
    trusted++;
  }
  add(r);
}

fs.writeFileSync(outPath, JSON.stringify(out));
console.log(`${out.length} resources (${builtinScriptlets.length} uBO scriptlets, ${trusted} trusted) -> ${outPath}`);
