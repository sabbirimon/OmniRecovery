'use strict';

const recoveryDialog = el('deleted-recovery');
let recoveryImage;
let useScanImage = false;
let recoveryBusy = false;

function deletedPhoneButton(phone) {
  return phoneCategoryButton('scan', 'Recover permanently deleted files', 'Scan a raw image of the storage', () => openDeletedRecovery({phone}));
}

function combinedPhoneButton(phone) {
  return phoneCategoryButton('scan', 'Combined media scan', 'Find existing and deleted media in an acquired image', () => openDeletedRecovery({phone, method:'combined'}));
}

function clearDeletedReport() {
  el('combined-outcome').hidden = true;
  el('deleted-status').textContent = '';
  el('deleted-results').hidden = true;
  el('deleted-items').hidden = true;
  el('deleted-items').open = false;
  el('deleted-progress-widget').hidden = true;
  el('deleted-volumes').hidden = true;
  el('deleted-volumes').open = false;
}

function describeDeletedMethod() {
  const method = el('deleted-method').value;
  const combined = method === 'combined';
  const filesystem = method === 'filesystem';
  const allFiles = el('deleted-scope').querySelector('option[value="all"]');
  allFiles.disabled = combined;
  allFiles.hidden = combined;
  if (combined && el('deleted-scope').value === 'all') el('deleted-scope').value = 'media';
  el('deleted-recovery-title').textContent = combined ? 'Combined media scan' : 'Recover permanently deleted files';
  el('deleted-hidden-option').hidden = method === 'carve';
  el('deleted-hidden-help').hidden = method === 'carve' || !el('deleted-hidden').checked;
  el('deleted-run').disabled = recoveryBusy;
  el('deleted-advanced').hidden = !filesystem;
  const descriptions = {
    combined:'Search the whole image for existing media, deleted records and file signatures. A signature can survive formatting, but cannot establish when a file was deleted. Matching SHA-256 hashes share one saved copy.',
    filesystem:'Search filesystem records marked deleted. Surviving records can supply original filenames and locations.',
    carve:'PhotoRec searches file signatures across the raw image. Results can include existing files, unnamed fragments and duplicates.',
  };
  el('deleted-method-help').textContent = descriptions[method];
  showRecoverySource();
}

function showRecoverySource() {
  const supplied = Boolean(el('deleted-path').value.trim());
  el('deleted-source-name').textContent = supplied ? 'Using the custom image path below.'
    : recoveryImage ? recoveryImage.name + ' · ' + size(recoveryImage.bytes)
    : 'Choose a disk or partition image, or enter its full path.';
  if (el('deleted-method').value === 'combined') {
    el('deleted-run').textContent = recoveryImage || supplied ? 'Start combined media scan…' : 'Choose image and scan…';
  } else {
    el('deleted-run').textContent = recoveryImage || supplied ? 'Scan and review…' : 'Choose image and scan…';
  }
}

function openDeletedRecovery({phone, storage, fromImage, scope = 'media', path = '', method = 'filesystem', start = false} = {}) {
  if (busy || recoveryDialog.open) return;
  el('deleted-form').reset();
  el('deleted-advanced').open = false;
  el('deleted-method').value = method;
  el('deleted-scope').value = scope;
  el('deleted-path').value = path;
  useScanImage = Boolean(fromImage && selections.has('image'));
  recoveryImage = useScanImage ? selections.get('image') : null;
  const context = el('deleted-context');
  if (phone) {
    const transport = phone.transport === 'ios' ? 'A trusted iPhone connection exposes shared files.'
      : 'USB file transfer and Android debugging expose shared files.';
    context.textContent = phone.name + ' · ' + transport + ' To search deleted storage, choose an acquired, readable image of the affected partition' +
      (phone.transport === 'ios' ? '.' : ' or removable SD card.') +
      (phone.transport === 'ios' ? '' : ' The Android companion is optional for inspecting accessible files.') + ' Encrypted or erased blocks may no longer contain readable media.';
  } else {
    context.textContent = (storage ? storage + ' · ' : '') + 'Use a raw image of the affected disk, partition or memory card. A folder export contains only files that were copied into it.';
  }
  clearDeletedReport();
  describeDeletedMethod();
  recoveryDialog.showModal();
  if (start) el('deleted-form').requestSubmit();
}

async function chooseRecoveryImage() {
  const image = await invoke('pick_source', {slot:'deleted_image'});
  if (image) {
    recoveryImage = image;
    useScanImage = false;
    el('deleted-path').value = '';
    clearDeletedReport();
    showRecoverySource();
  }
  return image;
}

function runRecoveryStep(message, step) {
  if (recoveryBusy || busy) return;
  return run(message, async () => {
    recoveryBusy = true;
    el('deleted-options').disabled = true;
    el('deleted-run').disabled = true;
    el('deleted-close').disabled = true;
    el('deleted-status').textContent = message;
    try {
      await step();
    } catch (error) {
      el('deleted-status').textContent = error?.message || String(error);
    } finally {
      recoveryBusy = false;
      el('deleted-options').disabled = false;
      describeDeletedMethod();
      el('deleted-close').disabled = false;
    }
  });
}

const recoveryEvidence = {
  allocated_existing:'Existing file', deleted_record:'Deleted record',
  allocated_hidden_attribute:'Existing · hidden attribute', allocated_dot_path:'Existing · dot-prefixed path',
  signature_candidate:'File signature', reassembled_candidate:'Reassembled PNG',
};

function findingRow(item, combined) {
  const observations = item.observations || [];
  const labels = [...new Set(observations.map(observation => recoveryEvidence[observation.provenance]).filter(Boolean))];
  const classification = combined && labels.length ? labels.join(' + ') : recoveryEvidence[item.provenance];
  const evidence = text('td', classification || 'Unclassified');
  if (combined && observations.length) {
    const sources = document.createElement('details');
    const total = item.observation_count ?? observations.length;
    sources.append(text('summary', number.format(total) + (total === 1 ? ' observation' : ' observations')));
    const list = document.createElement('ul');
    const preview = observations.slice(0,20);
    for (const observation of preview) {
      const parts = [recoveryEvidence[observation.provenance] || 'Unclassified', observation.original_path];
      if (observation.volume_offset != null) parts.push('Partition offset ' + number.format(observation.volume_offset));
      if (observation.address != null) parts.push('Record ' + observation.address);
      if (observation.offset != null) parts.push('Byte offset ' + number.format(observation.offset));
      if (observation.carving_path) parts.push('Carved file ' + observation.carving_path);
      const evidenceEntry = text('li',parts.filter(Boolean).join(' · '));
      if (observation.extents?.length) {
        const extents = document.createElement('ol');
        extents.setAttribute('aria-label','Source extents in reconstruction order');
        for (const extent of observation.extents) extents.append(text('li',
          'Byte offset ' + number.format(extent.offset) + ' · ' + number.format(extent.length) + ' bytes'));
        evidenceEntry.append(extents);
      }
      list.append(evidenceEntry);
    }
    sources.append(list);
    if (total > preview.length) sources.append(text('p','The manifest lists all observations.'));
    if (item.sha256) sources.append(text('small','SHA-256 ' + item.sha256));
    evidence.append(sources);
  }
  const row = document.createElement('tr');
  const original = item.original_path || observations.find(observation => observation.original_path)?.original_path;
  row.append(text('td',original || 'Unknown original path'), evidence,
    text('td',item.saved || words(item.status)), text('td',Number.isFinite(item.bytes) ? size(item.bytes) : 'Unknown'));
  return row;
}

function showCombinedOutcome(details) {
  const stages = details.stages || [];
  const outcome = el('combined-outcome');
  outcome.hidden = !stages.length;
  outcome.querySelector('ul').replaceChildren(...stages.map(stage =>
    text('li',[stage.phase || stage.method,stage.engine,stage.status,stage.message].filter(Boolean).map(words).join(' · '))
  ));
}

function showDeletedReport(report) {
  const filesystem = report.method === 'filesystem';
  const combined = report.method === 'combined';
  const details = report.details || {};
  const partial = details.partial || report.failed > 0;
  const count = number.format(report.recovered);
  const singular = report.recovered === 1;
  const labels = {
    filesystem: singular ? 'copy from a deleted record' : 'copies from deleted records',
    carve: singular ? 'signature candidate' : 'signature candidates',
    combined: singular ? 'unique file' : 'unique files',
  };
  const completion = partial ? 'Partial recovery.' : 'Scan finished.';
  const note = filesystem && !report.recovered
    ? ' If the image still contains readable file fragments, try whole-image signature carving.'
    : '';
  el('deleted-status').textContent = completion + ' Saved ' + count + ' ' + labels[report.method] + '.' + note;
  if (filesystem && details.hidden) {
    el('deleted-status').textContent += ' Also saved ' + number.format(details.hidden) + (details.hidden === 1 ? ' existing hidden file.' : ' existing hidden files.');
  }
  const items = details.items || [];
  const itemSection = el('deleted-items');
  itemSection.hidden = !items.length;
  itemSection.querySelector('p').textContent = 'Showing ' + number.format(items.length) + (items.length === 1 ? ' file result.' : ' file results.') + ' The manifest contains the full list.';
  itemSection.querySelector('tbody').replaceChildren(...items.map(item => findingRow(item, combined)));
  const fields = [];
  if (combined) {
    fields.push(['Existing file observations',number.format(details.existing || 0)],
      ['Deleted record observations',number.format(details.deleted || 0)],
      ['Hidden file observations',number.format(details.hidden || 0)],
      ['Unique files found only by signature',number.format(details.signature_only || 0)]);
    if (Number.isFinite(details.reassembled)) fields.push(['Reassembled PNG observations', number.format(details.reassembled)]);
    if (Number.isFinite(details.signatures)) fields.push(['Signature observations', number.format(details.signatures)]);
    if (Number.isFinite(details.duplicates)) fields.push(['Duplicate observations merged', number.format(details.duplicates)]);
    showCombinedOutcome(details);
  }
  fields.push(['Output folder', report.output, true], [combined ? 'Skipped or failed' : 'Skipped', number.format(report.failed)]);
  if (report.details?.manifest) fields.push(['Manifest', report.details.manifest, true]);
  if (report.details?.source_sha256) fields.push(['Source SHA-256', report.details.source_sha256, true]);
  describe('deleted-results', fields);
  el('deleted-results').hidden = false;
  const volumes = report.details?.volumes || [];
  el('deleted-volumes').hidden = !volumes.length;
  el('deleted-volumes').querySelector('ul').replaceChildren(...volumes.map(volume =>
    text('li', [volume.engine, volume.offset != null && 'Byte offset ' + number.format(volume.offset), words(volume.status), volume.reason].filter(Boolean).join(' · '))
  ));
}

el('deleted-pick').onclick = () => runRecoveryStep('Choose a raw image…', async () => {
  if (!await chooseRecoveryImage()) el('deleted-status').textContent = 'Image selection canceled.';
});
el('deleted-path').oninput = () => {
  clearDeletedReport();
  showRecoverySource();
};
el('deleted-form').addEventListener('change', () => {
  clearDeletedReport();
  describeDeletedMethod();
});
el('deleted-form').addEventListener('submit', event => {
  event.preventDefault();
  const method = el('deleted-method').value;
  const scope = el('deleted-scope').value;
  const path = el('deleted-path').value.trim();
  const sectorSize = Number(el('deleted-sector').value);
  const offset = method === 'filesystem' ? el('deleted-offset').value.trim() : '';
  const sectorOffset = offset ? Number(offset) : null;
  clearDeletedReport();
  if (offset && (!/^\d+$/.test(offset) || !Number.isSafeInteger(sectorOffset * sectorSize))) {
    el('deleted-status').textContent = 'Enter a nonnegative whole start sector, or leave it blank for automatic detection.';
    el('deleted-offset').focus();
    return;
  }
  runRecoveryStep('Preparing the image for recovery…', async () => {
    if (path || useScanImage) {
      recoveryImage = await invoke('select_deleted_image', path ? {path} : {fromImage:true});
      useScanImage = false;
      el('deleted-path').value = '';
      showRecoverySource();
    } else if (!recoveryImage && !await chooseRecoveryImage()) {
      el('deleted-status').textContent = 'Image selection canceled.';
      return;
    }
    el('deleted-status').textContent = 'Choose a working folder for the scan.';
    const includeHidden = method !== 'carve' && el('deleted-hidden').checked;
    const report = await withJobProgress(el('deleted-progress-widget'),'deleted-recovery-progress',
      'Choose a working folder for the scan…', jobId => invoke('run_deleted_recovery', {method, scope, sectorOffset, sectorSize, includeHidden, jobId, reviewFirst:true}));
    if (!report) {
      el('deleted-status').textContent = 'Destination selection canceled. The image is still selected.';
      return;
    }
    if(report.token){el('deleted-status').textContent='Scan finished.'; openScanFindings(report);}
    else showDeletedReport(report);
  });
});

el('deleted-close').onclick = () => recoveryDialog.close();
recoveryDialog.addEventListener('cancel', event => { if (recoveryBusy) event.preventDefault(); });
el('offline-deleted-recovery').onclick = () => openDeletedRecovery();
el('toolbox-deleted-recovery').onclick = () => openDeletedRecovery();
el('image-deleted-recovery').onclick = () => openDeletedRecovery({fromImage:true});
el('phone-files-recover').onclick = () => openDeletedRecovery({phone: fileBrowserConnection?.phone || currentPhone()});

el('scan-combined').onclick = () => openDeletedRecovery({fromImage:true, method:'combined', start:true});
el('scan-combined-options').onclick = () => openDeletedRecovery({fromImage:true, method:'combined'});
