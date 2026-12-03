'use strict';

const historyDialog = el('android-history-dialog');
const historyStatus = el('android-history-status');
const historyReceipt = el('android-history-receipt');
let historyPhone;
const defaultGalleryRegion = 'Android/data/com.coloros.gallery3d/cache/imgcache.0';
for (const name of ['imgcache','screennailcache','tilecache'])
  for (const region of [0,1])
    el('gallery-paths').append(new Option('ColorOS · ' + name + ' · Region ' + region,
      'Android/data/com.coloros.gallery3d/cache/' + name + '.' + region));

function clearAndroidHistory() {
  historyReceipt.hidden = true;
  historyStatus.textContent = '';
  el('android-history-warnings').hidden = true;
  el('android-history-rows').hidden = true;
  el('android-history-rows').open = false;
}

function openAndroidMediaHistory(phone) {
  if (busy || historyDialog.open) return;
  historyPhone = phone && agentPhones().find(p => phoneKey(p) === phoneKey(phone));
  el('gallery-live').hidden = !historyPhone;
  el('gallery-region').value = defaultGalleryRegion;
  el('android-history-source').textContent = historyPhone
    ? historyPhone.name + ' · ' + (historyPhone.transport === 'android' ? 'USB' : 'Paired Wi-Fi')
    : phone ? 'Choose files previously acquired from ' + phone.name + '.'
    : 'Use MediaStore files previously acquired from an Android device.';
  el('android-history-progress').hidden = true;
  clearAndroidHistory();
  historyDialog.showModal();
}

function androidHistoryButton(phone) {
  return phoneCategoryButton('logs','Recover Android media history','Inspect a copied MediaStore database and WAL',() => openAndroidMediaHistory(phone));
}

el('scan-android-history').onclick = () => openAndroidMediaHistory(sourceSlot() === 'phone' ? agentPhones().find(p => phoneKey(p) === scanPhoneKey) : null);
el('android-history-close').onclick = () => historyDialog.close();
historyDialog.addEventListener('cancel', event => { if (busy) event.preventDefault(); });

function showAndroidHistory(report) {
  const count = number.format(report.recovered);
  historyStatus.textContent = (report.partial ? 'Partial scan. ' : 'Scan finished. ') + count +
    (report.recovered === 1 ? ' historical record is' : ' historical records are') +
    ' absent from the latest valid commit. The output contains metadata only.';
  describe('android-history-receipt',[
    ['Valid WAL frames',number.format(report.valid_frames)], ['Valid commits',number.format(report.valid_commits)],
    ['Snapshots examined',number.format(report.snapshots_examined)], ['Latest commit',number.format(report.latest_commit)],
    ['Database and WAL pairing',words(report.pairing),true], ['Manifest',report.manifest,true], ['TSV report',report.tsv,true],
    ['Database SHA-256',report.database_sha256,true], ['WAL SHA-256',report.wal_sha256,true],
  ]);
  historyReceipt.hidden = false;
  const warnings = el('android-history-warnings');
  warnings.replaceChildren(...report.warnings.map(warning => text('li',warning)));
  warnings.hidden = !report.warnings.length;
  const rows = el('android-history-rows');
  labelHistoryRows('Historical media records',['Media record','Recorded location','Last seen at commit']);
  rows.hidden = !report.items.length;
  rows.querySelector('p').textContent = 'Showing ' + number.format(report.items.length) + ' of ' + count +
    '. The full list is in the manifest and TSV.';
  rows.querySelector('tbody').replaceChildren(...report.items.map(item => {
    const row = document.createElement('tr');
    const file = text('td',item.name || item.mime_type || 'Unnamed record');
    file.append(text('small',item.table + ' · ID ' + item.id));
    row.append(file,text('td',item.path || item.relative_path || 'Unknown'),text('td',number.format(item.last_seen_commit)));
    return row;
  }));
}

function labelHistoryRows(summary, labels) {
  const rows = el('android-history-rows');
  rows.querySelector('summary').textContent = summary;
  rows.querySelectorAll('th').forEach((cell,index) => { cell.textContent = labels[index]; });
}

function showThumbnailReport(report) {
  historyStatus.textContent = (report.partial ? 'Partial scan. ' : 'Scan finished. ') + number.format(report.recovered) +
    (report.recovered === 1 ? ' cached preview saved.' : ' cached previews saved.') + ' Original file identity and deletion status are unknown.';
  describe('android-history-receipt',[
    ['Slots examined',number.format(report.slots_examined)], ['Empty slots',number.format(report.empty_slots)],
    ['Skipped slots',number.format(report.skipped)], ['Output folder',report.output,true],
    ['Manifest',report.manifest,true], ['Cache SHA-256',report.source_sha256,true],
  ]);
  historyReceipt.hidden = false;
  const reasons = Object.entries(report.skipped_reasons);
  const warnings = el('android-history-warnings');
  warnings.replaceChildren(...reasons.map(([reason,count]) => text('li', words(reason) + ' · ' + number.format(count))));
  warnings.hidden = !reasons.length;
  const rows = el('android-history-rows');
  labelHistoryRows('Recovered thumbnail previews',['Saved preview','Source byte offset','Dimensions']);
  rows.hidden = !report.items.length;
  rows.querySelector('p').textContent = 'Showing ' + number.format(report.items.length) + ' of ' + number.format(report.recovered) + '. The manifest includes slot magic values and SHA-256 hashes.';
  rows.querySelector('tbody').replaceChildren(...report.items.map(item => {
    const row = document.createElement('tr');
    const file = text('td',item.saved);
    file.append(text('small','Slot ' + number.format(item.slot) + ' · ' + size(item.bytes)));
    row.append(file,text('td',number.format(item.payload_offset)),text('td',item.width + ' × ' + item.height));
    return row;
  }));
}

function historyControls() {
  return [el('android-history-start'),el('android-thumb-start'),el('android-history-close'),el('gallery-live')];
}

function runAndroidHistory(thumbnails) {
  const controls = historyControls();
  return run(thumbnails ? 'Extracting cached thumbnail images…' : 'Reading the copied Android media database and WAL…',async () => {
    clearAndroidHistory();
    controls.forEach(button => {button.disabled=true;});
    try {
      const report = await withJobProgress(el('android-history-progress'),
        thumbnails ? 'android-thumbnail-progress' : 'android-media-history-progress',
        thumbnails ? 'Choose the copied v3 thumbnail cache and output folder…' : 'Choose the copied database, matching WAL and output folder…',
        jobId => invoke(thumbnails ? 'recover_android_thumbnail_cache' : 'recover_android_media_history',{jobId}));
      if (!report) historyStatus.textContent = 'Selection canceled.';
      else if (thumbnails) showThumbnailReport(report);
      else showAndroidHistory(report);
    } catch (error) {
      historyStatus.textContent = error?.message || String(error);
    } finally {
      controls.forEach(button => {button.disabled=false;});
    }
  });
}

el('android-history-start').onclick = () => runAndroidHistory(false);
el('android-thumb-start').onclick = () => runAndroidHistory(true);


function showGalleryReport(report) {
  const n = report.recovered;
  historyStatus.textContent = (report.partial ? 'Partial scan. ' : 'Scan finished. ') + number.format(n)
    + (n === 1 ? ' cached preview saved.' : ' cached previews saved.') + ' The original and its deletion status are unknown.';
  describe('android-history-receipt',[
    ['Shared region',report.region_path,true], ['Cache parsing',report.mode === 'indexed' ? 'Matching index' : 'Sequential records'],
    ['Rejected records',number.format(report.rejected_records)], ['Output folder',report.output,true],
    ['Manifest',report.manifest,true], ['Region SHA-256',report.source_sha256,true],
    ['Index SHA-256',report.index_sha256 || 'No readable matching index',true],
  ]);
  historyReceipt.hidden = false;
}
el('gallery-start').onclick = () => {
  const phone = historyPhone && agentPhones().find(p => phoneKey(p) === phoneKey(historyPhone));
  const regionPath = el('gallery-region').value.trim();
  clearAndroidHistory();
  if (!phone) {
    historyStatus.textContent = 'Reconnect the selected Android phone and reopen this panel.';
    return;
  }
  const parts = regionPath.split('/');
  const allowedFolder = ['Pictures','DCIM','Download','Movies','Documents'].includes(parts[0])
    || (parts[0] === 'Android' && parts[1] === 'data' && parts[3] === 'cache');
  if (!allowedFolder || !/\.[01]$/.test(regionPath) ||
      parts.some(part => !part || part === '..' || part === '.')) {
    historyStatus.textContent = 'Choose a .0 or .1 region in a shared Gallery cache or media folder.';
    return;
  }
  run('Reading the selected Gallery cache…', async () => {
    const controls = historyControls();
    controls.forEach(control => { control.disabled = true; });
    try {
      const report = await withJobProgress(el('android-history-progress'),'live-gallery-cache-progress',
        'Choose a destination for this cache…',jobId => invoke('recover_live_gallery_cache',{
          transport:phone.transport,id:phone.target,regionPath,jobId}));
      if (report) showGalleryReport(report);
      else historyStatus.textContent = 'Selection canceled.';
    } catch (error) {
      historyStatus.textContent = error?.message || String(error);
    } finally { controls.forEach(control => { control.disabled = false; }); }
  });
};
