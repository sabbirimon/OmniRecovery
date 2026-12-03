'use strict';

const copyDialog = el('phone-copies');
let copyPhone;
let copyGeneration = 0;
let copyInProgress = false;

function phoneCopiesButton(phone) {
  return phoneCategoryButton('photos', 'Find surviving media copies', 'Check the connected phone for copies of lost media', () => openPhoneCopies(phone));
}

function openPhoneCopies(phone, {report, name, folder, volume, sha256, bytes} = {}) {
  if (copyDialog.open || busy || !phone || !readyPhone(phone) || !phone.transport.startsWith('android')) return;
  const generation = ++copyGeneration;
  copyPhone = {...phone};
  el('phone-copies-form').reset();
  el('phone-copies-name').value = name || '';
  el('phone-copies-folder').value = folder || '';
  el('phone-copies-sha').value = sha256 || '';
  el('phone-copies-bytes').value = bytes ?? '';
  el('phone-copies-form').querySelector('details').open = Boolean(sha256);
  el('phone-copies-device').textContent = phone.name + ' · ' + (phone.transport === 'android_wireless' ? 'Wi-Fi' : 'USB');
  const storage = el('phone-copies-volume');
  const makeOption = id => new Option(id === 'internal' ? 'Internal shared storage' : id, id);
  const initial = volume || report?.volume || 'internal';
  storage.replaceChildren(...[...new Set(['internal',initial])].map(makeOption));
  storage.value = initial;
  el('phone-copies-status').textContent = '';
  el('phone-copies-coverage').textContent = '';
  el('phone-copies-results').hidden = true;
  el('phone-copies-results').querySelector('tbody').replaceChildren();
  setCopyBusy(false);
  copyDialog.showModal();
  if (report) showCopyResults(report);
  invoke('phone_volumes',{transport:phone.transport,id:phone.target}).then(volumes => {
    if (generation !== copyGeneration || !copyDialog.open) return;
    for (const id of volumes) if (![...storage.options].some(option => option.value === id)) storage.add(makeOption(id));
  }).catch(() => {}); // The search itself reports connection failures.
}

function setCopyBusy(active) {
  copyInProgress = active;
  for (const key of ['options','run','close']) el('phone-copies-'+key).disabled = active;
  el('phone-copies-progress').hidden = !active;
  for (const button of el('phone-copies-results').querySelectorAll('button')) button.disabled = active;
}

const copyEvidence = {
  sha256_and_size:'Exact reference match', filename:'Filename match', location:'Location match',
  app_cache:'App cache', thumbnail_cache:'Thumbnail cache', messaging_attachment:'Messaging attachment',
  downloads:'Downloads', shared_media:'Shared media', trash:'Trash',
};
function showCopyResults(report) {
  const rows = report.items || [];
  const coverage = el('phone-copies-coverage');
  const warnings = (report.limitations || []).map(words);
  el('phone-copies-status').textContent = (report.partial ? 'Partial search. ' : 'Search finished. ') +
    number.format(rows.length) + (rows.length === 1 ? ' candidate.' : ' candidates.');
  coverage.textContent = ['Only readable shared files were searched. A name or location match can belong to a different file.',...warnings].join(' ');
  const table = el('phone-copies-results');
  table.querySelector('tbody').replaceChildren(...rows.map((item,index) => {
    const row = document.createElement('tr');
    const file = text('td',item.path);
    file.append(text('small',[Number.isFinite(item.bytes) ? size(item.bytes) : '',item.media_kind].filter(Boolean).join(' · ')));
    const evidence = text('td',copyEvidence[item.match_basis] || words(item.match_basis));
    evidence.append(text('small',[copyEvidence[item.source] || words(item.source), item.signature_match && words(item.signature_match)].filter(Boolean).join(' · ')));
    const output = document.createElement('td');
    const button = text('button','Save…');
    button.type = 'button';
    button.onclick = async () => {
      if (copyInProgress) return;
      setCopyBusy(true);
      try {
        const saved = await invoke('save_phone_media_copy',{transport:copyPhone.transport,id:copyPhone.target,receipt:report.receipt,index});
        if (saved) el('phone-copies-status').textContent = 'Saved and verified. SHA-256 ' + saved.sha256;
      } catch (err) { el('phone-copies-status').textContent = err?.message || String(err); }
      finally { setCopyBusy(false); }
    };
    const preview=text('button','Preview');
    preview.type='button';
    preview.onclick=async()=>{
      if(copyInProgress) return;
      setCopyBusy(true);
      try {
        const data=await invoke('preview_phone_media_copy',{transport:copyPhone.transport,id:copyPhone.target,receipt:report.receipt,index});
        showPhonePreview(item.path,data);
      } catch(err){el('phone-copies-status').textContent=err?.message || String(err);}
      finally{setCopyBusy(false);}
    };
    output.append(preview,button);
    row.append(file,evidence,output);
    return row;
  }));
  table.hidden = !rows.length;
}

el('phone-copies-form').oninput = () => {
  el('phone-copies-results').hidden = true;
  el('phone-copies-coverage').textContent = '';
  el('phone-copies-status').textContent = '';
};
el('phone-copies-form').onsubmit = async event => {
  event.preventDefault();
  if (copyInProgress) return;
  const sha256 = el('phone-copies-sha').value.trim() || null;
  const sizeInput = el('phone-copies-bytes').value;
  const bytes = sizeInput ? Number(sizeInput) : null;
  const status = el('phone-copies-status');
  if ((sha256 || sizeInput) && (!/^[a-f\d]{64}$/i.test(sha256 || '') || !Number.isSafeInteger(bytes) || bytes < 1)) {
    status.textContent = 'Enter a 64-character SHA-256 and the original size in bytes.';
    return;
  }
  setCopyBusy(true);
  el('phone-copies-results').hidden = true;
  el('phone-copies-coverage').textContent = '';
  status.textContent = 'Searching readable files on ' + copyPhone.name + '…';
  try {
    showCopyResults(await invoke('find_phone_media_copies',{transport:copyPhone.transport,id:copyPhone.target,volume:el('phone-copies-volume').value,
      folder:el('phone-copies-folder').value.trim() || null,name:el('phone-copies-name').value.trim() || null,sha256,bytes}));
  } catch (err) { status.textContent = err?.message || String(err); }
  finally { setCopyBusy(false); }
};
el('phone-copies-close').onclick = () => copyDialog.close();
copyDialog.addEventListener('cancel', event => { if (copyInProgress) event.preventDefault(); });
copyDialog.addEventListener('close', () => { copyGeneration++; copyPhone = null; });
