'use strict';

(() => {
  const panel = el('portable-panel');
  const transport = el('portable-transport');
  const device = el('portable-device');
  const rows = el('portable-rows');
  const status = el('portable-status');
  const up = el('portable-up');
  let generation = 0;
  let activeScope = null;
  let folderPath = [];
  let selectedId = '';
  let lastTransport = 'mtp';

  function clearFolder() {
    el('portable-ios-actions').hidden = true;
    el('portable-recover').hidden = true;
    rows.replaceChildren();
    el('portable-table').hidden = true;
    up.hidden = true;
    el('portable-path').replaceChildren();
  }

  function clearDevices() {
    el('portable-device-art').hidden = true;
    device.replaceChildren(new Option('Choose a device', ''));
    device.disabled = true;
    clearFolder();
  }

  async function save(entry, button) {
    const request = generation;
    button.disabled = true;
    try {
      const receipt = await invoke('portable_save', {
        transport: transport.value, device: device.value, file: entry.id, name: entry.name, size: entry.size
      });
      if (request === generation) status.textContent = receipt
        ? 'Saved ' + receipt.output + ' · ' + size(receipt.bytes) + ' · SHA-256 ' + receipt.sha256
        : 'Save canceled.';
    } catch (error) {
      if (request === generation) status.textContent = String(error);
    } finally {
      button.disabled = false;
    }
  }

  async function list(path) {
    const request = ++generation;
    clearFolder();
    const option = device.selectedOptions[0];
    const name = option?.textContent || '';
    const art = el('portable-device-art');
    art.hidden = !device.value;
    if (device.value) art.replaceChildren(productArt(presentPhone({name:option.dataset.name || name, transport:transport.value})));
    el('portable-recover').hidden = !device.value;
    el('portable-path').textContent = [name, ...path.map(folder => folder.name)].join(' / ');
    up.hidden = !path.length;
    up.onclick = () => list(path.slice(0, -1));
    status.textContent = 'Reading folder…';
    try {
      const entries = await invoke('portable_list', {
        transport: transport.value, device: device.value, folder: path.at(-1)?.id || ''
      });
      if (request !== generation) return;
      folderPath = path;
      el('portable-ios-actions').hidden = transport.value !== 'ios';
      const fragment = document.createDocumentFragment();
      for (const entry of entries) {
        const row = document.createElement('tr');
        const nameCell = document.createElement('td');
        const action = document.createElement('td');
        const button = text('button', entry.is_dir ? entry.name : 'Save copy');
        button.type = 'button';
        if (entry.is_dir) {
          button.addEventListener('click', () => list([...path, entry]));
          nameCell.append(button);
        } else {
          nameCell.textContent = entry.name;
          button.addEventListener('click', () => save(entry, button));
          action.append(button);
        }
        row.append(nameCell, text('td', entry.is_dir ? 'Folder' : size(entry.size)), action);
        fragment.append(row);
      }
      rows.append(fragment);
      el('portable-table').hidden = !entries.length;
      status.textContent = entries.length ? number.format(entries.length) + (entries.length === 1 ? ' item' : ' items') : 'This folder is empty.';
    } catch (error) {
      if (request === generation) status.textContent = String(error);
    }
  }

  async function discover() {
    const request = ++generation;
    const previous = selectedId;
    clearDevices();
    el('portable-help').textContent = transport.value === 'ios'
      ? 'Unlock your iPhone or iPad and trust this computer to browse the folders Apple shares over USB.'
      : 'Unlock your phone and select File transfer. This browser uses MTP and works with USB debugging turned off.';
    status.textContent = 'Checking USB file access…';
    try {
      let devices = await invoke('portable_devices', {transport: transport.value});
      if (request !== generation) return;
      if (phoneBinding) devices = devices.filter(item => item.id === phoneBinding.id);
      for (const item of devices) {
        const duplicate = devices.some(other => item !== other && item.name === other.name);
        const option = new Option(duplicate ? item.name + ' · ' + item.id.slice(-8) : item.name, item.id);
        option.dataset.name = item.name;
        device.add(option);
      }
      device.disabled = devices.length === 0;
      const chosen = previous || (devices.length === 1 ? devices[0].id : '');
      if (chosen && devices.some(item => item.id === chosen)) {
        device.value = chosen;
        selectedId = chosen;
        await list(folderPath);
      } else {
        status.textContent = !devices.length
          ? 'No device is sharing files over this connection.'
          : previous ? 'The selected device disconnected. Choose a device to continue.' : 'Choose the device you want to browse.';
      }
    } catch (error) {
      if (request === generation) status.textContent = String(error);
    }
  }

  async function editFolder(command, fields) {
    if (transport.value !== 'ios' || !device.value) return;
    const request = generation;
    const path = folderPath;
    const parent = path.at(-1)?.id || '';
    el('portable-ios-actions').hidden = true;
    try {
      const result = await invoke(command, {device: device.value, folder: parent, ...fields});
      if (request !== generation) return;
      if (result) {
        el('portable-folder-name').value = '';
        await list(path);
        if (generation === request + 1) status.textContent += ' · Saved on device at ' + result.id;
      } else {
        status.textContent = 'Copy canceled.';
      }
    } catch (error) {
      if (request === generation) status.textContent = String(error);
    } finally {
      if (request === generation) el('portable-ios-actions').hidden = false;
    }
  }

  el('portable-recover').addEventListener('click', () => {
    const option = device.selectedOptions[0];
    if (device.value && option) openDeletedRecovery({phone: {name: option.textContent, transport: transport.value}});
  });
  el('portable-import').addEventListener('click', () => editFolder('ios_import_file', {}));
  el('portable-mkdir').addEventListener('submit', event => {
    event.preventDefault();
    const name = el('portable-folder-name').value;
    if (name) editFolder('ios_create_folder', {name});
  });

  function resetSelection() {
    selectedId = '';
    folderPath = [];
  }

  device.addEventListener('change', () => {
    resetSelection();
    selectedId = device.value;
    if (selectedId) list([]);
    else {
      ++generation;
      clearFolder();
      el('portable-device-art').hidden = true;
      status.textContent = 'Choose a device to browse.';
    }
  });
  transport.addEventListener('change', () => {
    lastTransport = transport.value;
    resetSelection();
    discover();
  });
  el('portable-refresh').addEventListener('click', discover);
  el('refresh-phones').addEventListener('click', () => { if (!panel.hidden) discover(); });

  window.openPortableIos = id => {
    if (phoneBinding && phoneBinding.id !== id) return;
    transport.value = lastTransport = 'ios';
    resetSelection();
    selectedId = id;
    panel.scrollIntoView({ block: 'start' });
    discover();
  };

  window.syncPortableBrowser = current => {
    const visible = !el('my-devices').hidden && phoneMode === 'usb' && (!phoneBinding || phoneBinding.transport === 'ios');
    panel.hidden = !visible;
    const scope = visible ? phoneBinding?.id || 'workspace' : null;
    if (scope === activeScope) return;
    activeScope = scope;
    ++generation;
    clearDevices();
    resetSelection();
    if (visible) {
      transport.disabled = Boolean(phoneBinding);
      transport.value = phoneBinding || current?.transport === 'ios' ? 'ios' : lastTransport;
      discover();
    }
  };
  document.addEventListener('view-changed', () => window.syncPortableBrowser(currentPhone()));
  window.syncPortableBrowser(currentPhone());
})();
