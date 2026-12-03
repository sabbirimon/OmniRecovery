'use strict';
(() => {
  const dialog = el('model-manager');
  const status = el('model-manager-status');
  const nameInput = el('model-manager-name');
  const selection = el('model-manager-default');
  const meter = el('model-manager-progress');
  const storageKey = 'omnirecovery-default-local-model-v1';
  let installed = [];
  let online = false;
  let loading = false;
  let removing = false;
  let pendingDelete = '';
  let activeJob = '';
  let generation = 0;
  let current = '';
  let defaultRequest = 0;
  try { current = localStorage.getItem(storageKey) || ''; } catch {}

  function applyDefault(model) {
    defaultRequest++;
    current = model;
    el('settings-model-label').textContent = model || 'AI off · Built-in recovery tools';
    for (const id of ['composer-model','agent-model','ai-model']) {
      el(id).value = model;
      el(id).dispatchEvent(new Event('input'));
    }
    el('composer-provider').value = model ? 'local' : 'commands';
    el('composer-provider').dispatchEvent(new Event('change'));
    el('agent-provider').value = model ? 'ollama' : 'standard';
    el('agent-provider').dispatchEvent(new Event('change'));
  }
  function persist(model) {
    try {
      if (model) localStorage.setItem(storageKey, model);
      else localStorage.removeItem(storageKey);
    } catch {}
    applyDefault(model);
  }
  if (current) applyDefault(current);
  window.addEventListener('storage', event => {
    if (event.key === storageKey) { applyDefault(event.newValue || ''); render(); }
  });
  el('reset-settings').addEventListener('click', () => persist(''));
  function render() {
    const busy = Boolean(activeJob || removing);
    const options = [new Option('AI off · Built-in recovery tools','')];
    if (current && !installed.some(m => m.name === current))
      options.push(new Option(current + ' · unavailable',current));
    options.push(...installed.map(m => new Option(m.name,m.name)));
    selection.replaceChildren(...options);
    selection.value = current;
    selection.disabled = busy || loading;
    el('model-manager-refresh').disabled = busy || loading;
    el('model-manager-download').disabled = busy || loading || !online;
    nameInput.disabled = busy;
    el('model-manager-cancel').hidden = !activeJob;
    const list = el('model-manager-list');
    list.replaceChildren();
    if (!installed.length) list.append(text('p', online ? 'No local models installed.' : 'Installed models unavailable.'));
    for (const model of installed) {
      const row = document.createElement('div');
      row.className = 'actions';
      row.append(text('span',model.name + ' · ' + size(model.bytes)));
      if (pendingDelete === model.name) {
        const confirm = text('button','Confirm removal');
        confirm.type='button'; confirm.disabled=busy;
        confirm.onclick = () => remove(model.name);
        const cancel = text('button','Keep model');
        cancel.type='button'; cancel.disabled=busy;
        cancel.onclick = () => { pendingDelete=''; render(); };
        row.append(confirm,cancel);
      } else {
        const button = text('button','Remove…');
        button.type='button'; button.disabled=busy || loading || !online;
        button.setAttribute('aria-label','Remove ' + model.name);
        button.onclick = () => { pendingDelete=model.name; render(); };
        row.append(button);
      }
      list.append(row);
    }
  }
  async function setDefault(model) {
    if (activeJob || removing) throw Error('Finish the current model operation before changing the default.');
    const request = ++defaultRequest;
    if (model) {
      let models;
      try { models = await invoke('inspect_local_models'); }
      catch (error) { throw Error('Could not verify installed models. ' + (error?.message || error)); }
      if (request !== defaultRequest || removing || activeJob) throw Error('The model selection changed while checking. Review it again.');
      if (!models.some(item => item.name === model))
        throw Error(model + ' is not installed on this computer. Open Manage models to check the available tags.');
      installed = models;
    }
    persist(model);
    render();
  }
  window.setDefaultLocalModel = setDefault;
  selection.onchange = async () => {
    try { await setDefault(selection.value); }
    catch (error) { status.textContent = error.message || String(error); render(); }
  };
  async function refresh() {
    const serial = ++generation;
    const startingDefault = defaultRequest;
    loading = true;
    pendingDelete = '';
    el('model-manager-provider').textContent = 'Checking local Ollama…';
    render();
    try {
      const result = await invoke('inspect_local_models');
      if (serial !== generation) return;
      installed = result;
      online = true;
      el('local-models').replaceChildren(...installed.map(m => new Option(m.name,m.name)));
      el('model-manager-provider').textContent = 'Ollama is running on this computer.';
      if (startingDefault === defaultRequest && current && !installed.some(m => m.name === current)) {
        const old = current;
        persist('');
        status.textContent = old + ' is no longer installed. Built-in recovery is active.';
      }
    } catch (error) {
      if (serial !== generation) return;
      online = false;
      installed = [];
      el('model-manager-provider').textContent = String(error?.message || error);
    } finally {
      if (serial === generation) { loading=false; render(); }
    }
  }
  async function remove(model) {
    if (activeJob || removing || pendingDelete !== model) return;
    removing=true;
    render();
    try {
      await invoke('delete_local_model',{model});
      if (current === model) persist('');
      status.textContent = 'Removed ' + model + '.';
    } catch (error) { status.textContent=String(error?.message || error); }
    finally { removing=false; await refresh(); }
  }
  el('model-manager-form').onsubmit = async event => {
    event.preventDefault();
    if (!online || activeJob || removing || loading) return;
    const model=nameInput.value.trim();
    if (!model) return;
    const jobId=crypto.randomUUID();
    activeJob=jobId;
    pendingDelete='';
    status.textContent='Requesting ' + model + '…';
    meter.removeAttribute('value');
    meter.hidden=false;
    el('model-manager-cancel').disabled=true;
    render();
    let unlisten;
    try {
      if (window.__TAURI__?.event?.listen) unlisten=await window.__TAURI__.event.listen('model-download-progress', event => {
        const message=event.payload;
        if (message.jobId!==activeJob) return;
        const progress=message.progress;
        let summary=progress.status;
        if (Number.isFinite(progress.completed) && Number.isFinite(progress.total) && progress.total>0) {
          meter.max=progress.total;
          meter.value=progress.completed;
          summary+=' · '+size(progress.completed)+' / '+size(progress.total);
        } else meter.removeAttribute('value');
        status.textContent=summary;
      });
      const transfer=invoke('pull_local_model',{model,jobId});
      el('model-manager-cancel').disabled=false;
      await transfer;
      status.textContent='Downloaded '+model+'.';
    } catch (error) { status.textContent=String(error?.message || error); }
    finally {
      if (unlisten) unlisten();
      activeJob='';
      meter.hidden=true;
      await refresh();
    }
  };
  el('model-manager-cancel').onclick = async () => {
    if (!activeJob) return;
    el('model-manager-cancel').disabled=true;
    try {
      const canceled=await invoke('cancel_local_model_pull',{jobId:activeJob});
      if (!canceled && activeJob) el('model-manager-cancel').disabled=false;
    }
    catch (error) { status.textContent=String(error?.message || error); el('model-manager-cancel').disabled=false; }
  };
  function open() {
    if (dialog.open) return;
    dialog.showModal();
    if (!activeJob && !removing) refresh();
    invoke('local_model_fit').then(fit => {
      const memory = fit.ram_gib == null ? 'Memory unknown' : fit.ram_gib + ' GiB RAM';
      el('model-manager-fit').textContent = memory + ' · Suggested model ' + fit.model + ' · about ' + fit.download + ' to download.';
      if (!nameInput.value) nameInput.value=fit.model;
    }).catch(() => { el('model-manager-fit').textContent='Hardware recommendation unavailable.'; });
  }
  window.openModelManager = open;
  for (const id of ['settings-model-manager','composer-model-manager','agent-model-manager']) el(id).onclick=open;
  el('model-manager-close').onclick=() => dialog.close();
  el('model-manager-refresh').onclick=refresh;
})();
