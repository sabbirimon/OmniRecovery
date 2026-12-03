// Check the assets actually linked into each architecture. The 0.3.16 Mac app's
// HTML and JS came from different builds, which stopped native window startup.
const fs = require('node:fs');
const path = require('node:path');
const {brotliDecompressSync} = require('node:zlib');

function checkRelease(release) {
  const basename = path.join(release, 'omnirecovery-desktop');
  const executable = fs.readFileSync(fs.existsSync(basename) ? basename : basename + '.exe');
  const pages = new Map();
  const scripts = new Map();
  const styles = new Set();
  const seen = new Set();
  const build = path.join(release, 'build');
  for (const crate of fs.readdirSync(build).filter(name => name.startsWith('omnirecovery-desktop-'))) {
    const assets = path.join(build, crate, 'out', 'tauri-codegen-assets');
    if (!fs.existsSync(assets)) continue;
    for (const name of fs.readdirSync(assets)) {
      if (seen.has(name) || !/\.(js|html|css)$/.test(name)) continue;
      seen.add(name);
      const compressed = fs.readFileSync(path.join(assets, name));
      if (!executable.includes(compressed)) continue;
      const source = brotliDecompressSync(compressed).toString('utf8');
      if (name.endsWith('.css')) styles.add(source);
      else (name.endsWith('.html') ? pages : scripts).set(name, source);
    }
  }
  const documents = [...pages.values()].filter(html => html.includes('id="toolbox"'));
  if (documents.length !== 1 || ![...scripts.values()].some(js => js.includes("invoke('tool_startup')"))) {
    throw new Error(`Could not identify the linked UI in ${release}`);
  }
  for (const file of ['composer-directory.js', 'composer.js', 'model-manager.js', 'deleted-recovery.js', 'progress.js', 'phone-backup-media.js', 'phone-copies.js', 'android-media-history.js', 'workspace.js', 'review-viewers.js', 'updates.js']) {
    const current = fs.readFileSync(path.join(__dirname,'../frontend',file),'utf8');
    if (![...scripts.values()].includes(current)) throw new Error(`Stale or missing embedded ${file} in ${release}`);
  }
  if (!styles.has(fs.readFileSync(path.join(__dirname, '../frontend/style.css'), 'utf8'))) {
    throw new Error(`Stale or missing embedded style.css in ${release}`);
  }
  const ids = new Set(Array.from(documents[0].matchAll(/\bid="([^" ]+)"/g), match => match[1]));
  for (const [name, source] of scripts) {
    for (const match of source.matchAll(/^el\('([^']+)'\)\.(?:addEventListener\b|on\w+\s*=|replaceChildren\b)/gm)) {
      if (!ids.has(match[1])) throw new Error(`Missing #${match[1]} in HTML linked with ${name} in ${release}`);
    }
  }
  console.log(`${release}: packaged startup scripts resolve their controls`);
}

if (process.argv.length < 3) throw new Error('Pass one or more native Cargo release directories.');
for (const release of process.argv.slice(2)) checkRelease(release);
