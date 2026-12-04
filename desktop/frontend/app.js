'use strict';

const el = id => document.getElementById(id);
const invoke = (name, args = {}) => window.__TAURI__.core.invoke(name, args);
const selections = new Map();
const number = new Intl.NumberFormat();
let busy = false;
let scanReport = null;
let activeFinding = null;
let repairReport = null;

function size(bytes) {
  if (!Number.isFinite(bytes)) return 'Unavailable';
  if (bytes < 1024) return `${number.format(bytes)} B`;
  const unit = Math.min(Math.floor(Math.log(bytes) / Math.log(1024)), 4);
  return `${number.format(Math.round(bytes / 1024 ** unit * 10) / 10)} ${['B', 'KiB', 'MiB', 'GiB', 'TiB'][unit]}`;
}

function words(value) { return typeof value === 'string' ? value.replaceAll('_', ' ') : 'Unavailable'; }
function text(tag, value, className) {
  const node = document.createElement(tag);
  node.textContent = value;
  if (className) node.className = className;
  return node;
}

function status(message, kind = '') {
  el('status').hidden = !message;
  el('status').classList.toggle('error', kind === 'error');
  el('status-text').textContent = message;
  el('spinner').hidden = kind !== 'running';
}

function captureSlot(when) { return `${when}_${el('capture-kind').value}`; }

function controls() {
  for (const button of document.querySelectorAll('button[data-action],.nav-button')) button.disabled = busy;
  el('capture-kind').disabled = busy;
  el('start-scan').disabled ||= !selections.has('image');
  el('start-repair').disabled ||= !selections.has('damaged');
  el('auto-repair').disabled ||= !selections.has('damaged');
  el('start-compare').disabled ||= !selections.has(captureSlot('before')) || !selections.has(captureSlot('after'));
  el('save-finding').disabled ||= activeFinding === null;
  el('save-repaired').disabled ||= repairReport?.status !== 'repair_available';
  el('read-hex').disabled ||= !scanReport;
  window.syncWorkspaceControls?.();
}

async function run(progress, action) {
  if (busy) return;
  busy = true;
  controls();
  status(progress, 'running');
  try {
    const message = await action();
    status(message || '');
  } catch (failure) {
    const message = typeof failure === 'string' ? failure : failure?.message || 'The operation could not be completed.';
    status(message, 'error');
  } finally {
    busy = false;
    controls();
  }
}

function setSelection(slot, selected, label, placeholder) {
  if (selected) selections.set(slot, selected);
  const current = selections.get(slot);
  el(label).textContent = current ? `${current.name}${current.bytes === null ? '' : ` · ${size(current.bytes)}`}` : placeholder;
  document.dispatchEvent(new Event('selection-changed'));
}

function pick(button, slot, label, reset) {
  el(button).addEventListener('click', () => run('Opening file picker…', async () => {
    const key = typeof slot === 'function' ? slot() : slot;
    const chosen = await invoke('pick_source', { slot: key });
    if (!chosen) return;
    setSelection(key, chosen, label, 'Choose a source.');
    reset();
  }));
}

for (const button of document.querySelectorAll('[data-donate-open]')) {
  button.addEventListener('click', () => document.getElementById('donation-dialog').showModal());
}
document.getElementById('donation-about').addEventListener('click', () => {
  document.getElementById('donation-dialog').close();
  showView('settings');
  const title = document.getElementById('about-app-title');
  title.scrollIntoView({block:'start'});
  title.focus({preventScroll:true});
});

function showView(id) {
    for (const view of document.querySelectorAll('.view')) view.hidden = view.id !== id;
    const navView = id.startsWith('service-') ? 'service' : id;
    for (const nav of document.querySelectorAll('[data-view]')) {
      nav.classList.toggle('active', nav.dataset.view === navView);
      if (nav.dataset.view === navView) nav.setAttribute('aria-current', navView === id ? 'page' : 'location');
      else nav.removeAttribute('aria-current');
    }
    if (id !== 'transfer') {
      el('password').value = '';
      el('confirm-password').value = '';
    }
    const heading = el(id)?.querySelector('h1')?.textContent || 'Evidence workspace';
    el('current-location').textContent = heading;
    document.title = 'OmniRecovery — ' + heading;
    window.__TAURI__?.window?.getCurrentWindow()?.setTitle(document.title).catch(() => {});
    document.scrollingElement.scrollTop = 0;
    status('');
    document.dispatchEvent(new CustomEvent('view-changed', {detail: id}));
}

for (const button of document.querySelectorAll('[data-view]')) {
  button.addEventListener('click', () => showView(button.dataset.view));
}

function describe(target, fields) {
  el(target).replaceChildren(...fields.map(([name, value, wide]) => {
    const group = text('div', '', wide ? 'detail wide' : 'detail');
    group.append(text('dt', name), text('dd', value));
    return group;
  }));
}

function metrics(target, fields) {
  el(target).replaceChildren(...fields.map(([name, value]) => {
    const card = text('div', '', 'metric');
    card.append(text('span', name), text('strong', value));
    return card;
  }));
}

function clearFilePlayer(container) {
  for (const media of container.querySelectorAll('video,audio')) {
    media.pause(); media.removeAttribute('src'); media.load();
  }
  container.replaceChildren();
}

function clearPreview() {
  clearFilePlayer(el('finding-playback'));
  activeFinding = null;
  el('finding-image').hidden = true;
  el('finding-image').removeAttribute('src');
  el('preview-message').hidden = false;
  el('preview-message').textContent = 'Select a finding to inspect it.';
  el('finding-hex-detail').hidden = true;
  el('finding-hex-detail').open = false;
  el('finding-detail').replaceChildren();
}

function resetScan() {
  el('scan-progress-review').hidden = true;
  scanReport = null;
  el('carve-result').hidden=true;
  clearPreview();
  el('scan-output').hidden = true;
  el('source-hex-panel').open = false;
  el('source-hex').hidden = true;
  el('source-hex').textContent = '';
}

function readBound(input, fallback) {
  const value = el(input).value.trim();
  if (!value) return fallback;
  if (!/^\d+$/.test(value) || !Number.isSafeInteger(Number(value))) throw Error('Enter a whole byte offset and length.');
  return Number(value);
}

function updateImageMethod(){
  const carve=el('scan-media').value.startsWith('carve-');
  el('carve-info').hidden=!carve;
  el('storage').parentElement.hidden=carve;
  el('scan-range-settings').hidden=carve;
  el('start-scan').textContent=carve?'Choose output and carve':'Scan disk image';
}
el('scan-media').addEventListener('change',()=>{resetScan();updateImageMethod();});
async function scan() {
  resetScan();
  if(el('scan-media').value.startsWith('carve-')){
    const report=await runMediaJob('scan','carve_scan_image',{format:el('scan-media').value.slice(6)});
    if (!report) return '';
    el('carve-result').hidden=false;
    el('carve-result').textContent=report.candidates+' carved candidates · '+report.output;
    return 'PhotoRec finished.';
  }
  scanReport = await runMediaJob('scan','scan_image', {storage: el('storage').value, offset: readBound('offset', 0), length: readBound('length', null), media: el('scan-media').value || null});
  metrics('scan-metrics', [
    ['Validated findings', number.format(scanReport.findings.length)],
    ['Rejected candidates', number.format(scanReport.rejected.length)],
    ['Observed bytes scanned', size(scanReport.observed_bytes_scanned)],
  ]);
  const triage = scanReport.triage;
  el('scan-triage').textContent = [
    `${number.format(triage.decode_verified)} decode-verified`,
    `${number.format(triage.container_verified)} container-verified`,
    ...(triage.needs_more_source ? [`${number.format(triage.needs_more_source)} cut short at a source boundary`] : []),
    ...(triage.validation_limited ? [`${number.format(triage.validation_limited)} exceeded validation limits`] : []),
  ].join(' · ');
  el('scan-output').hidden = false;
  renderFindings();
  const gaps = scanReport.fill_bytes_skipped + scanReport.unspecified_bytes_skipped;
  const coverage = scanReport.observed_ranges_fully_scanned ? 'Scan finished.' : 'Scan reached its validation limit. Coverage is partial.';
  const scope = gaps ? `${coverage} ${size(gaps)} of sparse ranges were skipped.` : coverage;
  return scanReport.logging_warning ? `${scope} ${scanReport.logging_warning}` : scope;
}

function originOf(finding) {
  const partitions = scanReport.partition_map?.partitions || [];
  return partitions.find(partition => finding.offset >= partition.offset && finding.offset + finding.length <= partition.offset + partition.length);
}

function renderFindings() {
  if (!scanReport) return;
  const type = el('type-filter').value;
  const order = el('sort-findings').value;
  const origin = el('origin-filter').value;
  const rows = scanReport.findings.map((finding, index) => ({finding, index})).filter(({finding}) => (!type || finding.media_type === type) && (!origin || (originOf(finding)?.provenance || 'image_unassigned') === origin));
  rows.sort((a, b) => order === 'offset' ? a.finding.offset - b.finding.offset : b.finding[order] - a.finding[order]);
  el('findings').replaceChildren(...rows.map(({finding, index}) => {
    const row = document.createElement('tr');
    const cell = document.createElement('td');
    const button = text('button', finding.media_type.toUpperCase());
    button.dataset.action = '';
    button.disabled = busy;
    button.setAttribute('aria-label', `Preview ${finding.media_type.toUpperCase()} at byte ${finding.offset}`);
    button.addEventListener('click', () => run('Re-verifying finding…', () => preview(index)));
    cell.append(button);
    row.append(cell, text('td', number.format(finding.offset)), text('td', size(finding.length)), text('td', `${finding.confidence} / 4`));
    return row;
  }));
  el('no-findings').hidden = rows.length !== 0;
}

async function preview(index) {
  clearPreview();
  const finding = scanReport.findings[index];
  const media = await invoke('preview_media', {repair: false, index});
  activeFinding = index;
  if (media.url && /^data:(audio|video)\//.test(media.url)) {
    const player=document.createElement(media.url.startsWith('data:audio/')?'audio':'video');
    player.controls=true;
    player.preload='metadata';
    player.onerror=()=>{el('preview-message').hidden=false;el('preview-message').textContent='This system could not play the file. Its verified bytes can still be exported.';};
    el('finding-playback').append(player);
    el('preview-message').hidden=true;
    player.src=media.url;
  } else if (media.url) {
    el('finding-image').src = media.url;
    el('finding-image').hidden = false;
    el('preview-message').hidden = true;
  } else {
    el('preview-message').textContent = `${finding.media_type.toUpperCase()} verified against the source. Playback is unavailable here.`;
  }
  el('finding-hex').textContent = media.hex;
  el('finding-hex-detail').hidden = false;
  describe('finding-detail', [
    ...(finding.width ? [['Dimensions', `${finding.width} × ${finding.height}`]] : [['Size', size(finding.length)]]),
    ['Source offset', number.format(finding.offset)],
    ['Source origin', originOf(finding) ? `${words(originOf(finding).provenance)} · ${originOf(finding).name}` : 'Unassigned image bytes', true],
    ['Validation', words(finding.reason), true], ['SHA-256', finding.sha256, true],
  ]);
  return 'Finding verified against the source.';
}

pick('pick-image', 'image', 'image-name', resetScan);
el('demo-image').addEventListener('click', () => run('Scanning the demo image…', async () => {
  setSelection('image', await invoke('demo_image'), 'image-name', 'Choose an image.');
  el('storage').value = 'memory-card';
  el('scan-media').value = '';
  updateImageMethod();
  el('offset').value = '';
  el('length').value = '';
  el('type-filter').value = '';
  el('origin-filter').value = '';
  await scan();
  if (scanReport.findings.length) await preview(0);
  return `Demo complete. Validated findings: ${scanReport.findings.length}.`;
}));
el('start-scan').addEventListener('click', () => run('Scanning and verifying the image…', scan));
el('type-filter').addEventListener('change', renderFindings);
el('origin-filter').addEventListener('change', renderFindings);
el('sort-findings').addEventListener('change', renderFindings);
el('read-hex').addEventListener('click', () => run('Re-verifying the selected source bytes…', async () => {
  el('source-hex').hidden = true;
  el('source-hex').textContent = await invoke('inspect_bytes', {offset: readBound('hex-offset', 0), length: readBound('hex-length', 64)});
  el('source-hex').hidden = false;
  return 'Source bytes verified.';
}));

for (const [id, kind] of [['save-scan-report','scan'], ['save-compare-report','compare'], ['save-repair-report','repair']]) {
  el(id).addEventListener('click', () => run('Choose where to save the report…', async () => {
    const name = await invoke('save_report', {kind});
    return name ? `Saved ${name}.` : '';
  }));
}

for (const [id, repair] of [['save-finding', false], ['save-repaired', true]]) {
  el(id).addEventListener('click', () => run(repair ? 'Choose where to save the repaired copy…' : 'Choose a destination on a different physical drive…', async () => {
    const name = await runMediaJob(repair ? 'repair' : 'scan', 'save_media', {repair, index: repair ? 0 : activeFinding});
    return name ? `Verified and saved ${name}.` : '';
  }));
}

function resetCompare() { el('compare-output').hidden = true; }
pick('pick-before', () => captureSlot('before'), 'before-name', resetCompare);
pick('pick-after', () => captureSlot('after'), 'after-name', resetCompare);
el('capture-kind').addEventListener('change', () => {
  setSelection(captureSlot('before'), null, 'before-name', 'Choose the earlier capture.');
  setSelection(captureSlot('after'), null, 'after-name', 'Choose the later capture.');
  resetCompare();
  controls();
});
el('start-compare').addEventListener('click', () => run('Verifying both captures…', async () => {
  resetCompare();
  const result = await invoke('compare_sources', {folders: el('capture-kind').value === 'folder'});
  return renderComparison(result);
}));
function renderComparison(result, source = 'Independently acquired sources') {
  const changes = result.paths ? Object.entries(result.paths).map(([name, change]) => [name, change.observation]) : result.changes.map(change => [`${change.media_type.toUpperCase()} · ${change.sha256.slice(0, 16)}…`, change.observation]);
  el('compare-rows').replaceChildren(...changes.slice(0, 250).map(([name, observation]) => {
    const row = document.createElement('tr');
    row.append(text('td', name), text('td', words(observation)));
    return row;
  }));
  el('compare-summary').textContent = `${source} · ${number.format(changes.length)} observations. ${changes.length > 250 ? 'Showing the first 250. The saved report includes all observations.' : ''}`;
  el('compare-output').hidden = false;
  return 'Comparison finished. Capture order is supplied by the operator.';
}

function resetRepair() {
  el('repair-progress-review').hidden = true;
  repairReport = null;
  el('repair-output').hidden = true;
  el('repair-picture').hidden = true;
  el('repair-image').removeAttribute('src');
  el('save-repaired').hidden = true;
}
pick('pick-damaged', 'damaged', 'damaged-name', resetRepair);
async function assessRepair(saveAutomatically) {
  resetRepair();
  repairReport = await invoke('repair_file', {expected: el('original-hash').value.trim() || null});
  describe('repair-detail', [
    ['Format', (repairReport.media_type || repairReport.document_type || 'Unrecognized').toUpperCase()],
    ['Status', words(repairReport.status)], ['Reason', words(repairReport.reason)],
    ['Verification', words(repairReport.result?.verification)], ['Method', words(repairReport.result?.change?.algorithm)],
    ['Source SHA-256', repairReport.source_sha256, true],
  ]);
  el('repair-output').hidden = false;
  if (repairReport.status === 'repair_available') {
    el('save-repaired').hidden = false;
    if (saveAutomatically) {
      const name = await runMediaJob('repair','save_media', {repair: true, index: 0});
      return name ? `Verified and saved ${name}.` : 'Repair available. Choose Save repaired file to finish.';
    }
    if (['jpeg', 'png'].includes(repairReport.media_type)) {
      const media = await invoke('preview_media', {repair: true, index: 0});
      el('repair-image').src = media.url;
      el('repair-picture').hidden = false;
    }
  }
  return 'Repair assessment finished.';
}
el('start-repair').addEventListener('click', () =>
  run('Checking file structure and repair candidates…', () => assessRepair(false)));
el('auto-repair').addEventListener('click', () =>
  run('Looking for a verified repair…', () => assessRepair(true)));
el('original-hash').addEventListener('input', () => { resetRepair(); controls(); });


controls();
invoke('media_saving_available').then(available => {
  el('save-finding').hidden = !available;
  el('save-repaired').hidden = repairReport?.status !== 'repair_available';
}).catch(() => {});
