'use strict';

const mediaProgressDialog = el('media-progress-dialog');
const mediaReceipts = new Map();

function recoveryJobId() {
  if (window.crypto.randomUUID) return window.crypto.randomUUID();
  return Array.from(window.crypto.getRandomValues(new Uint8Array(16)), n => n.toString(16).padStart(2, '0')).join('');
}

function progressMeter(host, label) {
  const phase = text('p', label);
  phase.setAttribute('role', 'status');
  const bar = document.createElement('progress');
  bar.setAttribute('aria-label', label);
  const count = text('span','');
  const clock = text('span', '');
  const stats = text('div','','progress-stats');
  stats.append(count, clock);
  const log = document.createElement('details');
  log.append(text('summary','Job details'));
  const events = document.createElement('ol');
  log.append(events);
  host.replaceChildren(phase,bar,stats,log);
  host.hidden = false;
  const start = Date.now();
  function elapsed() {
    const seconds = Math.floor((Date.now() - start) / 1000);
    clock.textContent = Math.floor(seconds / 60) + 'm ' + (seconds % 60) + 's elapsed';
  }
  elapsed();
  const timer = setInterval(elapsed,1000);
  let previousPhase;
  function update(event) {
    const message = event.message || words(event.phase);
    phase.textContent = message;
    if (event.phase !== previousPhase) {
      previousPhase = event.phase;
      events.append(text('li',message));
      if (events.children.length > 30) events.firstElementChild.remove();
    }
    if (Number.isFinite(event.completed) && Number.isFinite(event.total) && event.total > 0) {
      bar.max = event.total;
      bar.value = Math.min(event.total,Math.max(0,event.completed));
      const bytes = event.unit === 'bytes';
      const format = bytes ? size : n => number.format(n);
      count.textContent = format(event.completed) + ' / ' + format(event.total) + (!bytes && event.unit ? ' ' + event.unit : '');
    } else {
      bar.removeAttribute('value');
      count.textContent = Number.isFinite(event.completed) && event.completed > 0
        ? number.format(event.completed) + ' ' + (event.unit || 'processed') : '';
    }
  }
  update({phase:'start',message:label});
  return {
    update,
    finish(message) {
      clearInterval(timer);
      elapsed();
      phase.textContent = message;
      events.append(text('li',message));
      // A canceled or partial run can finish before all source bytes were read.
      bar.hidden = true;
    },
  };
}

async function withJobProgress(host, channel, label, execute) {
  const jobId = recoveryJobId();
  const meter = progressMeter(host, label);
  let unlisten;
  let active = true;
  try {
    if (window.__TAURI__?.event?.listen) {
      try {
        unlisten = await window.__TAURI__.event.listen(channel, event => {
          if (active && event.payload?.jobId === jobId) meter.update(event.payload);
        });
      } catch { /* The command can still finish on hosts without event support. */ }
    }
    const result = await execute(jobId);
    meter.finish(result == null ? 'Canceled.' : 'Job finished.');
    return result;
  } catch (error) {
    meter.finish(error?.message || String(error));
    throw error;
  } finally {
    active = false;
    if (unlisten) {
      try { await unlisten(); } catch { /* The window may have already released the event handler. */ }
    }
  }
}

async function runMediaJob(kind, command, args) {
  const exporting = command === 'save_media';
  const title = exporting ? 'Recover file' : 'Scan media';
  const initial = exporting ? 'Choose where to save the recovered copy…'
    : command === 'carve_scan_image' ? 'Choose an output folder for signature carving…' : 'Reading the selected image…';
  const host = el('media-progress-widget');
  el('media-progress-title').textContent = title;
  if (!mediaProgressDialog.open) mediaProgressDialog.showModal();
  try {
    return await withJobProgress(host, exporting ? 'media-recovery-progress' : 'media-scan-progress', initial,
      jobId => invoke(command,{...args,jobId}));
  } finally {
    if (mediaProgressDialog.open) mediaProgressDialog.close();
    mediaReceipts.set(kind, {title,body:host.cloneNode(true)});
    el(kind + '-progress-review').hidden = false;
  }
}
el('media-progress-close').onclick = () => mediaProgressDialog.close();
for (const kind of ['scan','repair']) {
  el(kind + '-progress-review').onclick = () => {
    const receipt = mediaReceipts.get(kind);
    if (!receipt || mediaProgressDialog.open || busy) return;
    el('media-progress-title').textContent = receipt.title;
    el('media-progress-widget').replaceChildren(...Array.from(receipt.body.children, node => node.cloneNode(true)));
    mediaProgressDialog.showModal();
  };
}
