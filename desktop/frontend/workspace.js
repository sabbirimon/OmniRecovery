'use strict';

const catalogueNames = {
  photo: 'Photos', video: 'Videos', audio: 'Audio', document: 'Documents', log: 'Logs',
  contact: 'Contacts', message: 'SMS & messages', call_history: 'Call history', chat_history: 'Chat exports',
  whatsapp: 'WhatsApp', messenger: 'Messenger', mail: 'Mail', device_info: 'Device info & IMEI files', database: 'Databases',
  account: 'Account exports', browser: 'Browser history & tabs', archive: 'Archives & app packages', other: 'Other files'
};
const sourceNames = {
  folder: 'Folder', file: 'Single file', volume: 'Active mounted volume',
  android_export: 'Android export folder', ios_export: 'iOS export folder'
};
const sourceSlot = () => el('scan-source').value;
const captureSource = () => `capture_${el('capture-source-kind').value}`;
const inTrash = () => el('log-view').value === 'trash';
let catalogueResult = null;
let catalogueItem = null;
let cloneList = null;
let cloneSelection = new Set();
let clonePhones = [];
let clonePhonesLoaded = false;
let pendingCloneSource = null;
let pickedTransferCount = 0;
let deviceList = null;
let snapshots = null;
let chatRecords = null;
let doctorReady = false;
let activeLog = null;
let forensicHelpers = new Map();
let portablePack = null;
const imageEngineDetails = {
  testdisk: ['List partitions', 'Identify partitions in a saved raw image.'],
  photorec: ['Carve files', 'Search the entire image for file signatures recognized by PhotoRec.'],
  bulk_extractor: ['Extract features', 'Find patterns such as email addresses, URLs and media metadata. Results include upstream feature files.'],
  foremost: ['Carve with Foremost', 'Recover candidates using built-in format checks or a custom configuration.'],
  scalpel: ['Carve with Scalpel', 'Recover candidates using header and footer rules. Default rules cover common media.']
};
let evidenceReportKind = null;
let canCopy = false;
let recoveryAction = null;
let mirrorLive = false;
let storageFilter = 'all';
let storageSelection = null;
let storagePhones = [];
let storagePhoneDetails = null;
let servicePhones = [];

const preferenceKey = 'omnirecovery-workspace-settings-v1';
const defaultPreferences = {separate:false, compact:false, refresh:true, interval:5, scope:'shared', usbQuality:'balanced', wifiQuality:'low_bandwidth'};
const qualityValues = ['low_bandwidth','balanced','high_quality'];
function readPreferences() {
  try {
    const value = JSON.parse(localStorage.getItem(preferenceKey)) || {};
    return {
      separate: value.separate === true,
      compact: value.compact === true,
      refresh: typeof value.refresh === 'boolean' ? value.refresh : true,
      interval: [5,10,20].includes(value.interval) ? value.interval : 5,
      scope: ['shared','camera','pictures','movies','music','downloads','documents','device_info'].includes(value.scope) ? value.scope : 'shared',
      usbQuality: qualityValues.includes(value.usbQuality) ? value.usbQuality : 'balanced',
      wifiQuality: qualityValues.includes(value.wifiQuality) ? value.wifiQuality : 'low_bandwidth',
    };
  } catch { return {...defaultPreferences}; }
}
let preferences = readPreferences();
function applyPreferences() {
  document.querySelector('.workspace').classList.toggle('sidebar-compact', preferences.compact);
  const toggle = el('sidebar-toggle');
  toggle.setAttribute('aria-pressed', String(preferences.compact));
  toggle.title = preferences.compact ? 'Expand navigation' : 'Collapse navigation';
  toggle.setAttribute('aria-label', toggle.title);
  toggle.replaceChildren(menuIcon(preferences.compact ? 'right' : 'left'));
  el('settings-windows').checked = preferences.separate;
  el('settings-sidebar').checked = preferences.compact;
  el('settings-refresh').checked = preferences.refresh;
  el('settings-interval').value = String(preferences.interval);
  el('settings-interval').disabled = !preferences.refresh;
  el('settings-scope').value = preferences.scope;
  el('settings-usb-quality').value = preferences.usbQuality;
  el('settings-wifi-quality').value = preferences.wifiQuality;
}
function updatePreferences(next) {
  const previous = preferences;
  preferences = next;
  if (next.scope !== previous.scope && !busy) { el('acquisition-scope').value = next.scope; syncBackupOptions(); }
  const quality = el('mirror-transport').value === 'android_wireless' ? 'wifiQuality' : 'usbQuality';
  if (next[quality] !== previous[quality] && !busy && !mirrorLive) el('mirror-profile').value = next[quality];
  applyPreferences();
}
function savePreferences(update) {
  updatePreferences({...preferences, ...update});
  try { localStorage.setItem(preferenceKey, JSON.stringify(preferences)); } catch {}
}
el('sidebar-toggle').addEventListener('click', () => savePreferences({compact:!preferences.compact}));
for (const [id, key] of [['settings-windows','separate'],['settings-sidebar','compact'],['settings-refresh','refresh']]) {
  el(id).addEventListener('change', () => savePreferences({[key]:el(id).checked}));
}
for (const [id, key] of [['settings-interval','interval'],['settings-scope','scope'],['settings-usb-quality','usbQuality'],['settings-wifi-quality','wifiQuality']]) {
  el(id).addEventListener('change', () => savePreferences({[key]:key === 'interval' ? Number(el(id).value) : el(id).value}));
}
el('reset-settings').addEventListener('click', () => savePreferences(defaultPreferences));
el('ask-local-ai').addEventListener('click', () => run('Asking the installed local model…', async () => {
  el('ai-advice').hidden = true;
  const result = await invoke('local_ai_advice', {source:el('ai-source').value, model:el('ai-model').value.trim()});
  el('ai-advice').textContent = result.advice;
  el('ai-advice').hidden = false;
  return '';
}));
window.addEventListener('storage', event => {
  if (event.key === preferenceKey) updatePreferences(readPreferences());
});
for (const button of document.querySelectorAll('.nav-button')) {
  const label = button.querySelector('.nav-label')?.textContent;
  if (label) { button.title = label; button.setAttribute('aria-label', label); }
}
applyPreferences();
el('acquisition-scope').value = preferences.scope;
el('mirror-profile').value = preferences.usbQuality;

window.syncWorkspaceControls = () => {
  el('start-catalogue').disabled ||= !selections.has(sourceSlot());
  el('read-records').disabled ||= !selections.has('artifact');
  el('decrypt-chat').disabled ||= !selections.has('chat_backup') || !selections.has('chat_key');
  el('save-records').disabled ||= !chatRecords;
  el('save-doctor').disabled ||= !doctorReady;
  el('save-firmware-plan').disabled ||= !selections.has('firmware');
  el('service-read-specs').disabled ||= !el('service-android-device').value;
  for (const id of ['service-capture','service-browse','service-trash','service-deleted','service-agent','service-terminal']) {
    el(id).disabled ||= !el('service-android-device').value;
  }
  el('service-group-scan').disabled ||= !servicePhones.length;
  el('doctor-scan-phone').disabled ||= !el('doctor-phone').value;
  el('doctor-group-scan').disabled ||= !doctorPhones.length;
  el('doctor-phone').disabled = busy;
  el('service-android-device').disabled = busy;
  el('service-android-transport').disabled = busy;
  el('record-kind').disabled = busy;
  el('recover-catalogue-item').disabled ||= !catalogueItem;
  el('capture-before').disabled ||= !selections.has(captureSource());
  el('capture-after').disabled ||= !selections.has(captureSource());
  el('clone-image').disabled ||= !selections.has('capture_image');
  el('start-acquisition').disabled ||= !el('acquisition-device').value ||
    (el('acquisition-scope').value === 'selected_folders' && !el('capture-folder-options').querySelector('input:checked') &&
      el('acquisition-transport').value.startsWith('android'));
  el('capture-folders').disabled = busy;
  el('forensic-phone-clone').disabled = busy || !el('acquisition-device').value;
  el('start-mirror').disabled ||= mirrorLive || !el('mirror-device').value;
  el('stop-mirror').disabled ||= !mirrorLive;
  for (const id of ['mirror-transport', 'mirror-device', 'mirror-video', 'mirror-audio', 'mirror-profile']) el(id).disabled = busy || mirrorLive;
  el('change-ios-recovery').disabled ||= !el('service-ios-device').value || !recoveryAction;
  el('service-capture-ios').disabled ||= !el('service-ios-device').value || recoveryAction !== 'enter';
  el('compare-saved-captures').disabled ||= !snapshots?.before || !snapshots?.after;
  el('review-transfer-files').disabled ||= !selections.has('transfer');
  const sourcePhone = clonePhone('transfer-source');
  const targetPhone = clonePhone('transfer-target');
  const exportSource = el('transfer-source').value === 'export';
  const sourceReady = exportSource
    ? selections.has('transfer') && (cloneList === null || cloneSelection.size > 0)
    : el('transfer-source').value === 'files' ? pickedTransferCount > 0 : sourcePhone && chosenCloneFolders().length > 0;
  const targetReady = el('transfer-target').value === 'computer' || targetPhone;
  el('phone-files-details').disabled ||= !readyPhone(currentPhone() || {});
  const matches = browseRowCount;
  el('phone-live-prev').disabled ||= browsePage === 0;
  el('phone-live-next').disabled ||= matches <= (browsePage + 1) * phonePageSize;
  el('phone-live-query').disabled = busy;
  el('start-transfer').disabled ||= !sourceReady || !targetReady || Boolean(sourcePhone && sourcePhone === targetPhone);
  el('flip-transfer').disabled ||= !sourcePhone || !targetPhone || sourcePhone === targetPhone;
  for (const id of ['transfer-source', 'transfer-target', 'transfer-folders']) el(id).disabled = busy;
  el('verify-evidence').disabled ||= !selections.has('evidence');
  el('run-memory').disabled ||= !selections.has('evidence');
  el('run-keyword').disabled ||= !selections.has('evidence') || !el('keyword-text').value;
  el('scan-evidence').disabled ||= !selections.has('evidence');
  el('clone-evidence').disabled ||= !selections.has('evidence');
  for (const button of ['list-fat','run-timeline']) el(button).disabled ||= !selections.has('evidence');
  el('save-fat').disabled ||= !el('fat-entry').value;
  el('run-tsk').disabled ||= !selections.has('evidence');
  el('run-fqlite').disabled ||= !selections.has('fqlite_report');
  el('recover-tsk').disabled ||= !el('tsk-recovery-entry').value;
  syncImageEngine();
  syncPortablePack();
  el('autopsy-copy').disabled ||= !selections.has('evidence');
  el('run-mobile-suite').disabled ||= !selections.has('leapp_export');
  el('run-image-suite').disabled ||= !selections.has('evidence') || !el('image-suite-panel').querySelector('input:checked');
  el('run-leapp').disabled ||= !['leapp_export', 'leapp_checkout', 'leapp_python'].every(slot => selections.has(slot));
  el('scan-sample').disabled ||= !selections.has('security');
  el('scan-security-log').disabled ||= !selections.has('security');
  el('make-sanitize-plan').disabled ||= !el('sanitize-disk').value;
  el('save-phone-wipe-plan').disabled ||= !el('sanitize-phone').value;
  el('export-log').disabled ||= !activeLog;
  el('move-log').disabled ||= !activeLog;
  for (const id of ['scan-source', 'capture-source-kind', 'log-view', 'sanitize-disk', 'sanitize-goal', 'sanitize-phone', 'acquisition-transport', 'acquisition-device', 'acquisition-scope', 'service-ios-device']) el(id).disabled = busy;
  if (phoneBinding) {
    el('acquisition-transport').disabled = true;
    el('acquisition-device').disabled = true;
    el('mirror-transport').disabled = true;
  }
};

function resetCatalogue() {
  catalogueResult = null;
  catalogueItem = null;
  el('catalogue-output').hidden = true;
  el('catalogue-preview').hidden = true;
  el('catalogue-image').removeAttribute('src');
}

function scanSourceChanged() {
  const slot = sourceSlot();
  el('image-scan').hidden = slot !== 'image';
  el('catalogue-scan').hidden = ['image','phone'].includes(slot);
  el('scan-phones').hidden = slot !== 'phone';
  if (!['image','phone'].includes(slot)) {
    setSelection(slot, null, 'catalogue-source-name', slot === 'volume' ? 'Choose a mounted volume from Devices & storage.' : `Choose ${slot === 'file' ? 'a' : 'an existing'} ${sourceNames[slot].toLowerCase()}.`);
    el('pick-catalogue-source').textContent = slot === 'volume' ? 'Open Devices & storage' : slot === 'file' ? 'Choose file' : 'Choose folder';
    el('catalogue-source-note').textContent = slot.endsWith('_export')
      ? 'Import files from a readable export already on this computer. Categories use exported filenames.'
      : 'Lists currently accessible files. Classifications use names and extensions.';
  }
  resetCatalogue();
  renderScanTarget();
  controls();
}

for (const tile of document.querySelectorAll('[data-jump]')) {
  const separate = Boolean(tile.closest('#toolbox') && tile.classList.contains('tool-tile'));
  if (separate) tile.title = 'Open tool';
  const navigate = () => {
    if (tile.dataset.scanSource) {
      el('scan-source').value = tile.dataset.scanSource;
      scanSourceChanged();
    }
    showView(tile.dataset.jump);
  };
  tile.addEventListener('click', async () => {
    if (busy) return;
    if (separate && preferences.separate && !selectedPhone && !phoneBinding) {
      try {
        if (await invoke('open_tool_window', {view:tile.dataset.jump, scanSource:tile.dataset.scanSource || null})) return;
      } catch (error) { status(String(error), 'error'); return; }
    }
    navigate();
  });
}
el('scan-source').addEventListener('change', scanSourceChanged);

for (const [key, name] of Object.entries(catalogueNames)) {
  const label = text('label', '', 'category-option');
  const checkbox = document.createElement('input');
  checkbox.type = 'checkbox';
  checkbox.value = key;
  checkbox.checked = true;
  label.append(checkbox, text('span', name));
  el('catalogue-categories').append(label);
}

el('pick-catalogue-source').addEventListener('click', () => {
  const slot = sourceSlot();
  if (slot === 'volume') return showView('devices');
  run('Opening source picker…', async () => {
    const chosen = await invoke('pick_source', {slot});
    if (chosen) {
      setSelection(slot, chosen, 'catalogue-source-name', 'Choose a source.');
      resetCatalogue();
    }
  });
});

el('start-catalogue').addEventListener('click', () => run('Cataloguing selected file types…', async () => {
  const categories = [...el('catalogue-categories').querySelectorAll('input:checked')].map(box => box.value);
  if (!categories.length) throw Error('Select at least one file type.');
  resetCatalogue();
  const slot = sourceSlot();
  const result = await invoke('scan_catalogue', {slot, categories, query: el('catalogue-query').value.trim()});
  catalogueResult = {slot, result};
  el('catalogue-summary').textContent = `${number.format(result.entries.length)} matches · ${words(result.source_kind)} · ${number.format(result.skipped)} skipped${result.limit_reached ? ' · scan limit reached' : ''}${result.entries.length > 400 ? ' · showing first 400' : ''}`;
  el('catalogue-rows').replaceChildren(...result.entries.slice(0, 400).map((entry, index) => {
    const row = document.createElement('tr');
    const name = document.createElement('td');
    const button = text('button', entry.path);
    button.dataset.action = '';
    button.title = entry.path;
    button.addEventListener('click', () => inspectEntry(index));
    name.append(button);
    row.append(name, text('td', catalogueNames[entry.category]), text('td', size(entry.length)));
    return row;
  }));
  el('catalogue-output').hidden = false;
  return result.logging_warning || 'File catalogue finished.';
}));

function inspectEntry(index) {
  const job = catalogueResult;
  if (!job) return;
  run('Hashing the selected file…', async () => {
    catalogueItem = null;
    el('catalogue-preview').hidden = true;
    const item = await invoke('inspect_catalogue_entry', {slot: job.slot, index});
    catalogueItem = {slot: job.slot, index};
    el('catalogue-item-title').textContent = job.result.entries[index].path;
    describe('catalogue-item-detail', [['Source origin', words(job.result.source_kind)], ['Bytes', size(item.bytes)], ['SHA-256', item.sha256, true]]);
    el('catalogue-picture').hidden = !item.preview;
    if (item.preview) el('catalogue-image').src = item.preview;
    else el('catalogue-image').removeAttribute('src');
    el('recover-catalogue-item').hidden = !canCopy;
    el('catalogue-preview').hidden = false;
    return 'Selected file verified.';
  });
}

el('recover-catalogue-item').addEventListener('click', () => run('Choose a destination on a different physical drive…', async () => {
  const result = await invoke('copy_catalogue_entry', catalogueItem);
  return result ? `Saved ${result.name}. Verified SHA-256 ${result.sha256}.` : '';
}));

async function updateDevices() {
  const [inventory, phones] = await Promise.allSettled([invoke('discover_devices'), invoke('discover_phones')]);
  if (inventory.status === 'rejected') throw inventory.reason;
  deviceList = inventory.value;
  storagePhones = phones.status === 'fulfilled' ? phones.value.phones.map(presentPhone) : [];
  storagePhoneDetails = null;
  const disks = deviceList.disks;
  const storageNote = el('storage-inventory-note');
  storageNote.textContent = deviceList.storage_error || '';
  storageNote.hidden = !deviceList.storage_error;
  const counts = [
    ['▤', 'Physical drives', disks.filter(disk => disk.physical).length],
    ['▥', 'Mounted volumes', disks.flatMap(disk => disk.volumes).filter(volume => volume.mount).length],
    ['▯', 'Connected phones', storagePhones.length],
    ['⌁', 'USB devices', deviceList.usb_error ? null : deviceList.usb.length],
  ];
  el('device-metrics').replaceChildren(...counts.map(([symbol, label, count]) => {
    const metric = text('div', '', 'storage-stat');
    metric.append(storageIcon(symbol), text('span', label), text('strong', count == null ? 'Unavailable' : number.format(count)));
    return metric;
  }));
  el('usb-list').replaceChildren(...deviceList.usb.map(device => {
    const row = text('div', '', 'device-row');
    row.append(text('strong', device.name), text('span', `${device.platform} · ${device.vendor}`, 'muted'));
    return row;
  }));
  if (deviceList.usb_error) el('usb-list').append(text('p', deviceList.usb_error, 'muted'));
  if (storageSelection?.kind === 'phone' && !storagePhones.some(phone => phoneKey(phone) === storageSelection.id)) storageSelection = null;
  const list = el('sanitize-disk');
  const selected = list.value;
  list.replaceChildren(new Option('Choose a drive', ''), ...disks.filter(disk => disk.physical && !disk.internal).map(disk => new Option(`${disk.name} · ${disk.id} · ${size(disk.size)}`, disk.id)));
  list.value = [...list.options].some(option => option.value === selected) ? selected : '';
  if (list.value !== selected) el('sanitize-output').hidden = true;
  const external = disks.filter(disk => disk.physical && !disk.internal);
  el('sanitize-disk-state').textContent = external.length ? `${number.format(external.length)} external physical ${external.length === 1 ? 'drive' : 'drives'} detected.` : 'No external physical drive detected. Connect a USB drive or memory card to continue.';
  const excluded = disks.filter(disk => !disk.physical || disk.internal);
  el('sanitize-exclusions').replaceChildren(...excluded.map(disk => text('p', `${disk.name} · ${disk.physical ? 'Internal drive' : 'Image or virtual volume'}`, 'muted')));
  if (!excluded.length) el('sanitize-exclusions').append(text('p', 'No other storage reported.', 'muted'));
  const eligiblePhones = storagePhones.filter(phone => phone.transport === 'android' && readyPhone(phone));
  const phoneList = el('sanitize-phone');
  const previous = phoneList.value;
  phoneList.replaceChildren(new Option('Choose an authorized phone', ''), ...eligiblePhones.map(phone => new Option(phone.name, phone.target)));
  if (eligiblePhones.some(phone => phone.target === previous)) phoneList.value = previous;
  el('sanitize-phone-state').textContent = eligiblePhones.length ? `${number.format(eligiblePhones.length)} authorized USB ${eligiblePhones.length === 1 ? 'phone' : 'phones'} detected.` : 'Connect an unlocked Android phone and approve USB debugging to create a device-bound plan.';
  renderStorage();
}

function storageIcon(symbol) {
  const icon = text('span', symbol, 'storage-icon');
  icon.setAttribute('aria-hidden', 'true');
  return icon;
}
function diskGroup(disk) { return disk.physical ? (disk.internal ? 'internal' : 'external') : 'virtual'; }
function diskSymbol(disk) { return disk.physical ? (disk.solid_state ? '▦' : '▤') : '◈'; }
function diskType(disk) {
  if (!disk.physical) return disk.bus === 'Disk Image' ? 'Disk image' : 'Virtual storage';
  return `${disk.internal ? 'Internal' : 'External'} ${disk.solid_state === true ? 'SSD' : disk.solid_state === false ? 'HDD' : 'drive'}`;
}
function selectionButton(title, subtitle, symbol, selected, action) {
  const button = text('button', '', 'storage-row');
  button.dataset.action = '';
  button.setAttribute('aria-pressed', String(selected));
  const labels = text('span', '', 'storage-row-labels');
  labels.append(text('strong', title), text('small', subtitle));
  button.append(storageIcon(symbol), labels, text('span', '›', 'storage-chevron'));
  button.addEventListener('click', action);
  return button;
}
function selectStorage(kind, id, volume = null) {
  storageSelection = {kind, id, volume};
  storagePhoneDetails = null;
  renderStorage();
  controls();
}

function renderStorage() {
  const visible = (deviceList?.disks || []).filter(disk => storageFilter === 'all' || diskGroup(disk) === storageFilter);
  const selectedDisk = visible.find(disk => storageSelection?.kind === 'disk' && storageSelection.id === disk.id);
  if (!selectedDisk && storageSelection?.kind !== 'phone') {
    const first = visible.find(disk => disk.volumes.some(volume => volume.capacity_scope === 'APFS shared container')) || visible[0];
    storageSelection = first ? {kind:'disk', id:first.id, volume:null} : null;
  }
  el('disk-list').replaceChildren(...visible.map(disk => {
    const group = text('div', '', 'storage-drive-group');
    const current = storageSelection?.kind === 'disk' && storageSelection.id === disk.id;
    group.append(selectionButton(disk.name, [diskType(disk), disk.bus, size(disk.size)].filter(Boolean).join(' · '), diskSymbol(disk), current && !storageSelection.volume, () => selectStorage('disk', disk.id)));
    if (current && disk.volumes.length) {
      const volumes = text('div', '', 'storage-volumes');
      for (const volume of disk.volumes) {
        volumes.append(selectionButton(volume.name, [volume.format?.toUpperCase(), volume.mount ? 'Mounted' : 'Unmounted'].filter(Boolean).join(' · '), '▥', storageSelection.volume === volume.id, () => selectStorage('disk', disk.id, volume.id)));
      }
      group.append(volumes);
    }
    return group;
  }));
  if (!visible.length) el('disk-list').append(text('p', 'No storage in this category.', 'muted'));
  el('storage-phone-list').replaceChildren(...storagePhones.map(phone => {
    const key = phoneKey(phone);
    return selectionButton(phone.name, phoneStatus(phone), '▯', storageSelection?.kind === 'phone' && storageSelection.id === key, () => selectStorage('phone', key));
  }));
  if (!storagePhones.length) el('storage-phone-list').append(text('p', 'No connected phone detected.', 'muted'));
  for (const button of el('storage-filters').querySelectorAll('button')) button.setAttribute('aria-pressed', String(button.dataset.storageFilter === storageFilter));
  renderStorageDetails();
}

function showCapacity(total, free, scope) {
  const valid = Number.isFinite(total) && Number.isFinite(free) && total > 0 && free >= 0 && free <= total;
  el('storage-chart').hidden = !valid;
  if (!valid) return;
  const used = total - free;
  el('capacity-total').textContent = size(total);
  el('capacity-scope').textContent = scope;
  el('capacity-used').textContent = `${size(used)} used or reserved`;
  el('capacity-free').textContent = `${size(free)} available`;
  const ring = el('capacity-ring');
  ring.setAttribute('aria-label', `${size(total)} capacity, ${size(used)} used or reserved, ${size(free)} available`);
  const ctx = ring.getContext('2d');
  if (!ctx) return;
  ctx.clearRect(0, 0, 200, 200);
  ctx.lineWidth = 17;
  ctx.strokeStyle = '#dceaf9';
  ctx.beginPath();
  ctx.arc(100, 100, 79, 0, 2 * Math.PI);
  ctx.stroke();
  if (used > 0) {
    ctx.strokeStyle = '#2775df';
    ctx.beginPath();
    ctx.arc(100, 100, 79, -Math.PI / 2, -Math.PI / 2 + 2 * Math.PI * used / total);
    ctx.stroke();
  }
}
function storageAction(label, action) {
  const button = text('button', label);
  button.dataset.action = '';
  button.addEventListener('click', action);
  el('storage-detail-actions').append(button);
}
function scanStorageVolume(volume) {
  run('Rechecking the selected volume…', async () => {
    setSelection('volume', await invoke('choose_volume', {id: volume.id}), 'catalogue-source-name', 'Choose a volume.');
    el('scan-source').value = 'volume';
    scanSourceChanged();
    showView('scan');
    return 'Volume selected. Choose file types and start the scan.';
  });
}
function renderStorageDetails() {
  el('storage-detail-actions').replaceChildren();
  showCapacity(null, null);
  const phone = storageSelection?.kind === 'phone' && storagePhones.find(item => phoneKey(item) === storageSelection.id);
  const disk = storageSelection?.kind === 'disk' && deviceList.disks.find(item => item.id === storageSelection.id);
  let fields = [];
  if (phone) {
    el('storage-detail-icon').textContent = '▯';
    el('storage-detail-title').textContent = phone.name;
    el('storage-detail-subtitle').textContent = phoneStatus(phone);
    fields = [['Platform', phone.transport.startsWith('android') ? 'Android' : 'iOS']];
    if (storagePhoneDetails) {
      const {properties, battery_percent: battery, display, shared_storage: storage} = storagePhoneDetails;
      fields.push(['Model', properties.model], ['System', properties.android_version && `Android ${properties.android_version}`], ['CPU architecture', properties.cpu_abi], ['Build', properties.build], ['Security patch', properties.security_patch], ['Battery', battery == null ? null : `${battery}%`], ['Display', display]);
      if (storage) showCapacity(storage.capacity, storage.available, 'Android shared storage');
    }
    if (phone.transport.startsWith('android') && readyPhone(phone)) {
      storageAction(storagePhoneDetails ? 'Refresh specs' : 'Read phone specs', () => run('Reading device specifications…', async () => {
        storagePhoneDetails = await invoke('android_details', {id: phone.target, transport: phone.transport});
        renderStorageDetails();
      }));
      storageAction('Screen mirror', () => openMirrorTool(phone.transport, phone.target));
    }
    storageAction('Combined media scan…', () => openDeletedRecovery({phone, method:'combined'}));
    storageAction('Recover permanently deleted files…', () => openDeletedRecovery({phone}));
  } else if (disk) {
    const volume = disk.volumes.find(item => item.id === storageSelection.volume);
    const meter = volume || disk.volumes.find(item => item.capacity_scope === 'APFS shared container') || disk.volumes.find(item => item.free != null);
    el('storage-detail-icon').textContent = volume ? '▥' : diskSymbol(disk);
    el('storage-detail-title').textContent = volume?.name || disk.name;
    el('storage-detail-subtitle').textContent = volume ? (volume.format?.toUpperCase() || 'Volume') : diskType(disk);
    if (meter) showCapacity(meter.size, meter.free, meter.capacity_scope || meter.name);
    fields = [['Identifier', volume?.id || disk.id], ['Interface', disk.bus], ['Drive size', disk.size == null ? null : size(disk.size)], ['Partition map', disk.partition_map && words(disk.partition_map)], ['Block size', disk.block_size == null ? null : size(disk.block_size)], ['Volumes', number.format(disk.volumes.length)]];
    storageAction('Combined media scan…', () => openDeletedRecovery({storage: volume?.name || disk.name, method:'combined'}));
    storageAction('Recover permanently deleted files…', () => openDeletedRecovery({storage: volume?.name || disk.name}));
    if (volume) {
      fields.push(['Mount', volume.mount || 'Unmounted', true], ['Access', volume.writable == null ? null : volume.writable ? 'Writable' : 'Read-only']);
      if (volume.selectable) storageAction('Scan files', () => scanStorageVolume(volume));
    }
  } else {
    el('storage-detail-title').textContent = 'Selected device';
    el('storage-detail-subtitle').textContent = 'Select a drive, volume, or phone.';
  }
  describe('storage-specs', fields.filter(([, value]) => value != null));
}
for (const button of el('storage-filters').querySelectorAll('button')) {
  button.addEventListener('click', () => {
    storageFilter = button.dataset.storageFilter;
    if (deviceList) renderStorage();
    controls();
  });
}
for (const id of ['refresh-devices', 'refresh-sanitize']) el(id).addEventListener('click', () => run('Reading connected devices…', updateDevices));

let setupRequested = false;
let liveSession = null;
let phoneMode = 'usb';
let usbPhones = [];
let wirelessPhones = [];
let selectedPhone = null;
let phoneChooserOpen = false;
let phoneBinding = null;
let boundInventoryLoaded = false;
let phonesLoaded = false;
let phoneRefreshInFlight = false;
let lastUsbRefresh = 0;

const livePhoneCategories = [
  ['Photos', 'photos'], ['Videos', 'videos'], ['Music', 'music'],
  ['Documents', 'documents'], ['Downloads', 'downloads'], ['Trash candidates', 'trash'], ['Hidden files', 'hidden'], ['Encrypted candidates','encrypted'], ['Thumbnail caches','thumbnails'], ['Recovery candidates','cache_remnants'], ['Files', 'files'],
];
let currentBrowse = null;
let browsePage = 0;
let browseRowCount = 0;
let fileCategory = 'files';
let fileFolder = '';
let fileBrowserConnection = null;
let browserPhone = null;
let phonePanelKey = null;
let phoneSpecsRequest = null;
let dialogPhone = null;
const phonePageSize = 80;

function clearPhoneResults() {
  currentBrowse = null;
  browsePage = 0;
  browseRowCount = 0;
  fileFolder = '';
  el('phone-live-query').value = '';
  el('phone-live-count').textContent = '';
  el('phone-files-location').replaceChildren();
  el('phone-live-rows').replaceChildren();
}

function renderPhoneResults() {
  if (!currentBrowse) return;
  const query = el('phone-live-query').value.trim().toLowerCase();
  const tree = fileCategory === 'files';
  const prefix = fileFolder ? fileFolder + '/' : '';
  const showHidden = el('show-hidden').checked || ['trash','hidden','encrypted','thumbnails','cache_remnants'].includes(fileCategory);
  const visible = path => showHidden || !path.split('/').some(part => part.startsWith('.'));
  const folders = (currentBrowse.folders || []).filter(path => visible(path) && path.toLowerCase().includes(query));
  const period=el('phone-date').value;
  const now=Math.floor(Date.now()/1000);
  const inPeriod=entry=>fileCategory!=='trash'||period==='all'||(period==='unknown'?entry.deleted_at==null:entry.deleted_at!=null && entry.deleted_at<=now && entry.deleted_at>=now-Number(period)*86400);
  const rows = currentBrowse.entries.map((entry,index) => ({entry,index,name: tree ? entry.path.slice(prefix.length) : entry.path}))
    .filter(({entry}) => inPeriod(entry) && visible(entry.path) && entry.path.toLowerCase().includes(query));
  const folderTree = window.jQuery('#phone-folder-view');
  if (folderTree.jstree(true)) folderTree.jstree('destroy');
  if (tree && folders.length) {
    folderTree.off('activate_node.jstree.omnirecovery').on('activate_node.jstree.omnirecovery', (_event, data) => {
      if (!busy) openSharedFolder(data.node.original.path);
    });
    folderTree.jstree({core:{force_text:true, multiple:false, themes:{dots:false}, data:folders.map(path => ({text:path.slice(prefix.length), path}))}});
  }
  el('phone-folder-view').hidden = !tree || !folders.length;
  const partial = currentBrowse.partial ? ' Some paths were inaccessible or the listing reached its limit.' : '';
  const examined = number.format(currentBrowse.examined ?? currentBrowse.entries.length);
  el('phone-coverage').textContent = tree ? 'Current folder · ' + el('browse-volume').selectedOptions[0].textContent + '.' + partial :
    examined + ' accessible files examined on '+el('browse-volume').selectedOptions[0].textContent+' · ' + number.format(currentBrowse.entries.length) + ' matches.' + partial;
  if(!tree)el('phone-coverage').textContent+=' '+(el('phone-depth').value==='quick'?'Light scan · four directory levels.':'Deep scan · all readable subfolders.');
  if(fileCategory==='trash')el('phone-coverage').textContent+=' '+currentBrowse.entries.filter(e=>e.deleted_at==null).length+' with unknown deletion time.';
  if(currentBrowse.media_store) {
    const provider=currentBrowse.media_store;
    el('phone-coverage').textContent+=' Android MediaStore · '+(provider.queried?provider.records+' flagged records.':'query unavailable on this device.')+(provider.without_readable_path?' '+provider.without_readable_path+' have no shared file path.':'');
  }
  const empty = el('phone-empty');
  empty.hidden = Boolean(rows.length || folders.length);
  empty.textContent = fileCategory==='trash' && period!=='all' && currentBrowse.entries.length ? 'No matches in the selected deletion-time range.' : query ? 'No matches for this search.' : fileCategory === 'trash'
    ? 'No accessible files matched a trash filename or recycle-bin folder. Gallery and cloud bins can be private. Open the Gallery recycle bin on the phone to check it.'
    : fileCategory === 'hidden' ? 'No dot-prefixed files or files inside hidden folders were found.' : 'No items visible with these settings.';
  browseRowCount = rows.length;
  const pages = Math.max(1, Math.ceil(rows.length / phonePageSize));
  browsePage = Math.min(browsePage, pages - 1);
  const parts = fileFolder ? fileFolder.split('/') : [];
  el('phone-files-location').replaceChildren(...(tree ? ['Shared storage', ...parts].map((label, index) => {
    const button = text('button', label);
    button.dataset.action = '';
    if (index === parts.length) button.setAttribute('aria-current', 'location');
    button.addEventListener('click', () => openSharedFolder(parts.slice(0, index).join('/')));
    return button;
  }) : []));
  const folderCount = tree ? number.format(folders.length) + ' folders · ' : '';
  el('phone-live-count').textContent = folderCount + number.format(rows.length) + ' files · Page ' + (browsePage+1) + ' of ' + pages;
  el('phone-live-rows').replaceChildren(...rows.slice(browsePage * phonePageSize, (browsePage + 1) * phonePageSize).map(({entry, index, name}) => {
    const row = text('tr', '');
    const actions = text('td', '');
    const save = text('button', 'Save copy');
    save.dataset.action = '';
    save.setAttribute('aria-label', `Save ${entry.path}`);
    save.addEventListener('click', () => run('Saving and verifying the selected phone file…', async () => {
      const report = await invoke('save_phone_file', {index});
      return report ? `Saved ${size(report.length)} · Verified SHA-256 ${report.sha256}` : '';
    }));
    const preview = text('button', 'Preview');
    preview.dataset.action = '';
    preview.setAttribute('aria-label', 'Preview '+entry.path);
    preview.onclick = () => run('Reading selected phone file…', async () => {
      const data = await invoke('preview_phone_file', {index});
      showPhonePreview(entry.path, data);
    });
    actions.append(preview);
    actions.append(save);
    const label = text('td', name);
    if(entry.media_store_id!=null)label.append(text('small',' · MediaStore #'+entry.media_store_id));
    label.title = entry.path;
    row.append(label, text('td', catalogueNames[entry.category] || 'Other'));
    if(fileCategory==='trash')row.append(text('td',entry.deleted_at!=null?'Deleted '+new Date(entry.deleted_at*1000).toLocaleString():entry.expires_at!=null?'Expiry '+new Date(entry.expires_at*1000).toLocaleString()+' · deletion unknown':'Deletion time unknown'));
    row.append(actions);
    return row;
  }));
  controls();
}

function showPhonePreview(path, data) {
  const content=el('phone-preview-content'), note=el('phone-preview-note');
  const mediaTags={image:'img',video:'video',audio:'audio'};
  const view=document.createElement(mediaTags[data.kind] || 'pre');
  note.textContent=size(data.bytes)+(data.kind==='hex'?' · Binary preview':'')+(data.truncated?' · Showing the beginning of the file':'');
  el('photo-preview-name').textContent=path.split('/').pop();
  if(data.kind==='gallery'){
    const figures=document.createElement('div');
    for(const url of data.images){const img=document.createElement('img');img.alt='Cached preview';img.src=url;figures.append(img);}
    note.textContent='Showing '+data.images.length+' of '+data.count+' cached previews.';
    content.replaceChildren(figures);
    el('photo-dialog').showModal();
    return;
  }
  if(data.url){
    if(data.kind==='image') view.alt='Selected image';
    else {view.controls=true; view.preload='metadata';}
    view.onerror=()=>{note.textContent='This system could not display the file. You can still save a copy.';};
    view.src=data.url;
  }else view.textContent=data.text;
  content.replaceChildren(view);
  el('photo-dialog').showModal();
}
el('photo-dialog').addEventListener('close', () => clearFilePlayer(el('phone-preview-content')));

function openSharedFolder(path) {
  loadPhoneFiles('files', path);
}
el('show-hidden').addEventListener('change', () => {browsePage=0;renderPhoneResults();});

function openPhoneFiles(phone, category) {
  if (busy || !readyPhone(phone) || !matchesPhoneBinding(phone)) return;
  const changed = browserPhone?.id !== phone.target || browserPhone.transport !== phone.transport;
  browserPhone = {transport:phone.transport, id:phone.target};
  phoneMode = phone.transport === 'android_wireless' ? 'wireless' : 'usb';
  selectedPhone = indexDetectedPhone(phone);
  if (changed) {
    fileBrowserConnection = null;
    el('browse-volume').replaceChildren(new Option('Internal shared storage', 'internal'));
    el('phone-live-query').value = '';
  }
  showView('phone-files');
  loadPhoneFiles(category);
}

function loadPhoneFiles(category, folder = '', refreshConnection = false) {
  fileCategory = category;
  el('phone-cache-recovery').hidden=category!=='cache_remnants';
  el('phone-cache-status').textContent='';
  run('Reading shared files…', async () => {
    clearPhoneResults();
    el('phone-folder-view').hidden = true;
    el('phone-empty').hidden = true;
    el('hidden-switch').hidden = ['trash','hidden','encrypted','thumbnails','cache_remnants'].includes(category);
    el('phone-coverage').textContent = category === 'files' ? 'Reading folder…' : 'Scanning shared storage…';
    el('phone-depth-row').hidden=category==='files';
    el('phone-date-row').hidden=category!=='trash';
    el('trash-time-heading').hidden=category!=='trash';
    for (const button of el('phone-files-categories').children) {
      button.setAttribute('aria-pressed', String(button.dataset.category === category));
    }
    try {
      if (!fileBrowserConnection || refreshConnection) {
        fileBrowserConnection = null;
        await loadPhones();
        const bound = browserPhone || phoneBinding;
        const detected = [...usbPhones, ...wirelessPhones].find(p => p.transport === bound?.transport && p.target === bound?.id);
        if (detected && readyPhone(detected)) {
          const volumes = await invoke('phone_volumes', {transport: detected.transport, id: detected.target});
          fileBrowserConnection = {phone: detected, volumes: volumes || ['internal']};
        }
      }
      if (!fileBrowserConnection) {
        el('phone-files-device').textContent = 'Reconnect the assigned phone and select Refresh files.';
        el('phone-coverage').textContent = '';
        return '';
      }
      const {phone, volumes} = fileBrowserConnection;
      fileFolder = folder;
      el('phone-files-device').textContent = `${phone.name} · ${phone.transport === 'android' ? 'USB' : 'Paired Wi-Fi'}`;
      if (category === 'trash') el('phone-files-device').textContent += ' · Items retained in Android trash and shared recycle bins.';
      if(category==='thumbnails')el('phone-files-device').textContent+=' · Thumbnail or media cache candidates. An original can still exist.';
      const storage=el('browse-volume'),previous=storage.value;
      storage.replaceChildren(...volumes.map(v=>new Option(v==='internal'?'Internal shared storage':'Mounted storage · '+v,v)));
      if(!volumes.includes(previous))throw Error('Storage disconnected. Select a mounted volume and refresh.');
      storage.value=previous;
      if (category==='encrypted') el('phone-files-device').textContent+=' · Recognized encrypted filename extensions. Save copy preserves the original bytes.';
      currentBrowse = await invoke('browse_phone', {transport:phone.transport, id:phone.target, category, quick:category!=='files' && el('phone-depth').value==='quick', volume:storage.value, folder:category==='files'?folder:null});
    } catch (error) {
      fileBrowserConnection = null;
      el('phone-coverage').textContent = 'Scan did not complete. ' + String(error);
      throw error;
    }
    renderPhoneResults();
  });
}

for (const [title, category] of [livePhoneCategories.at(-1), ...livePhoneCategories.slice(0, -1)]) {
  const button = text('button', '', 'category-tab');
  button.append(menuIcon(category), text('span', title));
  button.dataset.action = '';
  button.dataset.category = category;
  button.setAttribute('aria-pressed', 'false');
  button.addEventListener('click', () => loadPhoneFiles(category));
  el('phone-files-categories').append(button);
}
el('phone-cache-run').onclick=()=>run('Recovering validated cache media…',async()=>{
  const phone=fileBrowserConnection?.phone;
  if(!phone || fileCategory!=='cache_remnants') throw Error('Choose a connected Android phone first.');
  const result=await invoke('run_investigation',{target:{kind:'android',transport:phone.transport,id:phone.target,first_cache_success:el('phone-cache-stop').value==='first'},model:null,recover:true,approvedChecks:['cache_recovery']});
  if(result) el('phone-cache-status').textContent=(result.checks.some(c=>c.partial)?'Partial coverage. ':'')+result.verified_copies+(result.verified_copies===1?' verified copy · ':' verified copies · ')+result.output;
});
el('phone-date').addEventListener('change',()=>{browsePage=0;renderPhoneResults();});
el('phone-depth').addEventListener('change',()=>loadPhoneFiles(fileCategory));
el('browse-volume').addEventListener('change',()=>loadPhoneFiles(fileCategory));
el('phone-files-refresh').addEventListener('click', () => loadPhoneFiles(fileCategory, fileFolder, true));
el('phone-files-details').addEventListener('click', () => openPhoneDetails(currentPhone()));
el('phone-live-query').addEventListener('input', () => { browsePage = 0; renderPhoneResults(); });
el('phone-live-prev').addEventListener('click', () => { browsePage = Math.max(0, browsePage - 1); renderPhoneResults(); });
el('phone-live-next').addEventListener('click', () => { browsePage++; renderPhoneResults(); });
const exportPhoneCategories = [
  ['chat', 'Messages', 'message'],
  ['call', 'Call history', 'call_history'],
  ['contacts', 'Contacts', 'contact'],
  ['apps', 'Apps', 'archive'],
  ['chat', 'WhatsApp', 'whatsapp'],
  ['calendar', 'Calendar', 'document', '.ics'],
];

function phoneStatus(phone) {
  if (phone.state === 'device') return phone.transport === 'android_wireless' ? 'Wireless debugging authorized' : 'USB debugging authorized';
  if (phone.state === 'attached') return 'USB connected · device trust may be required';
  if (phone.state === 'unauthorized') return 'Approve USB debugging on the phone';
  if (phone.state === 'usb_detected') return phone.transport === 'ios' ? 'USB detected · confirm device trust' : 'USB detected · set up USB debugging';
  if (phone.state === 'offline') return 'Device detected · offline';
  if (phone.state === 'permission_required') return 'USB detected · check the USB driver or permissions';
  return words(phone.state);
}

function readyPhone(phone) { return Boolean(phone.target && ['device', 'attached'].includes(phone.state)); }

function capturePhoneCategory(phone, scope) {
  el('phone-clone-receipt').hidden = true;
  const transport = el('acquisition-transport');
  transport.value = phone.transport;
  el('acquisition-device').replaceChildren(new Option(phone.name, phone.target));
  el('acquisition-scope-label').hidden = phone.transport === 'ios';
  el('acquisition-scope').value = scope;
  syncAcquisitionSource();
  el('acquisition-status').textContent = `${phone.name} selected. Choose a destination to capture.`;
  el('examine-capture').hidden = true;
  showCaptureTab('device');
  showView('capture');
}

function phoneExportCategory(phone, category, query = '') {
  el('scan-source').value = phone.transport === 'ios' ? 'ios_export' : 'android_export';
  scanSourceChanged();
  for (const box of el('catalogue-categories').querySelectorAll('input')) box.checked = !category || box.value === category;
  el('catalogue-query').value = query;
  showView('scan');
}

function phoneCategoryButton(symbol, title, detail, action) {
  const button = text('button', '', 'phone-category');
  button.dataset.action = '';
  const icon = text('span', '', 'phone-category-icon');
  icon.append(menuIcon(symbol));
  icon.setAttribute('aria-hidden', 'true');
  button.append(icon, text('strong', title), text('small', detail));
  button.addEventListener('click', action);
  return button;
}

function requestPhoneSpecs(phone, force = false) {
  if (!phone || !readyPhone(phone) || !phone.transport.startsWith('android')) return;
  const key = phoneKey(phone);
  if (!force && phoneSpecsRequest?.key === key) return;
  const request = {key};
  phoneSpecsRequest = request;
  el('phone-live-spec-state').textContent = 'Reading device details…';
  el('phone-details-status').textContent = 'Reading device details…';
  invoke('android_details', {id:phone.target, transport:phone.transport}).then(report => {
    if (phoneSpecsRequest !== request || selectedPhone !== key) return;
    const {properties, memory, battery_percent:battery, display, shared_storage:storage} = report;
    const fields = [['Model', properties.model || phone.name], ['Manufacturer', properties.manufacturer],
      ['Android version', properties.android_version], ['SDK', properties.sdk],
      ['Chipset', properties.chipset], ['Architecture', properties.cpu_abi], ['Display', display],
      ['Available RAM', memory && `${size(memory.available)} of ${size(memory.capacity)}`],
      ['Battery charge', battery == null ? null : `${battery}%`], ['Build', properties.build],
      ['Security patch', properties.security_patch], ['Connection', phone.transport === 'android' ? 'USB' : 'Paired Wi-Fi']];
    const overview = new Set(['Model', 'Android version', 'Display', 'Battery charge']);
    describe('phone-live-specs', fields.filter(([label, value]) => overview.has(label) && value != null && value !== ''));
    describe('phone-details-fields', [
      ...fields, ['Device target', phone.target], ['Encryption state', properties.encryption_state], ['Encryption type', properties.encryption_type], ['Verified boot', properties.verified_boot],
      ['Battery status', report.battery_status], ['Battery health', report.battery_health],
      ['Battery temperature', report.battery_temperature_c == null ? null : `${report.battery_temperature_c} °C`],
      ['Display density', report.display_density == null ? null : `${report.display_density} dpi`],
      ['Board', properties.board], ['Supported ABIs', properties.abis],
      ['Shared storage capacity', storage && size(storage.capacity)],
      ['Shared storage available', storage && size(storage.available)],
    ].map(([label, value]) => [label, value || 'Unavailable']));
    el('phone-details-status').textContent = '';
    el('phone-live-specs').hidden = false;
    el('phone-live-spec-state').textContent = '';
    el('phone-overview-storage').hidden = !storage;
    if (storage) {
      const used = storage.capacity - storage.available;
      el('phone-storage-meter').value = 100 * used / storage.capacity;
      el('phone-storage-values').textContent = `${size(used)} used or reserved · ${size(storage.available)} available · ${size(storage.capacity)} total`;
    }
  }).catch(error => {
    if (phoneSpecsRequest !== request || selectedPhone !== key) return;
    el('phone-live-spec-state').textContent = typeof error === 'string' ? error : error.message;
    el('phone-details-status').textContent = el('phone-live-spec-state').textContent;
  });
}

const currentPhone = () => [...usbPhones, ...wirelessPhones].find(phone => phoneKey(phone) === selectedPhone);

function openPhoneDetails(phone) {
  if (!phone || !readyPhone(phone) || !phone.transport.startsWith('android')) return;
  el('phone-details-device').textContent = phone.name;
  el('phone-details-dialog').showModal();
  requestPhoneSpecs(phone);
}

function renderPhoneDetails(phone) {
  const key = phone ? JSON.stringify([phoneKey(phone), phone.state]) : null;
  if (phonePanelKey !== key) {
    stopPhoneScreen();
    phonePanelKey = key;
    phoneSpecsRequest = null;
    clearPhoneResults();
    el('phone-live-specs').hidden = true;
    el('phone-live-specs').replaceChildren();
    el('phone-live-spec-state').textContent = '';
    el('phone-overview-storage').hidden = true;
    el('phone-details-fields').replaceChildren();
    if (el('phone-details-dialog').open) el('phone-details-dialog').close();
  }
  el('phone-detail').hidden = !phone;
  if (!phone) return;
  el('phone-name').textContent = phone.name;
  el('phone-state').textContent = phoneStatus(phone);
  const android = readyPhone(phone) && phone.transport.startsWith('android');
  const usbAndroid = android && phone.transport === 'android';
  const platform = phone.transport === 'ios' ? 'iOS' : 'Android';
  const connection = phone.transport === 'android_wireless' ? 'Wi-Fi' : 'USB';
  const identifier = phone.target ? ' · ID ending ' + phone.target.slice(-6) : '';
  el('phone-identity').textContent = 'Selected device · ' + platform + ' · ' + connection + identifier;
  el('phone-state').dataset.ready = String(readyPhone(phone));
  el('phone-trash-help').hidden = !android;
  const library = el('phone-library');
  library.hidden = !android;
  library.replaceChildren();
  if (android) {
    for (const [label, category] of livePhoneCategories.slice(0, 5)) {
      const shortcut = text('button', '', 'library-shortcut');
      shortcut.dataset.action = '';
      shortcut.append(menuIcon(category), text('span', label));
      shortcut.addEventListener('click', () => openPhoneFiles(phone, category));
      library.append(shortcut);
    }
  }
  el('phone-product-art').replaceChildren(productArt(phone));
  el('toggle-screen').hidden = !readyPhone(phone);
  el('enlarge-screen').hidden = !readyPhone(phone);
  if (!liveSession) el('phone-art-caption').textContent = phone.photo ? phone.photo.credit + ' product image' : 'Model image unavailable';
  el('phone-drop-target').hidden = !usbAndroid;
  el('phone-open-details').hidden = !android;
  const management = [];
  const actions = [];
  if (phone.transport === 'ios' && phone.target) {
    actions.push(phoneCategoryButton('files', 'Browse shared media', 'Open this iPhone or iPad over USB', () => window.openPortableIos(phone.target)));
  }
  actions.push(combinedPhoneButton(phone), deletedPhoneButton(phone));
  if (phone.transport.startsWith('android')) actions.push(androidHistoryButton(phone));
  if (android) {
    actions.unshift(phoneCopiesButton(phone));
    actions.push(phoneCategoryButton('cache_remnants','Recover cached media','Preview candidates or run recovery methods',()=>openPhoneFiles(phone,'cache_remnants')));
    actions.push(phoneCategoryButton('trash', 'Browse phone trash', 'Find trashed files on this phone', () => openPhoneFiles(phone, 'trash')));
    actions.push(phoneCategoryButton('hidden', 'Find hidden files', 'Search hidden files and folders', () => openPhoneFiles(phone, 'hidden')));
    actions.push(phoneCategoryButton('files', 'Browse files', 'Open file manager', () => openPhoneFiles(phone, 'files')));
    actions.push(phoneCategoryButton('automation','AI investigation','Run checks on this phone',()=>openAgent(phoneKey(phone))));
    management.push(phoneCategoryButton('capture', 'Backup device', 'Choose capture scope', () => capturePhoneCategory(phone, preferences.scope)));
    management.push(phoneCategoryButton('downloads', 'Export shared files', 'Save a verified capture', () => capturePhoneCategory(phone, 'shared')));
    if (usbAndroid) {
      management.push(phoneCategoryButton('upload', 'Quick transfer', 'Choose computer files', () => selectQuickTransfer(phone)));
      management.push(phoneCategoryButton('transfer', 'Phone clone', 'Use this phone as source', () => {
        pendingCloneSource = phone.target;
        showView('transfer');
      }));
    }
    management.push(phoneCategoryButton('mirror', 'Screen mirror', 'Set up this phone’s mirror', () => openMirrorTool(phone.transport, phone.target)));
    management.push(phoneCategoryButton('apps', 'Phone companion', 'Inspect files and restore backups', () => el('phone-companion-dialog').showModal()));
  } else if (readyPhone(phone) && phone.transport === 'ios') {
    management.push(phoneCategoryButton('downloads', 'iOS backup', 'Collect device backup', () => capturePhoneCategory(phone, 'shared')));
    management.push(phoneCategoryButton('service', 'iPhone & iPad service', 'Check boot mode', () => showView('service-ios')));
  } else {
    management.push(phoneCategoryButton('phone', 'Authorize phone', 'Connection instructions', () => openPhoneAuthorization(phone)));
  }
  if (readyPhone(phone)) {
    management.push(phoneCategoryButton('capture', 'Forensic phone clone', 'Save the full supported logical capture and hash inventory', () => {
      capturePhoneCategory(phone, 'shared');
      el('forensic-phone-clone').click();
    }));
  }
  actions.push(phoneCategoryButton('chat', 'WhatsApp exports', 'Read exported chat text', () => {
    el('record-kind').value = 'whatsapp_export';
    el('record-kind').dispatchEvent(new Event('change'));
    showView('records-review');
  }));
  if (readyPhone(phone)) {
    actions.push(phoneCategoryButton('scan', 'Data recovery', 'Choose a scan for this phone', () => {
      scanPhoneKey = phoneKey(phone);
      el('scan-source').value = 'phone';
      scanSourceChanged();
      showView('scan');
    }));
  }
  management.push(phoneCategoryButton('logs', 'Backup history', 'Review saved captures', () => {
    showCaptureTab('history');
    showView('capture');
  }));
  if (android || (readyPhone(phone) && phone.transport === 'ios')) {
    management.push(phoneCategoryButton('logs','Device terminal','Run diagnostics and view the log',()=>openTerminal(phone)));
  }
  el('phone-management').replaceChildren(...management);
  el('phone-quick-actions').replaceChildren(...actions);
  el('phone-export-categories').replaceChildren(...exportPhoneCategories.map(([symbol, title, category, query]) =>
    phoneCategoryButton(symbol, title, 'Open from an export', () => phoneExportCategory(phone, category, query))));
  if (!el('my-devices').hidden) requestPhoneSpecs(phone);
}

el('phone-refresh-specs').addEventListener('click', () => requestPhoneSpecs(currentPhone(), true));
el('phone-open-details').addEventListener('click', () => openPhoneDetails(currentPhone()));
el('phone-drop-target').addEventListener('click', () => selectQuickTransfer(currentPhone()));

function stopPhoneScreen() {
  clearTimeout(liveSession?.timer);
  liveSession = null;
  const frame = el('phone-screen-frame');
  frame.hidden = true;
  frame.removeAttribute('src');
  el('phone-product-art').hidden = false;
  el('toggle-screen').textContent = 'Show live screen';
  const phone = currentPhone();
  el('phone-art-caption').textContent = phone?.photo ? phone.photo.credit + ' product image' : 'Model image unavailable';
}

el('toggle-screen').addEventListener('click', async () => {
  if (liveSession) { stopPhoneScreen(); return; }
  const phone = currentPhone();
  if (!readyPhone(phone || {})) return;
  const session = {};
  liveSession = session;
  el('toggle-screen').textContent = 'Stop live screen';
  el('phone-art-caption').textContent = 'Reading screen…';
  async function refresh() {
    try {
      const url = await invoke('read_screen_frame', {transport:phone.transport, id:phone.target});
      if (liveSession !== session) return;
      const frame = el('phone-screen-frame');
      frame.src = url;
      frame.hidden = false;
      el('phone-product-art').hidden = true;
      el('phone-art-caption').textContent = 'Live screen · periodic refresh';
      session.timer = setTimeout(refresh, 2000);
    } catch (error) {
      if (liveSession !== session) return;
      stopPhoneScreen();
      status(String(error), 'error');
    }
  }
  await refresh();
});
function enlargePhone(){
  const phone=currentPhone();
  if(!phone || !readyPhone(phone))return;
  enlargedPhone = {transport:phone.transport, id:phone.target};
  stopPhoneScreen();
  el('live-window-device').textContent = phone.name;
  showView('live-screen');
  startEnlarged();
}
el('enlarge-screen').addEventListener('click',enlargePhone);
el('phone-screen-frame').addEventListener('click',enlargePhone);
el('phone-screen-frame').addEventListener('keydown',event=>{if(['Enter',' '].includes(event.key)){event.preventDefault();enlargePhone();}});
let enlargedSession=null;
let enlargedPhone=null;
function pauseEnlarged(message='Preview paused.'){
  clearTimeout(enlargedSession?.timer);enlargedSession=null;
  const image=el('live-window-image');image.removeAttribute('src');image.hidden=true;
  el('live-window-toggle').textContent='Resume';
  el('live-window-status').textContent=message;
}
function startEnlarged(){
  const target=enlargedPhone || phoneBinding;
  if(!target || enlargedSession || document.hidden || el('live-screen').hidden)return;
  const session={};enlargedSession=session;
  const image=el('live-window-image'),stage=el('live-window-stage');
  el('live-window-toggle').textContent='Pause';
  async function refresh(){
    try{
      const edge=Math.ceil(Math.max(stage.clientWidth,stage.clientHeight)*(window.devicePixelRatio||1));
      const frame=await invoke('read_screen_frame',{...target,edge:Math.min(2048,edge)});
      if(enlargedSession!==session)return;
      image.src=frame;image.hidden=false;
      el('live-window-status').textContent='';
      session.timer=setTimeout(refresh,900);
    }catch(error){if(enlargedSession===session)pauseEnlarged(String(error));}
  }
  refresh();
}
el('live-window-toggle').addEventListener('click',()=>enlargedSession?pauseEnlarged():startEnlarged());
el('live-window-full').addEventListener('click',async()=>{
  try{const native=window.__TAURI__.window.getCurrentWindow();await native.setFullscreen(!(await native.isFullscreen()));}
  catch(error){status(String(error),'error');}
});
document.addEventListener('visibilitychange',()=>{if(document.hidden && enlargedSession)pauseEnlarged();});
window.addEventListener('pagehide',()=>{if(enlargedSession)pauseEnlarged();});
document.addEventListener('visibilitychange', () => { if (document.hidden) stopPhoneScreen(); });
window.addEventListener('pagehide', stopPhoneScreen);

function phoneKey(phone) { return JSON.stringify([phone.transport, phone.target, phone.name]); }

function matchesPhoneBinding(phone) {
  return !phoneBinding || (phone.transport === phoneBinding.transport && phone.target === phoneBinding.id);
}

let scanPhoneKey = '';
function renderScanTarget() {
  const slot=sourceSlot(), target=el('active-scan-target');
  if (slot !== 'phone') {
    const label=el('scan-source').selectedOptions[0].textContent;
    const selection=selections.get(slot);
    target.textContent=selection ? label + ' · ' + selection.name : 'No '+label.toLowerCase()+' selected.';
    return;
  }
  const phones=[...usbPhones,...wirelessPhones].filter(p => readyPhone(p) && matchesPhoneBinding(p));
  const select=el('scan-phone');
  if (!phones.some(p=>phoneKey(p)===scanPhoneKey)) scanPhoneKey=phones.find(p=>phoneKey(p)===selectedPhone) ? selectedPhone : phones.length===1 ? phoneKey(phones[0]) : '';
  select.replaceChildren(new Option('Choose a phone',''), ...phones.map(p=>new Option(p.name+' · '+p.target.slice(-6),phoneKey(p))));
  select.value=scanPhoneKey;
  const phone=phones.find(p=>phoneKey(p)===scanPhoneKey);
  target.textContent=phone ? phone.name+' · '+phoneStatus(phone)+' · ID ending '+phone.target.slice(-6) : 'No phone selected.';
  const actions=el('scan-phone-actions');
  actions.replaceChildren();
  actions.append(combinedPhoneButton(phone), deletedPhoneButton(phone));
  if (!phone) return;
  if (phone.transport.startsWith('android')) {
    if (readyPhone(phone)) actions.prepend(phoneCopiesButton(phone));
    actions.append(androidHistoryButton(phone));
  }
  if (phone.transport==='ios') actions.append(phoneCategoryButton('capture','Acquire iOS backup','Collect a trusted backup',()=>capturePhoneCategory(phone,'shared')));
  else for (const [label,category] of [['Browse phone trash','trash'],['Scan hidden files','hidden'],['Find encrypted files','encrypted'],['Thumbnail caches','thumbnails'],['Browse folders','files'],['Find photos','photos'],['Find documents','documents']]) {
    actions.append(phoneCategoryButton(category,label,'',()=>openPhoneFiles(phone,category)));
  }
}
el('scan-phone').addEventListener('change',()=>{scanPhoneKey=el('scan-phone').value;renderScanTarget();});
el('refresh-scan-phones').addEventListener('click',()=>run('Detecting phones…',async()=>{await loadPhones();renderScanTarget();}));
document.addEventListener('selection-changed',renderScanTarget);
document.addEventListener('view-changed',event=>{if(event.detail==='scan')renderScanTarget();});
let agentTarget = 'image';
let displayedAgentSource;
let agentPlanVersion = 0;
function clearAgentPlan() {
  agentPlanVersion++;
  el('agent-approved').querySelectorAll('label').forEach(label=>label.remove());
  el('agent-approved').hidden = true;
  el('agent-plan-note').textContent = '';
}
function agentSourceIdentity() {
  return agentTarget === 'image' ? selections.get('image') : agentTarget;
}
function agentPhones(){return [...usbPhones,...wirelessPhones].filter(p=>readyPhone(p) && matchesPhoneBinding(p) && p.transport.startsWith('android'));}
function resetAgentWorkers() {
  el('agent-verify').checked=false;
  el('agent-reference').checked=false;
}
function syncAgent(){
  const picker=el('agent-target'), phones=agentPhones();
  if(agentTarget!=='image' && !phones.some(p=>phoneKey(p)===agentTarget))agentTarget='';
  picker.replaceChildren(new Option('Choose a source',''),new Option('Disk image · '+(selections.get('image')?.name || 'choose a file'),'image'),...phones.map(p=>new Option(p.name+' · '+p.target.slice(-6),phoneKey(p))));
  picker.value=agentTarget;
  el('cache-strategy-row').hidden=!agentTarget || agentTarget==='image' || !el('agent-save').checked;
  el('agent-shared-backup').hidden=!phones.some(p=>phoneKey(p)===agentTarget);
  const source = agentSourceIdentity();
  if (source !== displayedAgentSource) {
    displayedAgentSource = source;
    resetAgentWorkers();
    clearAgentPlan();
    el('agent-result').textContent = '';
  }
  const mode=el('agent-mode').value;
  const provider=mode==='manual'?'standard':el('agent-provider').value;
  const allowWorkers=mode==='auto' && provider==='ollama';
  el('agent-workers').hidden=!allowWorkers;
  if (!allowWorkers) resetAgentWorkers();
  el('agent-verify').disabled=!el('agent-save').checked;
  if (el('agent-verify').disabled) el('agent-verify').checked=false;
  el('agent-provider-row').hidden=mode==='manual';
  el('agent-plan-panel').hidden=mode==='auto';
  el('agent-preview').textContent=mode==='manual'?'List available checks':'Preview proposed plan';
  el('agent-run').textContent=mode==='auto'?'Choose output and investigate':'Run selected checks';
  el('agent-model-row').hidden=provider==='standard';
  el('agent-installed').hidden=provider!=='ollama';
  if(provider==='ollama') el('agent-model').setAttribute('list','local-models');
  else el('agent-model').removeAttribute('list');
  el('agent-model-note').hidden=provider==='standard';
  el('agent-connection').hidden=provider!=='compatible';
  el('agent-method').textContent=agentTarget==='image'?(el('agent-save').checked?'Recovers all available file types from deleted filesystem records, including documents, databases, video and audio. Also checks supported media signatures. Signature matches alone cannot establish deletion.':'Checks validated signatures and FAT32 deleted entries at offset zero. Enable saving copies to recover deleted files across supported partitions.'):agentTarget?'Checks shared files, hidden entries, trash, Gallery caches, thumbnail stores and LOST.DIR. Choose Back up all shared files to preserve documents, videos and accessible app exports with hashes.':'Select the source to examine.';
}
function openAgent(key){agentTarget=key;syncAgent();showView('automation');}
function indexDetectedPhone(phone) {
  const inventory = phone.transport === 'android' ? usbPhones : wirelessPhones;
  const index = inventory.findIndex(candidate => candidate.target === phone.target);
  if (index === -1) inventory.push(phone);
  else inventory[index] = phone;
  return phoneKey(phone);
}
el('scan-to-agent').addEventListener('click',()=>openAgent(sourceSlot()==='phone'?scanPhoneKey:'image'));
el('agent-target').addEventListener('change',()=>{agentTarget=el('agent-target').value;el('agent-result').textContent='';syncAgent();});
for (const id of ['agent-provider','agent-mode','agent-save']) {
  el(id).addEventListener('change',()=>{clearAgentPlan();syncAgent();});
}
for (const id of ['agent-model','agent-url','agent-token']) el(id).addEventListener('input',()=>{clearAgentPlan();resetAgentWorkers();});
el('agent-model-fit').addEventListener('click',()=>run('Reading system memory…',async()=>{
  const profile=await invoke('local_model_fit');
  const memory=profile.ram_gib===null ? 'Total RAM unavailable.' : profile.ram_gib+' GiB total RAM · '+profile.arch+'.';
  el('agent-fit-status').textContent=memory+' Suggested starting model: '+profile.model+' ('+profile.download+' download). Runtime and context need additional memory.';
  el('agent-pull-command').textContent='ollama pull '+profile.model;
}));
el('agent-list-models').addEventListener('click',()=>run('Finding local models…',async()=>{
  const list=el('local-models'), status=el('agent-list-status');
  list.replaceChildren();
  status.textContent='';
  const models=await invoke('list_local_investigation_models');
  for(const model of models) list.append(new Option(model.name+' · '+Math.ceil(model.bytes/1e6)+' MB',model.name));
  if(models.length && !el('agent-model').value.trim()) { el('agent-model').value=models[0].name; clearAgentPlan(); }
  status.textContent=models.length ? models.length+' installed. Choose a model in the Model ID field.' : 'No installed local models found.';
}));
el('agent-shared-backup').addEventListener('click',()=>{
  const phone=agentPhones().find(p=>phoneKey(p)===agentTarget);
  if(phone) capturePhoneCategory(phone,'shared');
});
el('agent-refresh').addEventListener('click',()=>run('Detecting phones…',async()=>{await loadPhones();syncAgent();}));
el('agent-pick').addEventListener('click',()=>run('Choosing an image…',async()=>{
  const chosen=await invoke('pick_source',{slot:'image'}); if(chosen){agentTarget='image';setSelection('image',chosen,'image-name','Choose an image');resetScan();el('agent-result').textContent='';syncAgent();}
}));
function investigationModel() {
  const provider=el('agent-mode').value==='manual'?'standard':el('agent-provider').value;
  const model=provider==='standard'?null:{name:el('agent-model').value.trim(),endpoint:provider==='compatible'?el('agent-url').value.trim():null,token:provider==='compatible'?(el('agent-token').value||null):null};
  if(model && !model.name)throw Error('Enter the model ID.');
  if(provider==='compatible' && !model.endpoint)throw Error('Enter the chat completions URL.');
  return model;
}
el('agent-preview').addEventListener('click',()=>run('Preparing the investigation plan…',async()=>{
  if(!agentSourceIdentity()) throw Error('Choose a source first.');
  clearAgentPlan();
  const version=agentPlanVersion, manual=el('agent-mode').value==='manual';
  const reply=await invoke('preview_investigation_plan',{image:agentTarget==='image',recover:el('agent-save').checked,model:investigationModel()});
  if(version!==agentPlanVersion) return;
  for(const name of reply.checks) {
    const label=document.createElement('label');
    const item=document.createElement('input');
    item.type='checkbox'; item.value=name; item.checked=!manual;
    label.append(item,' '+words(name));
    el('agent-approved').append(label);
  }
  el('agent-approved').hidden=false;
  el('agent-plan-note').textContent=reply.warning?'Using the built-in plan. '+reply.warning : 'Only the checked items will run.';
}));
el('agent-run').addEventListener('click',()=>run('Running the investigation…',async()=>{
  el('agent-result').textContent='';
  const phone=agentPhones().find(p=>phoneKey(p)===agentTarget);
  if(!phone && (agentTarget!=='image' || !selections.has('image')))throw Error('Choose an evidence source first.');
  const model=investigationModel();
  const reviewed=el('agent-mode').value!=='auto';
  const approvedChecks=Array.from(el('agent-approved').querySelectorAll('input:checked'), check=>check.value);
  if(reviewed && !approvedChecks.length) throw Error('Review and select at least one check first.');
  const verify_outputs=el('agent-verify').checked;
  const lookup_reference=el('agent-reference').checked;
  const permissions=!reviewed && model && !model.endpoint && (verify_outputs || lookup_reference)
    ? {workers:{verify_outputs,lookup_reference}} : {};
  resetAgentWorkers();
  const startedSource = agentSourceIdentity();
  const result=await invoke('run_investigation',{target:phone?{kind:'android',transport:phone.transport,id:phone.target,...(el('cache-strategy').value==='first'?{first_cache_success:true}:{})}:{kind:'image'},model,recover:el('agent-save').checked,...(reviewed?{approvedChecks}:{}),...permissions});
  if(!result || startedSource !== agentSourceIdentity())return;
  el('agent-result').textContent=result.checks.map(c=>words(c.check)+' · '+(c.status||c.matches+' matches')+(c.partial?' (partial)':'')).join(' | ')+' · '+result.verified_copies+(result.verified_copies===1?' verified copy · ':' verified copies · ')+result.output;
  if (result.assistant) {
    const review=result.assistant;
    const labels={
      verify_copies:'Verify saved copies against the recorded hashes.',
      inspect_coverage:'Review any incomplete or unavailable checks.',
      review_matches:'Review the reported matches and their provenance.',
      look_for_image_or_backup:'Check an earlier backup or an acquired storage image for missing phone data.',
      compare_independent_capture:'Compare with an independent capture or an earlier backup if available.'
    };
    if (review.status==='workers_ran') {
      for (const {worker,outcome} of review.jobs) {
        if (worker==='verify_outputs') {
          el('agent-result').append(document.createElement('br'), 'Verification worker · '+outcome.copies+' copies rechecked · '+words(outcome.status));
        } else if (worker==='lookup_reference') {
          const ref=outcome.reference;
          el('agent-result').append(document.createElement('br'), 'Reference worker · '+(ref ? ref.title+' · '+words(outcome.status)+' · '+ref.summary : outcome.reason));
        }
      }
    }
    const note = review.status==='workers_ran' ? '' : review.status==='reviewed' ? 'Local model suggests '+review.priorities.map(key=>labels[key]).join(' ')
      : review.status==='built_in_fallback' ? 'Built-in checks ran because local planning was unavailable. '+review.message
      : 'Local review unavailable. '+review.message;
    if(note) el('agent-result').append(document.createElement('br'), note);
    if(review.save_warning) el('agent-result').append(' '+review.save_warning);
  }
}));
document.addEventListener('selection-changed',syncAgent);
document.addEventListener('view-changed',event=>{if(event.detail==='automation')syncAgent();});
function renderPhones() {
  renderScanTarget();
  syncAgent();
  el('batch-open').hidden=Boolean(phoneBinding);
  const phones = (phoneMode === 'usb' ? usbPhones : wirelessPhones).filter(matchesPhoneBinding);
  // Retain the chosen identity through disconnection so another phone never silently takes its place.
  if (!selectedPhone && phones.length === 1) selectedPhone = phoneKey(phones[0]);
  const current = phones.find(phone => phoneKey(phone) === selectedPhone);
  const showChooser = !phoneBinding && (phoneChooserOpen || !current || !readyPhone(current));
  el('phone-card-list').hidden = !showChooser || !phones.length;
  el('phone-mode-switch').hidden = !showChooser;
  el('choose-phone').hidden = Boolean(phoneBinding) || !current || !readyPhone(current);
  el('open-phone-window').hidden = Boolean(phoneBinding) || !current || !readyPhone(current);
  el('choose-phone').textContent = showChooser ? 'Hide device chooser' : 'Change device';
  const mode = phoneMode === 'usb' ? 'USB' : 'wireless';
  el('my-devices-title').textContent = phoneBinding ? 'Phone workspace' : 'My devices';
  el('phone-count').textContent = phoneBinding
    ? current && readyPhone(current) ? `Assigned to ${current.name}` : boundInventoryLoaded ? 'Reconnect the assigned phone and refresh.' : 'Checking the assigned phone…'
    : selectedPhone && !current ? 'The selected phone disconnected. Reconnect it or choose another device.'
    : current ? number.format(phones.length) + ' ' + mode + (phones.length === 1 ? ' device connected' : ' devices connected')
    : phones.length ? `${number.format(phones.length)} ${mode} devices · Select the phone to work with.`
    : phonesLoaded ? (phoneMode === 'usb' ? 'Check the USB file browser for phones in File transfer mode.' : 'No wireless phones detected') : 'Checking connected devices…';
  const select = phone => {
    phoneMode = phone.transport === 'android_wireless' ? 'wireless' : 'usb';
    selectedPhone = phoneKey(phone);
    setupRequested = false;
    phoneChooserOpen = false;
    if (el('my-devices').hidden) showView('my-devices');
    renderPhones();
    controls();
  };
  const card = phone => {
    const tile = text('button', '', 'inventory-device');
    tile.dataset.action = '';
    tile.setAttribute('aria-pressed', String(current === phone));
    const art = text('span', '', 'inventory-art');
    art.append(productArt(phone));
    const info = text('span', '', 'inventory-label');
    const idHint = phone.target ? ' · ID ending ' + phone.target.slice(-6) : '';
    info.append(text('strong', phone.name), text('small', phoneStatus(phone) + idHint));
    tile.append(art, info);
    tile.addEventListener('click', () => {
      select(phone);
      if (!readyPhone(phone)) openPhoneAuthorization(phone);
    });
    return tile;
  };
  el('phone-card-list').replaceChildren(...phones.map(card));
  const homePhones = [...usbPhones, ...wirelessPhones].filter(matchesPhoneBinding);
  el('home-phones').replaceChildren(...(homePhones.length ? homePhones.map(card) : [
    text('p', phonesLoaded ? 'No phones detected. Connect a phone or select a saved source.' : 'Checking connections…', 'muted')
  ]));
  el('add-phone').hidden = Boolean(phoneBinding);
  el('phone-sidebar').replaceChildren(...[...usbPhones, ...wirelessPhones].filter(matchesPhoneBinding).map(phone => {
    const item = text('button', '', 'phone-sidebar-device');
    const art = text('span', '', 'sidebar-device-art');
    art.append(productArt(phone));
    item.append(art, text('span', phone.name));
    item.dataset.action = '';
    if (phone === current && !el('my-devices').hidden) item.setAttribute('aria-current', 'true');
    item.addEventListener('click', () => {
      select(phone);
      if (!readyPhone(phone)) openPhoneAuthorization(phone);
    });
    if (phone !== current || el('my-devices').hidden || !readyPhone(phone) || !phone.transport.startsWith('android')) return [item];
    return [item, ...livePhoneCategories.map(([title, category]) => {
      const shortcut = text('button', '', 'phone-sidebar-category');
      shortcut.dataset.action = '';
      shortcut.dataset.category = category;
      const icon = text('span', '', 'phone-sidebar-icon');
      icon.append(menuIcon(category));
      shortcut.append(icon, text('span', title));
      shortcut.addEventListener('click', () => openPhoneFiles(phone, category));
      return shortcut;
    })];
  }).flat());
  el('phone-usb-mode').setAttribute('aria-pressed', String(phoneMode === 'usb'));
  el('phone-wireless-mode').setAttribute('aria-pressed', String(phoneMode === 'wireless'));
  el('phone-usb-setup').hidden = phoneMode !== 'usb' || (phones.some(readyPhone) && !setupRequested);
  el('phone-wireless-setup').hidden = phoneMode !== 'wireless' || (!showChooser && !(phoneBinding && !current));
  renderPhoneDetails(current);
  window.syncPortableBrowser?.(current);
}

el('open-phone-window').addEventListener('click', () => {
  const phone = currentPhone();
  if (readyPhone(phone || {})) {
    run('Opening a separate phone workspace…', () => invoke('open_phone_window', {transport:phone.transport, id:phone.target}));
  }
});

el('choose-phone').addEventListener('click', () => {
  phoneChooserOpen = !phoneChooserOpen;
  renderPhones();
  controls();
});

el('add-phone').addEventListener('click', openPhoneSetup);
function openPhoneSetup() {
  setupRequested = true;
  phoneChooserOpen = true;
  renderPhones();
  const panel = el(`phone-${phoneMode}-setup`);
  panel.hidden = false;
  panel.scrollIntoView({behavior: 'smooth', block: 'nearest'});
}

function applyUsbInventory(inventory) {
  const phones = inventory.phones.map(presentPhone);
  const changed = JSON.stringify(usbPhones) !== JSON.stringify(phones);
  usbPhones = phones;
  const notes = [inventory.android_error, inventory.usb_error];
  const windows = navigator.userAgent.includes('Windows');
  const linux = navigator.userAgent.includes('Linux');
  el('phone-windows-help').hidden = !windows;
  el('phone-linux-help').hidden = !linux;
  if (usbPhones.some(phone => phone.transport === 'android' && phone.state === 'usb_detected')) {
    notes.push('USB detected. Enable and approve USB debugging to browse or capture files.');
  }
  if (usbPhones.some(phone => phone.transport === 'ios')) notes.push(inventory.ios_error);
  el('phone-usb-status').textContent = notes.filter(Boolean).join(' ');
  phonesLoaded = true;
  lastUsbRefresh = Date.now();
  return changed;
}

async function loadPhones() {
  if (phoneMode === 'usb') {
    applyUsbInventory(await invoke('discover_phones'));
  } else {
    const detected = await invoke('list_acquisition_devices', {transport: 'android_wireless'});
    wirelessPhones = detected.map(phone => presentPhone({model:phone.model, name: phone.model?.replaceAll('_', ' ') || 'Android phone', transport: 'android_wireless', state: phone.state, target: phone.id}));
  }
  if (phoneBinding) boundInventoryLoaded = true;
  renderPhones();
  return '';
}

setInterval(async () => {
  if (!preferences.refresh || busy || phoneRefreshInFlight || phoneMode !== 'usb' || el('my-devices').hidden || !phonesLoaded || Date.now() - lastUsbRefresh < preferences.interval * 1000) return;
  lastUsbRefresh = Date.now();
  phoneRefreshInFlight = true;
  try {
    const inventory = await invoke('discover_phones');
    if (!busy && phoneMode === 'usb' && !el('my-devices').hidden && applyUsbInventory(inventory)) renderPhones();
  } catch {
    // The manual refresh button can show transport errors without interrupting other work.
  } finally {
    phoneRefreshInFlight = false;
  }
}, 1000);

for (const mode of ['usb', 'wireless']) {
  el(`phone-${mode}-mode`).addEventListener('click', () => {
    phoneMode = mode;
    selectedPhone = null;
    renderPhones();
    run('Checking connected phones…', loadPhones);
  });
}
el('refresh-phones').addEventListener('click', () => run('Checking connected phones…', loadPhones));
function openPhoneAuthorization(phone) {
  dialogPhone = phone;
  const ios = phone.transport === 'ios';
  const wireless = phone.transport === 'android_wireless';
  el('phone-connect-device').textContent = phone.name;
  const steps = ios
    ? ['Connect the iPhone or iPad by USB and unlock it.', 'Tap Trust on the device if prompted.']
    : wireless
      ? ['Open Developer options and turn on Wireless debugging.', 'Use My devices → Wireless to pair and connect.']
      : ['Connect the unlocked phone with a USB data cable.', 'In Developer options, turn on USB debugging.', 'Approve the debugging fingerprint on the phone.'];
  el('phone-connect-steps').replaceChildren(...steps.map(step => text('li', step)));
  el('phone-connect-note').textContent = readyPhone(phone) ? phoneStatus(phone) : 'Complete the approval on the phone, then check the connection.';
  const dialog = el('phone-connect-dialog');
  if (!dialog.open) dialog.showModal();
}
el('phone-authorize').addEventListener('click', () => {
  const phone = [...usbPhones, ...wirelessPhones].find(item => phoneKey(item) === selectedPhone);
  if (phone) openPhoneAuthorization(phone);
});
el('phone-connect-check').addEventListener('click', () => run('Checking phone connection…', async () => {
  try {
    await loadPhones();
    const phones = phoneMode === 'usb' ? usbPhones : wirelessPhones;
    const same = phones.find(phone => phone.transport === dialogPhone.transport &&
      (phoneKey(phone) === phoneKey(dialogPhone) || (dialogPhone.target && phone.target === dialogPhone.target)));
    el('phone-connect-note').textContent = same ? phoneStatus(same) : 'Reopen the device from My devices after approving the phone prompt.';
  } catch (error) {
    el('phone-connect-note').textContent = typeof error === 'string' ? error : error.message;
  }
}));
el('wifi-pair').addEventListener('click', () => run('Pairing with the Android phone…', async () => {
  const address = el('wifi-pair-address').value.trim();
  const code = el('wifi-pair-code').value;
  el('wifi-pair-code').value = '';
  await invoke('pair_wireless_android', {address, code});
  el('phone-wireless-status').textContent = 'Paired. Use the connection address to connect, or refresh to see an automatically connected phone.';
  return '';
}));
el('wifi-connect').addEventListener('click', () => run('Connecting to Android Wireless debugging…', async () => {
  await invoke('connect_wireless_android', {address: el('wifi-connect-address').value.trim()});
  await loadPhones();
  el('phone-wireless-status').textContent = 'Wireless connection confirmed.';
  return '';
}));
renderPhones();

function syncAcquisitionSource() {
  const select = el('acquisition-transport');
  const source = select.value.startsWith('android') ? 'android' : select.value;
  syncBackupOptions();
  el('acquisition-form').hidden = !source;
  el('acquisition-method').textContent = {android:'Android shared files and device information',ios:'iPhone or iPad logical backup',camera:'Camera file collection'}[source] || '';
  el('acquisition-connection-label').hidden = source !== 'android';
  el('acquisition-scope-label').hidden = source !== 'android';
  el('forensic-phone-clone').hidden = !['android','ios'].includes(source);
  for (const option of select.options) option.hidden = !option.value.startsWith('android');
  for (const button of document.querySelectorAll('.acquisition-sources button')) {
    button.setAttribute('aria-pressed', String(button.dataset.sourceRoute === source));
    button.hidden = Boolean(phoneBinding && button.dataset.sourceRoute !== source);
  }
}
let activeAnalysis = 'evidence-input';
function showAnalysisPanel(id) {
  activeAnalysis = id;
  for (const panel of document.querySelectorAll('#forensics > section[tabindex]')) {
    const needsFile = !['artifact-analysis','sqlite-analysis'].includes(id);
    panel.hidden = panel.id !== id && !(needsFile && panel.id === 'evidence-input');
  }
  for (const button of document.querySelectorAll('#forensics [data-forensic-route]')) {
    button.setAttribute('aria-pressed', String(button.dataset.forensicRoute === id));
  }
}
function openAnalysis(id) {
  if (id !== activeAnalysis) {
    el('evidence-output').hidden = true;
    el('external-forensic-result').hidden = true;
  }
  showAnalysisPanel(id);
  showView('forensics');
  el(id).focus({preventScroll:true});
  const source = el('evidence-input');
  const focus = !selections.has('evidence') && !source.hidden ? source : el(id);
  focus.scrollIntoView({block:'nearest'});
}
for (const button of document.querySelectorAll('[data-forensic-route]')) {
  button.addEventListener('click', () => openAnalysis(button.dataset.forensicRoute));
}
for (const button of document.querySelectorAll('[data-source-route]')) {
  button.addEventListener('click', () => {
    const source = button.dataset.sourceRoute;
    if (source === 'image') return openAnalysis('evidence-input');
    if (source === 'folder') {
      el('scan-source').value = 'folder';
      scanSourceChanged();
      return showView('scan');
    }
    if (phoneBinding && !phoneBinding.transport.startsWith(source)) {
      status('Open the main evidence workspace to acquire a different device.', 'error');
      return;
    }
    el('acquisition-transport').value = phoneBinding?.transport || source;
    el('acquisition-device').replaceChildren(new Option('Detecting devices…', ''));
    el('acquisition-status').textContent = 'Detecting devices…';
    showCaptureTab('device');
    showView('capture');
  });
}
el('acquisition-transport').addEventListener('change', () => {
  syncAcquisitionSource();
  el('acquisition-device').replaceChildren(new Option('Refresh to detect devices', ''));
  el('acquisition-scope-label').hidden = !el('acquisition-transport').value.startsWith('android');
  el('acquisition-status').textContent = 'Detect connected devices for this transport.';
  window.syncWorkspaceControls();
});
const backupFolders = [
  ['camera','camera','Camera roll','DCIM'], ['pictures','photos','Pictures','Pictures'],
  ['movies','videos','Movies','Movies'], ['music','music','Music','Music'],
  ['documents','documents','Documents','Documents'], ['downloads','downloads','Downloads','Download'],
  ['device_info','phone','Device details','Model and Android version'],
];
for (const [scope, icon, name, description] of backupFolders) {
  const card = text('label', '', 'backup-option');
  const checkbox = document.createElement('input');
  checkbox.type = 'checkbox';
  checkbox.value = scope;
  checkbox.addEventListener('change', controls);
  const symbol = text('span', '', 'workflow-icon');
  symbol.append(menuIcon(icon));
  const caption = text('span', '');
  caption.append(text('strong', name), text('small', description));
  card.append(checkbox, symbol, caption);
  el('capture-folder-options').append(card);
}
function syncBackupOptions() {
  const connection = el('acquisition-transport').value;
  const android = connection.startsWith('android');
  el('capture-folders').hidden = !android || el('acquisition-scope').value !== 'selected_folders';
  el('acquisition-content-note').textContent = android
    ? 'Capture copies your selection. Forensic phone clone collects all readable primary shared storage and compares the saved files with device-side hashes.'
    : connection === 'ios' ? 'Forensic phone clone requests a full computer backup from the trusted device and verifies the saved files. iOS determines which data it includes.' : '';
}
el('acquisition-scope').addEventListener('change', () => { syncBackupOptions(); controls(); });
el('acquisition-device').addEventListener('change', () => { el('phone-clone-receipt').hidden = true; controls(); });
el('capture-preferences').onclick = () => {
  showView('settings');
  el('settings-scope').focus();
};
function showCaptureTab(tab) {
  for (const button of document.querySelectorAll('[data-capture-tab]')) {
    const active = button.dataset.captureTab === tab;
    button.setAttribute('aria-pressed', String(active));
    el(`capture-panel-${button.dataset.captureTab}`).hidden = !active;
  }
}
for (const button of document.querySelectorAll('[data-capture-tab]')) {
  button.addEventListener('click', () => {
    showCaptureTab(button.dataset.captureTab);
    if (button.dataset.captureTab === 'device' && el('acquisition-transport').value && !el('acquisition-device').value) {
      run('Checking connected devices…', detectAcquisitionDevices);
    }
  });
}
async function detectAcquisitionDevices() {
  const list = el('acquisition-device');
  const selected = list.value;
  list.replaceChildren(new Option('Choose a connected device', ''));
  const transport = el('acquisition-transport').value;
  const devices = await invoke('list_acquisition_devices', {transport});
  const options = devices.filter(device => !phoneBinding || (device.id === phoneBinding.id && transport === phoneBinding.transport)).map(device => {
    const option = new Option([modelIdentity(device.model)?.label || device.model?.replaceAll('_',' '), device.id, words(device.state)].filter(Boolean).join(' · '), device.id);
    option.disabled = !['device', 'attached'].includes(device.state);
    return option;
  });
  list.append(...options);
  const available = options.filter(option => !option.disabled);
  if (available.some(option => option.value === selected)) list.value = selected;
  else if (available.length === 1) list.value = available[0].value;
  el('acquisition-status').textContent = options.length
    ? 'Choose an authorized device and where to save its capture.'
    : phoneBinding ? 'Reconnect this workspace’s assigned phone.' : 'No connected device was reported by the selected transport.';
  return '';
}
el('refresh-acquisition').addEventListener('click', () => run('Detecting connected devices…', detectAcquisitionDevices));
el('start-acquisition').addEventListener('click', () => run('Capturing and verifying device files…', async () => {
  const result = await invoke('capture_usb_device', {
    transport: el('acquisition-transport').value,
    id: el('acquisition-device').value,
    scope: el('acquisition-scope').value === 'selected_folders' ? 'shared' : el('acquisition-scope').value,
    scopes: el('capture-folders').hidden ? null
      : Array.from(el('capture-folder-options').querySelectorAll('input:checked'), input => input.value)
  });
  if (!result) return '';
  el('acquisition-status').textContent = `Saved ${number.format(result.files)} verified files · ${size(result.bytes)} · ${result.output}`;
  el('examine-capture').hidden = false;
  return 'Capture saved with its SHA-256 manifest.';
}));

el('forensic-phone-clone').addEventListener('click', () => run('Acquiring the phone and verifying the saved files…', async () => {
  const result = await invoke('capture_usb_device', {
    transport:el('acquisition-transport').value, id:el('acquisition-device').value,
    scope:'shared', scopes:null, forensic:true
  });
  if (!result || !result.clone_coverage) return '';
  window.lastForensicPhoneClone = result.output;
  const receipt = el('phone-clone-receipt');
  const coverage = result.clone_coverage;
  const hashes = coverage.source_hashes;
  const verification = hashes
    ? `${number.format(hashes.matched)} source hashes match · ${number.format(hashes.mismatched)} differ · ${number.format(hashes.source_only)} missing from copy · ${number.format(hashes.saved_only)} saved only · ${number.format(hashes.unreadable)} unreadable at source`
    : 'Two independent reads verified the saved files. No device-side hashes were available.';
  receipt.replaceChildren(text('h3', 'Forensic phone clone · ' + words(coverage.status)),
    text('p', result.scope + ' · ' + words(coverage.transport)),
    text('p', `${number.format(result.files)} files · ${size(result.bytes)} · ${number.format(result.elapsed_ms / 1000)} s` + (result.bytes_per_second ? ' · ' + size(result.bytes_per_second) + '/s' : '')),
    text('p', verification), text('p', 'Inventory SHA-256 · ' + result.inventory_sha256),
    text('p', 'Outside the capture scope · ' + coverage.excluded.join('. ')),
    ...coverage.issues.map(issue => text('p', issue)), text('p', 'Manifest · ' + result.output + '/acquisition.json'));
  receipt.hidden = false;
  el('examine-capture').hidden = false;
  return coverage.status === 'partial' ? 'Partial capture saved. Review its coverage and verification details.' : 'Forensic phone clone saved.';
}));

el('examine-capture').addEventListener('click', () => run('Opening captured files…', async () => {
  const {slot,selection} = await invoke('select_recent_capture');
  el('scan-source').value = slot;
  setSelection(slot,selection,'catalogue-source-name','Select a capture.');
  scanSourceChanged();
  showView('scan');
  return 'Capture selected. Choose the categories to examine.';
}));

el('choose-history').addEventListener('click', () => run('Opening backup history…', async () => {
  const selected = await invoke('pick_source', {slot: 'backup_history'});
  if (!selected) return '';
  const history = await invoke('backup_history');
  el('history-folder').textContent = selected.name;
  el('history-list').replaceChildren(...history.entries.map(entry => {
    const row = text('div', '', 'device-row');
    const detail = text('div', '', 'volume-label');
    detail.append(text('strong', words(entry.acquisition)), text('span', `${new Date(entry.completed_unix_ms).toLocaleString()} · ${size(entry.bytes)} · ${entry.name}`, 'muted'));
    const verify = text('button', 'Verify');
    verify.dataset.action = '';
    verify.addEventListener('click', () => run('Checking backup hashes…', async () => {
      const count = await invoke('verify_history_item', {name: entry.name});
      return `Verified ${number.format(count)} backup files.`;
    }));
    row.append(detail, verify);
    return row;
  }));
  const notes = [];
  if (!history.entries.length) notes.push('No completed captures in this folder.');
  if (history.unreadable) notes.push(`${number.format(history.unreadable)} manifests could not be read.`);
  if (history.limited) notes.push('The folder exceeded the history scan limit.');
  if (notes.length) el('history-list').append(text('p', notes.join(' '), 'muted'));
  return '';
}));

async function readAndroidTargets(transport) {
  const devices = await invoke('list_acquisition_devices', {transport});
  return devices.filter(device => device.state === 'device').map(device => presentPhone({
    state: device.state, model: device.model, transport, target: device.id,
    name: device.model?.replaceAll('_', ' ') || device.id,
  })).filter(matchesPhoneBinding);
}

async function refreshAndroidService() {
  const transport = el('service-android-transport').value;
  const select = el('service-android-device');
  const previous = select.value;
  select.replaceChildren(new Option('Choose an authorized phone', ''));
  el('service-specs').replaceChildren();
  servicePhones = [];
  el('service-android-state').textContent = 'Checking connection…';
  try {
    servicePhones = await readAndroidTargets(transport);
    select.append(...servicePhones.map(phone => new Option(`${phone.name} · ${phone.target}`, phone.target)));
    if (servicePhones.some(phone => phone.target === previous)) select.value = previous;
    else if (servicePhones.length === 1) select.value = servicePhones[0].target;
    const connection = transport === 'android' ? 'USB' : 'Wi-Fi';
    el('service-android-state').textContent = servicePhones.length
      ? `${number.format(servicePhones.length)} authorized ${connection} ${servicePhones.length === 1 ? 'phone' : 'phones'}`
      : transport === 'android'
        ? 'No authorized USB phones. Unlock the phone and approve its USB debugging prompt.'
        : 'No authorized Wi-Fi phones. Pair and connect the phone in My devices.';
  } catch (error) {
    el('service-android-state').textContent = 'Device detection failed. Check the ADB installation and refresh.';
    throw error;
  }
}

for (const [id, event] of [['refresh-service-android', 'click'], ['service-android-transport', 'change']]) {
  el(id).addEventListener(event, () => run('Checking Android connections…', refreshAndroidService));
}
el('service-android-device').addEventListener('change', () => {
  el('service-specs').replaceChildren();
  controls();
});
el('service-read-specs').addEventListener('click', () => run('Reading Android specifications…', async () => {
  const report = await invoke('android_details', {id:el('service-android-device').value, transport:el('service-android-transport').value});
  const properties = report.properties;
  describe('service-specs', [['Model', properties.model], ['OS', properties.android_version && `Android ${properties.android_version}`],
    ['Architecture', properties.cpu_abi], ['Display', report.display], ['Battery', report.battery_percent == null ? null : `${report.battery_percent}%`],
    ['Shared storage available', report.shared_storage ? size(report.shared_storage.available) : null]].filter(([, value]) => value != null));
}));
el('service-capture').addEventListener('click', () => {
  const phone = servicePhones.find(phone => phone.target === el('service-android-device').value);
  if (phone) capturePhoneCategory(phone, preferences.scope);
});
for (const [id, action] of [
  ['service-browse', phone => openPhoneFiles(phone, 'files')],
  ['service-trash', phone => openPhoneFiles(phone, 'trash')],
  ['service-deleted', phone => openDeletedRecovery({phone})],
  ['service-terminal', openTerminal],
  ['service-agent', phone => {
    el('agent-save').checked = true;
    openAgent(indexDetectedPhone(phone));
  }],
]) {
  el(id).onclick = () => {
    const phone = servicePhones.find(phone => phone.target === el('service-android-device').value);
    if (phone) action(phone);
  };
}
el('service-group-scan').onclick = () => openBatch(servicePhones, 'scan');
el('repair-to-recovery').onclick = () => {
  el('agent-save').checked = true;
  openAgent('image');
  if (!phonesLoaded) run('Detecting connected phones…', loadPhones);
};
pick('pick-firmware', 'firmware', 'firmware-name', () => {});
el('save-firmware-plan').addEventListener('click', () => run('Checking the selected firmware image…', async () => {
  const value = name => el(`firmware-${name}`).value.trim();
  if (!value('case') || !value('model') || !value('target') || !/^[a-f0-9]{64}$/i.test(value('hash'))) {
    throw Error('Enter a case, device model, target identifier and 64-character vendor SHA-256.');
  }
  const saved = await invoke('firmware_preflight', {case:value('case'), model:value('model'), target:value('target'), sha256:value('hash')});
  return saved ? `Saved ${saved}. The plan is ready for signed review.` : '';
}));

el('detect-fastboot').addEventListener('click', () => run('Checking Android fastboot…', async () => {
  const targets = await invoke('fastboot_devices');
  el('fastboot-state').textContent = targets.length ? targets.map(target => target.id).join(' · ') : 'No Android device reported fastboot mode.';
  return '';
}));
function resetIosSelection() {
  recoveryAction = null;
  el('service-ios-device').replaceChildren(new Option('Choose a detected device', ''));
  el('change-ios-recovery').textContent = 'Request recovery transition';
  el('service-ios-state').textContent = 'Select the detection option for the current boot mode.';
}
el('detect-normal-ios').addEventListener('click', () => run('Looking for normal iOS devices…', async () => {
  resetIosSelection();
  const devices = await invoke('list_acquisition_devices', {transport: 'ios'});
  el('service-ios-device').append(...devices.map(device => new Option([device.model, device.id].filter(Boolean).join(' · '), device.id)));
  el('service-ios-state').textContent = devices.length ? 'Normal USB device detected. Confirm trust on the phone before requesting a transition.' : 'No normal iOS USB device was reported.';
  if (devices.length) {
    if (devices.length === 1) el('service-ios-device').value = devices[0].id;
    recoveryAction = 'enter';
    el('change-ios-recovery').textContent = 'Enter Recovery Mode';
  }
  return '';
}));
el('detect-ios-recovery').addEventListener('click', () => run('Reading iOS boot mode…', async () => {
  resetIosSelection();
  const device = await invoke('ios_recovery_device');
  const details = [device.product || device.model, device.mode, device.ecid].filter(Boolean).join(' · ');
  el('service-ios-state').textContent = details;
  if (device.mode === 'Recovery') {
    recoveryAction = 'exit';
    el('service-ios-device').append(new Option(details, device.ecid));
    el('service-ios-device').value = device.ecid;
    el('change-ios-recovery').textContent = 'Exit Recovery Mode';
  }
  return '';
}));
el('service-ios-device').addEventListener('change', controls);
el('service-capture-ios').addEventListener('click', () => {
  const select = el('service-ios-device');
  if (!select.value || recoveryAction !== 'enter') return;
  capturePhoneCategory({transport:'ios', target:select.value, name:select.selectedOptions[0].textContent}, 'shared');
});
el('change-ios-recovery').addEventListener('click', () => {
  const id = el('service-ios-device').value;
  const action = recoveryAction;
  if (!id || !action || !window.confirm(`Request a restart for iOS target ${id}?`)) return;
  run('Requesting iOS recovery transition…', async () => {
    await invoke('change_ios_recovery', {id, enter: action === 'enter'});
    resetIosSelection();
    el('service-ios-state').textContent = 'Transition requested. Detect the device again to confirm its mode.';
    return '';
  });
});
function openMirrorTool(transport = null, phoneId = null) {
  if (busy) return;
  if (mirrorLive) { showView('mirror'); return; }
  transport = phoneBinding?.transport || transport || 'android';
  if (transport === 'ios') return status('Choose an Android phone for screen mirroring.', 'error');
  el('mirror-transport').value = transport;
  el('mirror-profile').value = transport === 'android_wireless' ? preferences.wifiQuality : preferences.usbQuality;
  run('Checking Android authorization…', async () => {
    showView('mirror');
    await loadMirrorDevices();
    if (phoneId) {
      el('mirror-device').value = phoneId;
      if (!el('mirror-device').value) throw Error('Reconnect the selected phone and approve its connection.');
    }
  });
}

async function loadMirrorDevices() {
  const select = el('mirror-device');
  const previous = select.value;
  const transport = el('mirror-transport').value;
  const devices = await invoke('list_acquisition_devices', {transport});
  const authorized = devices.filter(device => device.state === 'device' && (!phoneBinding || (phoneBinding.id === device.id && phoneBinding.transport === transport)));
  select.replaceChildren(new Option('Choose an authorized Android phone', ''));
  select.append(...authorized.map(device => new Option([device.model, device.id].filter(Boolean).join(' · '), device.id)));
  if (authorized.some(device => device.id === previous)) select.value = previous;
  else if (authorized.length === 1) select.value = authorized[0].id;
  el('mirror-state').textContent = authorized.length ? 'Camera requires Android 12 or newer. Audio requires Android 11 or newer.' : transport === 'android' ? 'No authorized USB phone detected. Check USB debugging.' : 'No paired Wi-Fi phone detected. Pair it from My devices first.';
}
el('open-mirror-nav').addEventListener('click', () => openMirrorTool());
el('open-mirror-tool').addEventListener('click', () => openMirrorTool(el('service-android-transport').value));
el('detect-mirror').addEventListener('click', () => run('Checking Android authorization…', loadMirrorDevices));
el('mirror-transport').addEventListener('change', () => {
  el('mirror-profile').value = el('mirror-transport').value === 'android_wireless' ? preferences.wifiQuality : preferences.usbQuality;
  run('Checking Android authorization…', loadMirrorDevices);
});
el('mirror-device').addEventListener('change', controls);
el('start-mirror').addEventListener('click', () => {
  const options = {profile:el('mirror-profile').value, video:el('mirror-video').value, audio:el('mirror-audio').value};
  const camera = options.video !== 'screen';
  const audio = options.audio !== 'off';
  if ((camera || audio) && !window.confirm(`Start live ${camera ? 'camera' : 'screen'} preview${audio ? (options.audio === 'microphone' ? ' with the phone microphone' : ' with device audio') : ''} on the selected phone?`)) return;
  run('Starting scrcpy…', async () => {
    await invoke('mirror_android', {id:el('mirror-device').value, transport:el('mirror-transport').value, options});
    mirrorLive = true;
    el('mirror-state').textContent = 'Live preview opened. Stop it here or close the preview window.';
  });
});
el('stop-mirror').addEventListener('click', () => run('Stopping preview…', async () => {
  await invoke('stop_mirror');
  mirrorLive = false;
  el('mirror-state').textContent = 'Preview stopped.';
}));
setInterval(async () => {
  if (busy || !mirrorLive) return;
  try {
    if (!await invoke('mirror_active')) {
      mirrorLive = false;
      el('mirror-state').textContent = 'Preview closed.';
      controls();
    }
  } catch {}
}, 1500);

function clearChatRecords() {
  chatRecords = null;
  el('record-results').hidden = true;
}
pick('pick-record-file', 'artifact', 'record-file-name', clearChatRecords);
el('record-kind').addEventListener('change', () => { clearChatRecords(); controls(); });
function renderChatRecords() {
  if (!chatRecords) return;
  const report = chatRecords;
  const query = el('record-query').value.toLocaleLowerCase();
  const records = report.records.filter(record => !query ||
    Object.values(record).some(value => String(value ?? '').toLocaleLowerCase().includes(query)));
  const fields = Object.keys(report.records[0] || {});
  const head = document.createElement('thead');
  const row = document.createElement('tr');
  row.append(...fields.map(field => text('th', words(field))));
  head.append(row);
  const body = document.createElement('tbody');
  body.append(...records.slice(0,1000).map(record => {
    const row = document.createElement('tr');
    row.append(...fields.map(field => text('td', record[field] == null ? '' : String(record[field]))));
    return row;
  }));
  el('record-table').replaceChildren(head, body);
  el('record-summary').textContent = `${number.format(Math.min(records.length,1000))} shown of ${number.format(report.records.length)} imported records${report.has_more ? ' · source contains additional records' : ''} · Time format ${report.time_encoding} · Source SHA-256 ${report.source_sha256}`;
  el('record-results').hidden = false;
}
el('record-query').addEventListener('input', renderChatRecords);
el('read-records').addEventListener('click', () => run('Reading the selected export…', async () => {
  clearChatRecords();
  chatRecords = await invoke('inspect_export_records', {kind: el('record-kind').value});
  renderChatRecords();
  return '';
}));
el('save-records').addEventListener('click', () => run('Choose where to save the imported records…', async () => {
  const saved = await invoke('save_report', {kind:'artifact'});
  return saved ? `Saved ${saved}.` : '';
}));
for (const [id, slot, label] of [
  ['pick-chat-backup', 'chat_backup', 'chat-backup-name'],
  ['pick-chat-key', 'chat_key', 'chat-key-name']
]) pick(id, slot, label, () => { el('chat-decryption-result').hidden = true; });
el('decrypt-chat').addEventListener('click', () => run('Decrypting and verifying the supplied WhatsApp backup…', async () => {
  el('chat-decryption-result').hidden = true;
  const result = await invoke('decrypt_whatsapp');
  if (!result) return '';
  clearChatRecords();
  selections.set('artifact', result.selection);
  el('record-file-name').textContent = result.selection.name;
  el('record-kind').value = 'whatsapp_database';
  el('chat-decryption-result').textContent = `Verified SQLite database saved to ${result.database}. Select Read records to inspect a supported WhatsApp schema.`;
  el('chat-decryption-result').hidden = false;
  return 'Backup decrypted and verified.';
}));

let doctorPhones = [];
async function refreshDoctorPhones() {
  const picker = el('doctor-phone');
  const previous = picker.value;
  const transports = phoneBinding ? [phoneBinding.transport] : ['android', 'android_wireless'];
  const results = await Promise.allSettled(transports.filter(t => t.startsWith('android')).map(readAndroidTargets));
  doctorPhones = results.flatMap(result => result.status === 'fulfilled' ? result.value : []);
  picker.replaceChildren(new Option('Choose an authorized phone', ''),
    ...doctorPhones.map(phone => new Option(phone.name + ' · ' + phone.target, phoneKey(phone))));
  if (doctorPhones.some(phone => phoneKey(phone) === previous)) picker.value = previous;
  else if (doctorPhones.length === 1) picker.value = phoneKey(doctorPhones[0]);
  const failed = results.some(result => result.status === 'rejected');
  el('doctor-phone-status').textContent = doctorPhones.length
    ? `${doctorPhones.length} authorized Android ${doctorPhones.length === 1 ? 'phone' : 'phones'}${failed ? ' · One connection check failed' : ''}`
    : failed ? 'Connection check failed. Check ADB and refresh.' : 'No authorized Android phones detected.';
}

el('doctor-refresh-phones').onclick = () => run('Detecting Android phones…', refreshDoctorPhones);
el('doctor-phone').onchange = controls;
el('doctor-scan-phone').onclick = () => {
  const phone = doctorPhones.find(phone => phoneKey(phone) === el('doctor-phone').value);
  if (!phone) return;
  scanPhoneKey = indexDetectedPhone(phone);
  el('scan-source').value = 'phone';
  scanSourceChanged();
  showView('scan');
};
el('doctor-group-scan').onclick = () => openBatch(doctorPhones, 'scan');

el('run-doctor').addEventListener('click', () => run('Checking mobile tools and phone authorization…', async () => {
  doctorReady = false;
  el('doctor-results').hidden = true;
  const diagnosis = await invoke('device_doctor');
  el('doctor-checks').replaceChildren(...diagnosis.checks.map(check => {
    const card = text('article', '', 'card');
    card.append(text('h3', words(check.code)), text('p', check.explanation), text('p', check.next_step, 'muted'));
    return card;
  }));
  el('doctor-helpers').replaceChildren(...diagnosis.helpers.map(helper => {
    const row = document.createElement('tr');
    row.append(text('td', helper.name), text('td', helper.selected || 'Missing'), text('td', helper.alternatives.join('\n') || 'None found'));
    return row;
  }));
  const usb = (diagnosis.usb_presence || []).filter(device => ['Android','iOS'].includes(device.platform));
  el('doctor-usb').textContent = diagnosis.usb_presence_error ||
    (usb.length ? usb.map(phone => `${phone.name} · ${phone.platform}`).join('\n') : 'No recognized mobile USB products reported by the operating system.');
  el('doctor-version').textContent = `${diagnosis.adb_version || 'ADB version unavailable.'}\n\n${diagnosis.scope}`;
  doctorReady = true;
  el('doctor-results').hidden = false;
  return 'Diagnostics complete.';
}));
el('save-doctor').addEventListener('click', () => run('Choose where to save the diagnostic report…', async () => {
  const saved = await invoke('save_report', {kind:'device_doctor'});
  return saved ? `Saved ${saved}.` : '';
}));

function renderCapture() {
  for (const stage of ['before', 'after']) {
    const item = snapshots?.[stage];
    el(`${stage}-capture-state`).textContent = item ? `${item.name} · ${new Date(item.captured_ms).toLocaleString()} · ${number.format(item.entries_count)} entries${item.incomplete ? ' · partial scope' : ''}` : 'No capture saved.';
  }
  controls();
}

async function refreshCaptures() { snapshots = await invoke('capture_status'); renderCapture(); }
pick('pick-capture-source', captureSource, 'capture-source-name', () => {});
el('capture-source-kind').addEventListener('change', () => {
  const image = captureSource() === 'capture_image';
  setSelection(captureSource(), null, 'capture-source-name', image ? 'Choose an existing disk image to begin.' : 'Choose a folder or phone export to begin.');
  el('clone-image').hidden = !canCopy || !image;
  controls();
});
for (const stage of ['before', 'after']) {
  el(`capture-${stage}`).addEventListener('click', () => run(`Taking ${stage} capture…`, async () => {
    if (snapshots?.[stage] && !window.confirm(`Replace the saved ${stage} capture?`)) return;
    const result = await invoke('take_capture', {stage, folder: captureSource() === 'capture_folder'});
    await refreshCaptures();
    return `${stage === 'before' ? 'Before' : 'After'} capture saved.${result.logging_warning ? ` ${result.logging_warning}` : ''}`;
  }));
}
el('compare-saved-captures').addEventListener('click', () => run('Comparing the saved pair…', async () => {
  const result = await invoke('compare_saved');
  showView('compare');
  return renderComparison(result, 'Saved before/after pair');
}));
el('clone-image').addEventListener('click', () => run('Choose a separate physical drive for the clone…', async () => {
  const result = await invoke('clone_image');
  return result ? `Saved image clone ${result.name}. Verified SHA-256 ${result.sha256}.` : '';
}));

function clonePhone(id) {
  return clonePhones.find(phone => el(id).value === `phone:${phone.id}`);
}

function chosenCloneFolders() {
  return [...el('transfer-folders').querySelectorAll('input:checked')].map(box => box.value);
}

function renderTransferChoices() {
  const source = el('transfer-source');
  const target = el('transfer-target');
  const sourcePhone = clonePhone(source.id);
  const targetPhone = clonePhone(target.id);
  const fromExport = source.value === 'export';
  const fromFiles = source.value === 'files';
  const samePhone = sourcePhone && sourcePhone === targetPhone;
  el('transfer-folders').hidden = !sourcePhone;
  el('transfer-export-source').hidden = !fromExport;
  el('transfer-files-source').hidden = !fromFiles;
  el('transfer-picked-summary').textContent = pickedTransferCount
    ? `${number.format(pickedTransferCount)} selected ${pickedTransferCount === 1 ? 'file' : 'files'}`
    : 'Choose the files you want to copy.';
  el('transfer-selection').hidden = !fromExport || cloneList === null;
  el('transfer-source-art').replaceChildren(sourcePhone ? productArt(presentPhone({...sourcePhone, transport:'android'})) : menuIcon( fromExport ? 'files' : fromFiles ? 'computer' : 'select'));
  el('transfer-target-art').replaceChildren(targetPhone ? productArt(presentPhone({...targetPhone, transport:'android'})) : menuIcon( target.value === 'computer' ? 'computer' : 'select'));
  el('flip-transfer').hidden = !(sourcePhone && targetPhone && !samePhone);
  el('transfer-source-state').textContent = sourcePhone ? 'Android phone · USB connected'
    : fromFiles ? 'Files on this computer' : fromExport ? 'Saved export on this computer' : 'Select a phone, files, or a folder.';
  el('transfer-target-state').textContent = samePhone ? 'Choose a different phone.'
    : targetPhone ? 'The archive will appear in the phone’s Downloads.'
    : target.value === 'computer' ? 'Choose a save location when you start.' : 'Select a receiving phone or this computer.';
  el('transfer-selection-note').hidden = fromFiles;
  el('transfer-selection-note').textContent = sourcePhone ? 'Select the shared folders to copy.'
    : fromExport ? 'Use Review files to choose individual items from the folder.' : 'Choose a source above to select files.';
  el('start-transfer').textContent = targetPhone ? 'Send archive to phone' : 'Save archive';
  controls();
}

async function refreshClonePhones() {
  const source = el('transfer-source');
  const target = el('transfer-target');
  const previousSource = source.value;
  const previousTarget = target.value;
  let devices = [];
  let failure = '';
  try {
    devices = await invoke('list_acquisition_devices', {transport:'android'});
  } catch (error) {
    failure = typeof error === 'string' ? error : error.message;
  }
  clonePhonesLoaded = true;
  clonePhones = devices.filter(phone => phone.state === 'device');
  const add = (select, placeholder, ...alternates) => {
    select.replaceChildren(new Option(placeholder, ''), ...alternates, ...devices.map(phone => {
      const name = modelIdentity(phone.model)?.label || phone.model?.replaceAll('_', ' ') || 'Android phone';
      const details = phone.state === 'device' ? phone.id : `${phone.id} · ${words(phone.state)}`;
      const option = new Option(`${name} · ${details}`, `phone:${phone.id}`);
      option.disabled = phone.state !== 'device';
      return option;
    }));
  };
  add(source, 'Choose a source', new Option('Local export folder', 'export'), new Option('Selected computer files', 'files'));
  add(target, 'Choose a destination', new Option('Save archive to this computer', 'computer'));
  const restore = (select, previous) => {
    if ([...select.options].some(option => option.value === previous && !option.disabled)) select.value = previous;
  };
  restore(source, previousSource);
  restore(target, previousTarget);
  if (pendingCloneSource) {
    restore(source, `phone:${pendingCloneSource}`);
    pendingCloneSource = null;
  } else if (!previousSource && clonePhones.length === 1) source.value = `phone:${clonePhones[0].id}`;
  const connected = clonePhones.length;
  const guidance = connected === 1 ? ' Connect a second phone for device-to-device transfer.' : '';
  el('transfer-phone-status').textContent = failure || (connected
    ? `${number.format(connected)} authorized USB ${connected === 1 ? 'phone' : 'phones'}.${guidance}`
    : 'Unlock the phones, approve USB debugging, then refresh. You can also use a local export folder.');
  renderTransferChoices();
}

el('refresh-transfer-phones').addEventListener('click', () => run('Detecting Android USB phones…', refreshClonePhones));
for (const id of ['transfer-source', 'transfer-target']) {
  el(id).addEventListener('change', () => {
    el('transfer-result-card').hidden = true;
    renderTransferChoices();
  });
}
el('transfer-folders').addEventListener('change', controls);
el('flip-transfer').addEventListener('click', () => {
  const source = el('transfer-source');
  const target = el('transfer-target');
  [source.value, target.value] = [target.value, source.value];
  el('transfer-result-card').hidden = true;
  renderTransferChoices();
});
pick('pick-transfer', 'transfer', 'transfer-name', () => {
  el('transfer-result-card').hidden = true;
  cloneList = null;
  cloneSelection.clear();
  renderTransferChoices();
});

function selectQuickTransfer(phone, dropped = null) {
  if (phone && (!readyPhone(phone) || phone.transport !== 'android')) return;
  run('Selecting files to transfer…', async () => {
    const count = await invoke('pick_transfer_files', {dropped});
    if (count == null) return;
    pickedTransferCount = count;
    if (phone) {
      await refreshClonePhones();
      el('transfer-target').value = clonePhones.some(device => device.id === phone.target) ? `phone:${phone.target}` : '';
      showView('transfer');
    }
    el('transfer-source').value = 'files';
    el('transfer-result-card').hidden = true;
    renderTransferChoices();
  });
}

el('pick-transfer-files').addEventListener('click', () => selectQuickTransfer(null));

const dropEvents = window.__TAURI__?.event;
if (dropEvents) {
  dropEvents.listen('tauri://drag-drop', ({payload}) => {
    const button = el('phone-drop-target');
    if (busy || el('my-devices').hidden || button.hidden || !payload?.paths?.length || !payload.position) return;
    const bounds = button.closest('.phone-device-illustration').getBoundingClientRect();
    const x = payload.position.x / window.devicePixelRatio;
    const y = payload.position.y / window.devicePixelRatio;
    if (x >= bounds.left && x <= bounds.right && y >= bounds.top && y <= bounds.bottom) {
      selectQuickTransfer(currentPhone(), payload.paths);
    }
  }).then(() => { el('phone-drop-target').querySelector('small').hidden = false; }).catch(() => {});
}

el('encrypt-transfer').addEventListener('change', () => {
  const enabled = el('encrypt-transfer').checked;
  el('transfer-password-fields').hidden = !enabled;
  if (enabled) el('password').focus();
  else {
    el('password').value = '';
    el('confirm-password').value = '';
  }
});

el('start-transfer').addEventListener('click', () => {
  const target = clonePhone('transfer-target');
  const phone = clonePhone('transfer-source');
  const from = phone
    ? {kind:'android', id:phone.id, folders:chosenCloneFolders()}
    : el('transfer-source').value === 'files' ? {kind:'files'} : {kind:'export', selection:cloneList === null ? null : [...cloneSelection]};
  run(target ? 'Creating and transferring the archive…' : 'Preparing the archive…', async () => {
    const encrypt = el('encrypt-transfer').checked;
    const password = encrypt ? el('password').value : '';
    if (password !== el('confirm-password').value) throw Error('The passphrases do not match.');
    if (encrypt && !/^[ -~]{12,128}$/.test(password)) throw Error('Enter a passphrase of 12–128 printable ASCII characters.');
    const protection = password ? 'an encrypted' : 'an unencrypted';
    if (target && !window.confirm(`Send ${protection} archive to ${target.model?.replaceAll('_', ' ') || 'Android phone'} (${target.id})?`)) return;
    if (!target && !password && !window.confirm('Save an unencrypted archive? Anyone with access to the archive can read its files.')) return;
    el('password').value = '';
    el('confirm-password').value = '';
    el('transfer-result-card').hidden = true;
    const result = await invoke('create_transfer', {source:from, target:target?.id || null, password});
    if (!result) return;
    const missing = result.unavailable_folders.length ? ` Unavailable folders: ${result.unavailable_folders.join(', ')}.` : '';
    el('transfer-result-title').textContent = result.delivery ? 'Archive delivered and verified' : 'Archive saved';
    const unencrypted = result.backup.format === 'OMNIBK00';
    el('transfer-result').textContent = `${number.format(result.backup.files)} files · ${size(result.backup.archive_bytes)} ${unencrypted ? 'unencrypted' : 'encrypted'} archive.${missing}`;
    el('transfer-result-path').textContent = result.delivery ? result.path.replace(/^\/sdcard\/Download\//, 'Downloads / ') : result.path;
    const restoreHelp = result.delivery
      ? 'On the target, choose this archive from Downloads in the OmniRecovery companion and select Verify and restore files.'
      : 'Copy the archive to the receiving Android phone and open it in the OmniRecovery companion.';
    el('transfer-result-next').textContent = restoreHelp + (unencrypted ? ' Use companion 0.3.10 or newer and leave the passphrase blank.' : ' Enter the same passphrase to restore it.');
    el('transfer-result-card').hidden = false;
  });
});

function renderCloneSelection() {
  el('transfer-selection-summary').textContent = `${number.format(cloneSelection.size)} selected out of ${number.format(cloneList.entries.length)}. ${cloneList.entries.length > 400 ? 'Showing first 400.' : ''}${cloneList.limit_reached ? ' Catalogue limit reached.' : ''}`;
  el('toggle-transfer-selection').textContent = cloneSelection.size === cloneList.entries.length ? 'Clear selection' : 'Select all';
  controls();
}

function renderCloneList() {
  el('transfer-rows').replaceChildren(...cloneList.entries.slice(0, 400).map((entry, index) => {
    const row = document.createElement('tr');
    const toggle = document.createElement('input');
    toggle.type = 'checkbox';
    toggle.checked = cloneSelection.has(index);
    toggle.setAttribute('aria-label', `Copy ${entry.path}`);
    toggle.addEventListener('change', () => {
      if (toggle.checked) cloneSelection.add(index);
      else cloneSelection.delete(index);
      renderCloneSelection();
    });
    const first = document.createElement('td');
    first.append(toggle);
    row.append(first, text('td', entry.path), text('td', catalogueNames[entry.category]));
    return row;
  }));
  el('transfer-selection').hidden = false;
  renderCloneSelection();
}

el('review-transfer-files').addEventListener('click', () => run('Reading the phone export catalogue…', async () => {
  cloneList = await invoke('scan_catalogue', {slot: 'transfer', categories: [], query: ''});
  cloneSelection = new Set(cloneList.entries.map((_, index) => index));
  renderCloneList();
  return 'Select the files to clone.';
}));
el('toggle-transfer-selection').addEventListener('click', () => {
  if (!cloneList) return;
  cloneSelection = cloneSelection.size === cloneList.entries.length ? new Set() : new Set(cloneList.entries.map((_, index) => index));
  renderCloneList();
});

function showEvidenceReport(kind, title, fields) {
  evidenceReportKind = kind;
  el('evidence-report-title').textContent = title;
  describe('evidence-detail', fields);
  el('evidence-output').hidden = false;
}

const caseReference = () => el('case-reference').value.trim();
pick('pick-evidence', 'evidence', 'evidence-name', () => {
  el('fat-results').hidden = true;
  el('fat-entry').replaceChildren();
  el('tsk-recovery-entry').replaceChildren();
  tskListing = null;
  el('evidence-output').hidden = true;
  el('external-forensic-result').hidden = true;
  el('tsk-recovery').hidden = true;
  el('tsk-recovered-path').hidden = true;
});
el('verify-evidence').addEventListener('click', () => run('Verifying the selected evidence file…', async () => {
  el('evidence-output').hidden = true;
  const result = await invoke('verify_evidence', {expected: el('evidence-sha').value.trim(), caseReference: caseReference()});
  showEvidenceReport('evidence', 'Verification report', [['Case reference', result.case_reference || 'Unspecified'], ['File', result.source], ['Bytes', size(result.bytes)], ['Read passes', result.verified_passes], ['Reference match', result.matches_reference === null ? 'No reference supplied' : result.matches_reference ? 'Matched' : 'Mismatch'], ['SHA-256', result.sha256, true]]);
  return result.logging_warning || 'Verification finished.';
}));

el('scan-evidence').addEventListener('click', () => run('Scanning the selected evidence image…', async () => {
  el('evidence-output').hidden = true;
  const result = await invoke('scan_evidence', {caseReference: caseReference(), offset: readBound('evidence-offset', 0), length: readBound('evidence-length', null), media: el('evidence-media').value || null});
  showEvidenceReport('forensic_scan', 'Forensic scan report', [
    ['Case reference', result.case_reference || 'Unspecified'], ['Container', words(result.container)],
    ['Byte offset', number.format(result.selected_range.offset)], ['Scope', size(result.selected_range.length)],
    ['Observed bytes scanned', size(result.observed_bytes_scanned)], ['Sparse bytes skipped', size(result.fill_bytes_skipped + result.unspecified_bytes_skipped)],
    ['Observed range coverage', result.observed_ranges_fully_scanned ? 'Complete' : 'Partial'], ['Media filter', result.media_filter?.toUpperCase() || 'All supported media'],
    ['Validated findings', number.format(result.findings.length)], ['Rejected candidates', number.format(result.rejected.length)],
    ['Decode-verified', number.format(result.triage.decode_verified)], ['Container-verified', number.format(result.triage.container_verified)],
    ['Cut short at a source boundary', number.format(result.triage.needs_more_source)], ['Exceeded validation limits', number.format(result.triage.validation_limited)],
    ['Elapsed', `${number.format(result.elapsed_ms)} ms`], ['Source SHA-256', result.source_sha256, true],
  ]);
  return result.logging_warning || 'Forensic scan finished. Export the report for individual findings.';
}));

el('clone-evidence').addEventListener('click', () => run('Choose a separate physical drive for the clone…', async () => {
  el('evidence-output').hidden = true;
  const result = await invoke('clone_evidence', {caseReference: caseReference()});
  if (result.status === 'cancelled') return result.logging_warning || '';
  showEvidenceReport('evidence_clone', 'Image clone report', [
    ['Case reference', result.case_reference || 'Unspecified'], ['Output file', result.name], ['Bytes copied', size(result.bytes)],
    ['Readback verification', result.readback_verified ? 'Passed' : 'Unavailable'], ['Elapsed', `${number.format(result.elapsed_ms)} ms`], ['SHA-256', result.sha256, true],
  ]);
  return result.logging_warning || 'Clone saved and verified.';
}));

el('save-evidence-report').addEventListener('click', () => run('Choose where to export the report…', async () => {
  const name = await invoke('save_report', {kind: evidenceReportKind});
  return name ? `Saved ${name}.` : '';
}));

pick('pick-security', 'security', 'security-name', () => { el('security-output').hidden = true; });
for (const [id, log] of [['scan-sample', false], ['scan-security-log', true]]) {
  el(id).addEventListener('click', () => run(log ? 'Checking log indicators…' : 'Running the local malware scanner…', async () => {
    el('security-output').hidden = true;
    const result = await invoke('security_scan', {log});
    describe('security-detail', [['Engine', words(result.engine)], ['Result', words(result.result)], ['SHA-256', result.sha256, true]]);
    el('security-indicators').hidden = result.indicators.length === 0;
    el('security-rows').replaceChildren(...result.indicators.map(item => {
      const row = document.createElement('tr');
      row.append(text('td', item.line), text('td', words(item.kind)));
      return row;
    }));
    el('security-output').hidden = false;
    return result.logging_warning || 'Local analysis finished.';
  }));
}

async function refreshLogs() {
  activeLog = null;
  el('log-detail').hidden = true;
  const logs = await invoke('activity_logs', {trash: inTrash()});
  el('logs-empty').hidden = logs.length > 0;
  el('log-rows').replaceChildren(...logs.map(log => {
    const row = document.createElement('tr');
    const cell = document.createElement('td');
    const button = text('button', words(log.operation));
    button.dataset.action = '';
    button.addEventListener('click', () => {
      activeLog = log;
      el('log-json').textContent = JSON.stringify(log, null, 2);
      el('move-log').textContent = inTrash() ? 'Restore log' : 'Delete log';
      el('log-detail').hidden = false;
      controls();
    });
    cell.append(button);
    row.append(cell, text('td', new Date(log.started_ms).toLocaleString()), text('td', words(log.outcome)));
    return row;
  }));
}
el('refresh-logs').addEventListener('click', () => run('Loading scan logs…', refreshLogs));
el('log-view').addEventListener('change', () => run('Loading scan logs…', refreshLogs));
el('move-log').addEventListener('click', () => run('Updating the activity log…', async () => {
  const trash = inTrash();
  if (!trash && !window.confirm('Move this activity log to Deleted logs?')) return;
  await invoke('move_activity_log', {id: activeLog.id, fromTrash: trash});
  await refreshLogs();
  return trash ? 'Activity log restored.' : 'Activity log moved to Deleted logs.';
}));
el('export-log').addEventListener('click', () => run('Choose where to export the activity log…', async () => {
  const name = await invoke('export_activity_log', {id: activeLog.id, trash: inTrash()});
  return name ? `Exported ${name}.` : '';
}));

for (const id of ['sanitize-disk', 'sanitize-goal']) {
  el(id).addEventListener('change', () => { el('sanitize-output').hidden = true; controls(); });
}
el('sanitize-phone').addEventListener('change', controls);
el('save-phone-wipe-plan').addEventListener('click', () => run('Preparing a phone wipe plan…', async () => {
  const caseName = el('sanitize-phone-case').value.trim();
  if (!caseName) throw Error('Enter a case reference.');
  const saved = await invoke('phone_wipe_plan', {case:caseName, id:el('sanitize-phone').value});
  return saved ? `Saved ${saved}. The phone was not changed.` : '';
}));
el('make-sanitize-plan').addEventListener('click', () => run('Preparing a device-specific plan…', async () => {
  const result = await invoke('sanitize_plan', {id: el('sanitize-disk').value, goal: el('sanitize-goal').value});
  describe('sanitize-detail', [['Target', `${result.model} · ${result.device_id}`], ['Goal', words(result.goal)], ['Method guidance', result.method_guidance, true], ['Verification', result.verification, true], ['Approval', result.approval, true]]);
  el('sanitize-output').hidden = false;
  return 'Plan prepared for review.';
}));

for (const [id, kind] of [['save-catalogue-report', 'catalogue'], ['save-security-report', 'security'], ['save-sanitize-report', 'sanitize']]) {
  el(id).addEventListener('click', () => run('Choose where to export the report…', async () => {
    const name = await invoke('save_report', {kind});
    return name ? `Saved ${name}.` : '';
  }));
}

for (const part of ['export', 'checkout', 'python']) {
  pick(`pick-leapp-${part}`, `leapp_${part}`, `leapp-${part}-name`, () => {
    el('external-forensic-result').hidden = true;
  });
}

function showExternalReport(result, title) {
  if (!result) return '';
  el('external-forensic-title').textContent = title;
  el('external-forensic-location').textContent = `${number.format(result.files)} verified report files · ${result.output}`;
  const preview = el('external-forensic-preview');
  preview.hidden = typeof result.preview !== 'string';
  preview.textContent = result.preview || 'No deleted entries reported.';
  el('external-forensic-result').hidden = false;
  el('external-forensic-result').scrollIntoView({block:'nearest'});
  return 'Report saved.';
}

el('fat-offset').addEventListener('input', () => {
  el('fat-results').hidden = true;
  el('fat-entry').replaceChildren();
});
el('list-fat').addEventListener('click', () => run('Examining FAT32 directory entries…', async () => {
  el('fat-results').hidden = true;
  const result = await invoke('list_fat_candidates',{offset:readBound('fat-offset',0)});
  el('fat-count').textContent = number.format(result.candidates.length) + ' eligible entries';
  el('fat-entry').replaceChildren(...result.candidates.map(item => new Option(item.observed_short_name + ' · ' + size(item.length), item.directory_entry_offset)));
  el('fat-results').hidden = false;
  showEvidenceReport('fat_listing','FAT32 candidate report',[['Source SHA-256',result.source_sha256,true],['Interpretation',result.interpretation,true],['Eligible entries',number.format(result.candidates.length)]]);
  return result.logging_warning || '';
}));
el('save-fat').addEventListener('click', () => run('Saving FAT32 candidate…', async () => {
  const result = await invoke('recover_fat_candidate',{entry:Number(el('fat-entry').value)});
  return result ? 'Saved ' + result.output + ' · SHA-256 ' + result.sha256 : '';
}));
el('run-timeline').addEventListener('click', () => run('Reading filesystem metadata timestamps…', async () =>
  showExternalReport(await invoke('filesystem_timeline',{offset:readBound('tsk-offset',0), sectorSize:Number(el('tsk-sector').value)}),'Filesystem timeline · bodyfile')
));
let tskListing = null;
el('run-tsk').addEventListener('click', () => run('Scanning the selected image for deleted entries…', async () => {
  const offset = el('tsk-offset').value.trim();
  const sectorOffset = Number(offset || 0);
  if (!/^\d*$/.test(offset) || !Number.isSafeInteger(sectorOffset)) throw Error('Enter a valid nonnegative filesystem start sector.');
  el('external-forensic-result').hidden = true;
  el('tsk-recovery').hidden = true;
  el('tsk-recovered-path').hidden = true;
  const sectorSize = Number(el('tsk-sector').value);
  const result = await invoke('list_deleted_evidence', {sectorOffset, sectorSize});
  if (result?.entries?.length) {
    tskListing = {sectorOffset, sectorSize, sourceSha256:result.source_sha256};
    el('tsk-recovery-entry').replaceChildren(...result.entries.map(entry => new Option(`${entry.path} · ${entry.address}`, entry.address)));
    el('tsk-recovery').hidden = false;
  }
  return showExternalReport(result, 'Deleted filesystem entries');
}));

el('recover-tsk').addEventListener('click', () => run('Recovering the selected deleted-file candidate…', async () => {
  if (!tskListing) return '';
  const result = await invoke('recover_deleted_evidence', {...tskListing, address:el('tsk-recovery-entry').value});
  if (!result) return '';
  el('tsk-recovered-path').textContent = `Candidate saved to ${result.recovered}`;
  el('tsk-recovered-path').hidden = false;
  return 'Recovered candidate saved.';
}));

function syncImageEngine() {
  const tool = el('image-engine').value;
  const details = imageEngineDetails[tool];
  const available = forensicHelpers.get(tool) ?? forensicHelpers.get(tool + '_win');
  const supportsRules = tool === 'foremost' || tool === 'scalpel';
  const custom = supportsRules && el('image-rule-mode').value === 'custom';
  const config = selections.get(tool + '_config');
  el('image-engine').disabled = busy;
  el('image-rule-mode').disabled = busy;
  el('image-engine-purpose').textContent = details[1];
  el('image-rules').hidden = !supportsRules;
  el('image-rule-picker').hidden = !custom;
  el('carver-config-name').textContent = config?.name || 'Choose a trusted rules file.';
  el('image-engine-status').textContent = available === false
    ? 'Install ' + tool + ' on this computer, then check installation again.'
    : !selections.has('evidence') ? 'Choose a raw image under Evidence source.' : '';
  el('run-image-engine').textContent = details[0];
  el('run-image-engine').disabled = busy || available === false || !selections.has('evidence') || (custom && !config);
}
el('image-engine').addEventListener('change', () => {
  el('external-forensic-result').hidden = true;
  el('image-rule-mode').value = 'default';
  controls();
});
el('image-rule-mode').addEventListener('change', controls);
pick('pick-carver-config', () => el('image-engine').value + '_config', 'carver-config-name', controls);
el('run-image-engine').addEventListener('click', () => {
  const tool = el('image-engine').value;
  const customRules = !el('image-rule-picker').hidden;
  run('Running ' + tool + '…', async () => {
    el('external-forensic-result').hidden = true;
    return showExternalReport(await invoke('analyze_image', {tool, customRules}), el('image-engine').selectedOptions[0].textContent);
  });
});
el('autopsy-copy').addEventListener('click', () => run('Preparing the verified image for Autopsy…', async () => {
  el('external-forensic-result').hidden = true;
  return showExternalReport(await invoke('analyze_image', {tool:'autopsy_copy'}), 'Autopsy working copy');
}));

function selectedPortableParser() {
  return el('leapp-mode').value === 'android' ? 'aleapp' : 'ileapp';
}
function syncPortablePack() {
  const panel = el('portable-parser-panel');
  panel.hidden = !portablePack?.supported;
  if (panel.hidden) return;
  const engine = selectedPortableParser();
  const installed = portablePack[engine];
  const name = engine === 'aleapp' ? 'ALEAPP' : 'iLEAPP';
  el('open-portable-parser').disabled = busy || !installed;
  el('open-portable-parser').textContent = 'Open ' + name;
  el('portable-parser-status').textContent = installed
    ? 'Choose an export and report destination in the ' + name + ' window.'
    : 'Extract the OmniRecovery Windows mobile parser pack beside OmniRecovery.exe, then check again.';
}
async function refreshPortablePack() {
  try { portablePack = await invoke('portable_parser_status'); } catch { portablePack = null; }
  syncPortablePack();
}
el('leapp-mode').addEventListener('change', syncPortablePack);
el('check-portable-pack').addEventListener('click', refreshPortablePack);
el('open-portable-parser').addEventListener('click', () => run('Checking the parser and opening its window…', async () => {
  const opened = await invoke('launch_portable_parser', {parser:selectedPortableParser()});
  return opened.logging_warning || 'Parser launched.';
}));
async function refreshHelpers() {
  try {
    const helpers = await invoke('forensic_tool_status');
    forensicHelpers = new Map(helpers);
    el('helper-list').textContent = helpers.map(([name, found]) => name + (found ? ' · found' : ' · missing')).join('  /  ');
  } catch {
    forensicHelpers.clear();
    el('helper-list').textContent = 'Helper availability could not be checked.';
  }
  syncImageEngine();
}
el('refresh-helper-list').addEventListener('click',refreshHelpers);
el('check-image-helpers').addEventListener('click',refreshHelpers);
for (const button of document.querySelectorAll('[data-record-route]')) {
  button.addEventListener('click', () => {
    el('record-kind').value = button.dataset.recordRoute;
    clearChatRecords();
    showView('records-review');
    el('record-kind').focus();
    controls();
  });
}
el('keyword-text').addEventListener('input',controls);
el('run-keyword').addEventListener('click', () => run('Searching evidence…', async () => {
  el('evidence-output').hidden = true;
  const result = await invoke('search_evidence',{query:el('keyword-text').value,utf16:el('keyword-encoding').value === 'UTF-16LE',caseReference:caseReference()});
  showEvidenceReport('keyword_search','Keyword search report',[
    ['Source',result.source,true],['Search text',result.query],['Encoding',result.encoding],['Bytes examined',number.format(result.bytes_examined)],
    ['Matches',number.format(result.matches)],['Byte offsets (first 1,000)',result.offsets.join(', ') || 'None',true],['Source SHA-256',result.source_sha256,true]
  ]);
  el('evidence-output').scrollIntoView({block:'nearest'});
  return result.logging_warning || 'Keyword search finished.';
}));
el('run-memory').addEventListener('click', () => run('Examining the memory image…', async () => {
  el('external-forensic-result').hidden = true;
  return showExternalReport(await invoke('examine_memory',{platform:el('memory-os').value}),'Volatility process report');
}));

el('run-leapp').addEventListener('click', () => run('Analyzing the selected phone export…', async () => {
  el('external-forensic-result').hidden = true;
  return showExternalReport(await invoke('analyze_phone_artifacts', {
    mode:el('leapp-mode').value, scriptSha256:el('leapp-digest').value.trim(),
  }), 'Mobile artifact reports');
}));

pick('pick-fqlite', 'fqlite_report', 'fqlite-name', () => { el('external-forensic-result').hidden = true; });
el('run-fqlite').addEventListener('click', () => run('Importing the selected FQLite report…', async () => {
  el('external-forensic-result').hidden = true;
  return showExternalReport(await invoke('import_fqlite'), 'FQLite CASE report');
}));

document.addEventListener('view-changed', ({detail}) => {
  if (detail !== 'my-devices' && liveSession) stopPhoneScreen();
  if (detail !== 'live-screen' && enlargedSession) pauseEnlarged();
  if (detail === 'capture') syncAcquisitionSource();
  if (detail === 'forensics') { showAnalysisPanel(activeAnalysis); refreshHelpers(); refreshPortablePack(); }
  if (busy) return;
  if (detail === 'toolbox' && !phonesLoaded) run('Checking connected phones…', loadPhones);
  if (detail === 'my-devices') {
    renderPhones();
    if (phoneBinding ? !boundInventoryLoaded : !phonesLoaded && phoneMode === 'usb') {
      run('Checking connected phones…', loadPhones);
    }
  } else {
    el('phone-sidebar').querySelectorAll('[aria-current]').forEach(item => item.removeAttribute('aria-current'));
    el('phone-sidebar').querySelectorAll('.phone-sidebar-category').forEach(item => item.remove());
    el('wifi-pair-code').value = '';
  }
  if (detail === 'transfer' && (!clonePhonesLoaded || pendingCloneSource)) run('Detecting Android USB phones…', refreshClonePhones);
  if (detail === 'device-doctor') run('Detecting Android phones…', refreshDoctorPhones);
  if (detail === 'service-android') run('Checking Android connections…', refreshAndroidService);
  if (detail === 'mirror' && !el('mirror-device').value) run('Checking Android authorization…', loadMirrorDevices);
  if ((detail === 'devices' || detail === 'sanitize') && !deviceList) run('Reading connected devices…', updateDevices);
  if (detail === 'capture') run('Loading capture workspace…', async () => {
    await refreshCaptures();
    if (!el('capture-panel-device').hidden && !el('acquisition-device').value &&
        el('acquisition-transport').value) {
      await detectAcquisitionDevices();
    }
  });
  if (detail === 'logs') run('Loading scan logs…', refreshLogs);
});

invoke('media_saving_available').then(available => {
  canCopy = available;
  el('clone-evidence').hidden = !available;
  el('clone-image').hidden = !available || captureSource() !== 'capture_image';
}).catch(() => {});
controls();

invoke('tool_startup').then(tool => {
  if (!tool) { showView('toolbox'); return; }
  if (tool.phone) {
    phoneBinding = tool.phone;
    if (tool.view === 'mirror') {
      el('mirror-transport').value = phoneBinding.transport;
      el('mirror-profile').value = phoneBinding.transport === 'android_wireless' ? preferences.wifiQuality : preferences.usbQuality;
    }
    phoneMode = phoneBinding.transport === 'android_wireless' ? 'wireless' : 'usb';
    el('acquisition-transport').value = phoneBinding.transport;
    el('acquisition-scope-label').hidden = phoneBinding.transport === 'ios';
  } else if (tool.view === 'mirror' && tool.scan_source) {
    el('mirror-transport').value = tool.scan_source;
    el('mirror-profile').value = tool.scan_source === 'android_wireless' ? preferences.wifiQuality : preferences.usbQuality;
  } else if (tool.scan_source) {
    el('scan-source').value = tool.scan_source;
    scanSourceChanged();
  }
  showView(tool.view);
  if(tool.view==='live-screen' && phoneBinding){
    document.body.classList.add('enlarged-view');
    el('live-window-device').textContent=words(phoneBinding.transport)+' · ID ending '+phoneBinding.id.slice(-6);
    startEnlarged();
  }
  if (tool.view === 'phone-files' && tool.phone_category) loadPhoneFiles(tool.phone_category);
}).catch(error => status(typeof error === 'string' ? error : error.message, 'error'));

const terminalHistory = new Map();
let terminalTarget = null;
async function openTerminal(phone) {
  terminalTarget = phone;
  const dialog = el('terminal-dialog');
  el('terminal-device').textContent = phone.name + ' · ' + phone.target;
  el('terminal-transcript').textContent = terminalHistory.get(phoneKey(phone)) || '';
  el('terminal-input').value = '';
  el('terminal-commands').replaceChildren();
  el('terminal-presets').replaceChildren();
  dialog.showModal();
  try {
    const commands = await invoke('terminal_menu', {transport:phone.transport});
    if (terminalTarget !== phone || !dialog.open) return;
    el('terminal-commands').replaceChildren(...commands.map(command => new Option(command)));
    for (const command of commands.slice(0,5)) {
      const button = text('button',command);
      button.type = 'button';
      button.onclick = () => { el('terminal-input').value=command; el('terminal-input').focus(); };
      el('terminal-presets').append(button);
    }
  } catch (error) { el('terminal-transcript').textContent = String(error); }
}
el('terminal-close').onclick = () => el('terminal-dialog').close();
el('terminal-form').addEventListener('submit',async event=>{
  event.preventDefault();
  const phone=terminalTarget, command=el('terminal-input').value.trim();
  if (!phone || !command || el('terminal-run').disabled) return;
  el('terminal-run').disabled=true;
  const key=phoneKey(phone), stamp=new Date().toISOString();
  let output;
  try {
    const report=await invoke('device_terminal',{transport:phone.transport,id:phone.target,command});
    output=report.output+(report.logging_warning?'\n'+report.logging_warning:'');
  } catch(error) { output=String(error); }
  const history=((terminalHistory.get(key)||'')+'\n'+stamp+'  $ '+command+'\n'+output+'\n').slice(-64000);
  terminalHistory.set(key,history);
  if(terminalTarget===phone){
    el('terminal-transcript').textContent=history;
    el('terminal-transcript').scrollTop=el('terminal-transcript').scrollHeight;
  }
  el('terminal-run').disabled=false;
});

let batchCandidates = null;
function renderBatchPhones() {
  const box=el('batch-phones');
  const checked=new Set(Array.from(box.querySelectorAll(':checked'), input=>input.value));
  const backup=el('batch-operation').value==='backup';
  const phones=(batchCandidates || [...usbPhones,...wirelessPhones]).filter(phone=>matchesPhoneBinding(phone) && readyPhone(phone) && (phone.transport.startsWith('android') || (backup && phone.transport==='ios')));
  box.replaceChildren();
  for(const phone of phones){
    const label=document.createElement('label'), input=document.createElement('input');
    input.type='checkbox'; input.value=phoneKey(phone); input.checked=checked.has(input.value);
    label.append(input,document.createTextNode(phone.name+' · '+phone.transport+' · '+phone.target));
    box.append(label);
  }
  if(!phones.length) box.textContent='No authorized devices available for this operation.';
}
function openBatch(phones = null, operation = null) {
  batchCandidates = phones;
  if (operation) el('batch-operation').value = operation;
  el('batch-phones').replaceChildren();
  renderBatchPhones();
  el('batch-dialog').showModal();
}
el('batch-open').onclick=()=>openBatch();
el('batch-operation').onchange=renderBatchPhones;
el('batch-close').onclick=()=>el('batch-dialog').close();
el('batch-run').onclick=async()=>{
  const phones=Array.from(el('batch-phones').querySelectorAll(':checked'),input=>{
    const [transport,id,model]=JSON.parse(input.value);return {transport,id,model};
  });
  const result=el('batch-result');
  if(!phones.length){result.textContent='Select at least one device.';return;}
  for(const id of ['batch-run','batch-operation','batch-selection'])el(id).disabled=true;
  result.textContent='Choose a destination. Up to two devices run at once.';
  try{
    const group=await invoke('batch_devices',{phones,operation:el('batch-operation').value});
    result.replaceChildren();
    if(!group){result.textContent='Destination selection cancelled.';return;}
    result.append(text('p',group.output));
    for(const p of group.devices)result.append(text('p',(p.model||p.id)+' · '+p.id+' · '+p.status+' · '+(p.error||p.folder)));
  }catch(error){result.textContent=String(error);}
  finally{for(const id of ['batch-run','batch-operation','batch-selection'])el(id).disabled=false;}
};

el('home-chat-form').onsubmit = event => {
  event.preventDefault();
  if (busy) return;
  el('composer-open').click();
  if (!el('composer-dialog').open) return;
  const draft = el('home-chat-message');
  if (draft.value.trim()) {
    const message = el('composer-message');
    message.value = draft.value.trim();
    message.dispatchEvent(new Event('input', {bubbles:true}));
    draft.value = '';
  }
  el('composer-message').focus();
};
el('home-models').onclick = () => { if (!busy) window.openModelManager(); };
