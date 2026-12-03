'use strict';
(() => {
  const mode = el('update-mode');
  const message = el('update-status');
  const check = el('update-check');
  const download = el('update-download');
  const install = el('update-install');
  const day = 24 * 60 * 60 * 1000;
  let available = null;
  let working = false;

  async function update(action, automatic = false) {
    if (working) return;
    working = true;
    check.disabled = download.disabled = install.disabled = true;
    message.textContent = action === 'check' ? 'Checking GitHub releases…' : 'Verifying the update package…';
    try {
      let result = await invoke('desktop_update', {action, expectedTag: available});
      if (action === 'check') localStorage.setItem('omni-update-checked', String(Date.now()));
      if (automatic && mode.value === 'download' && result.state === 'available') {
        message.textContent = 'Downloading ' + result.tag + '…';
        result = await invoke('desktop_update', {action:'download', expectedTag:result.tag});
      }
      available = result.tag || null;
      download.hidden = result.state !== 'available';
      install.hidden = !['downloaded','opened'].includes(result.state);
      const messages = {
        current: 'Installed ' + result.installed + ' is up to date.',
        no_feed: 'No signed desktop releases have been published yet.',
        available: result.tag + ' is available · ' + (result.bytes ? size(result.bytes) : ''),
        downloaded: result.tag + ' is downloaded and verified. Open the installer when your work is saved.',
        opened: 'The installer for ' + result.tag + ' has opened.',
      };
      message.textContent = messages[result.state] || 'Unknown update status.';
      if (automatic && available && !busy) status(message.textContent + ' See Settings → Software updates.');
    } catch (err) {
      message.textContent = String(err);
    } finally {
      working = check.disabled = download.disabled = install.disabled = false;
    }
  }
  mode.value = localStorage.getItem('omni-update-mode') || 'manual';
  mode.onchange = () => {
    localStorage.setItem('omni-update-mode', mode.value);
    if (mode.value !== 'manual') update('check', true);
  };
  check.onclick = () => update('check');
  download.onclick = () => update('download');
  install.onclick = () => update('install');
  el('reset-settings').addEventListener('click', () => {
    mode.value = 'manual';
    localStorage.removeItem('omni-update-mode');
    localStorage.removeItem('omni-update-checked');
  });
  function scheduled() {
    if (mode.value !== 'manual' && !busy && !document.hidden && !document.querySelector('dialog[open]') &&
        Date.now() - Number(localStorage.getItem('omni-update-checked') || 0) >= day) update('check', true);
  }
  invoke('tool_startup').then(tool => {
    if (tool) return;
    scheduled();
    setInterval(scheduled, 60 * 60 * 1000);
  }).catch(() => {});
})();
