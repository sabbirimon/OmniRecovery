'use strict';

// Link to the same controls and option values the operator uses in the workspace.
function createComposerDirectory(catalog, choose) {
  const locations = new Map();
  const preferenceChoices = new Map();
  const prefNames = new Map();
  const labelKey = value => String(value || '').toLowerCase().replace(/wi[\s‑-]?fi/g, 'wifi')
    .replace(/[.…]/g, '').replace(/[_-]/g, ' ').replace(/\s+/g, ' ').trim();
  const tidy = value => String(value || '').replace(/\s+/g, ' ').trim();
  const directory = el('composer-directory');
  const query = el('composer-directory-search');
  const group = el('composer-directory-group');
  const list = el('composer-directory-list');
  const more = el('composer-directory-more');
  let limit = 24;

  function controlLabel(node) {
    const name = node.getAttribute('aria-label') || node.querySelector('strong')?.textContent;
    if (name) return tidy(name);
    if (node.tagName === 'BUTTON') return tidy(node.textContent);
    const label = node.labels?.[0]?.cloneNode(true);
    label?.querySelectorAll('input,select,textarea,button,[aria-hidden=true]').forEach(child => child.remove());
    return tidy(label?.textContent || node.placeholder);
  }
  for (const [id, name, ...aliases] of [
    ['settings-windows','Detached windows','detached toolbox window','separate windows'],
    ['settings-sidebar','Compact navigation','compact sidebar'],
    ['settings-refresh','Automatic device refresh','auto refresh','USB refresh','automatic USB refresh'],
    ['settings-interval','USB refresh interval','refresh interval'],
    ['settings-scope','Default Android capture scope','capture scope','default capture scope'],
    ['settings-usb-quality','USB mirror quality','USB quality'],
    ['settings-wifi-quality','Wi-Fi mirror quality','Wi-Fi quality'],
  ]) {
    const node = el(id);
    const choices = node.type === 'checkbox' ? [['on','On'],['off','Off']] : [...node.options].map(opt => [opt.value,opt.text]);
    const setting = {node, name, choices};
    for (const alias of [name,controlLabel(node),...aliases]) prefNames.set(labelKey(alias), setting);
    for (const [value,label] of choices) {
      const key = 'setting:' + id + ':' + value;
      catalog.set(key, 'Set ' + name + ' to ' + label);
      preferenceChoices.set(key, {node,value});
    }
  }
  function settingCommand(phrase) {
    const command = labelKey(phrase);
    const assign = /^set (.+?) (?:to |= ?)(.+)$/.exec(command);
    const toggle = /^(enable|disable|turn on|turn off) (.+)$/.exec(command);
    if (!assign && !toggle) return;
    const setting = prefNames.get(assign ? assign[1] : toggle[2]);
    if (!setting) return;
    const value = assign ? assign[2] : /^(enable|turn on)$/.test(toggle[1]) ? 'on' : 'off';
    const chosen = setting.choices.find(([key,label]) => [labelKey(key),labelKey(label)].includes(value));
    if (!chosen) throw Error('Choose a value for ' + setting.name + ' from ' + setting.choices.map(([,label]) => label).join(', ') + '.');
    return {id:'setting:' + setting.node.id + ':' + chosen[0]};
  }
  function validateSettings(steps) {
    let refresh = el('settings-refresh').checked;
    for (const {id} of steps) {
      if (id.startsWith('prefs:refresh-')) refresh = id.endsWith('-on');
      const choice = preferenceChoices.get(id);
      if (choice?.node.id === 'settings-refresh') refresh = choice.value === 'on';
      if (choice?.node.id === 'settings-interval' && !refresh)
        throw Error('USB refresh interval is disabled. Enable automatic device refresh first.');
    }
  }
  function applySetting(id) {
    const {node,value} = preferenceChoices.get(id);
    if (node.disabled) throw Error(controlLabel(node) + ' is disabled. Enable its prerequisite in Settings first.');
    if (node.type === 'checkbox') node.checked = value === 'on';
    else {
      if (![...node.options].some(opt => opt.value === value && !opt.disabled)) throw Error('That setting value is no longer available.');
      node.value = value;
    }
    node.dispatchEvent(new Event('change', {bubbles:true}));
  }

  const dialogRoutes = {
    'deleted-recovery': (phone, fromImage) => openDeletedRecovery({phone:fromImage ? null : phone, fromImage}),
    'android-history-dialog': phone => openAndroidMediaHistory(phone),
    'phone-copies': phone => openPhoneCopies(phone),
    'phone-details-dialog': phone => openPhoneDetails(phone),
    'phone-connect-dialog': phone => { if (phone) openPhoneAuthorization(phone); },
    'phone-companion-dialog': () => el('phone-companion-dialog').showModal(),
    'batch-dialog': () => openBatch(),
    'terminal-dialog': phone => { if (phone && readyPhone(phone)) return openTerminal(phone); },
    'model-manager': () => window.openModelManager(),
  };
  const stableRoutes = '[data-capture-tab],[data-jump],[data-view],[data-forensic-route],[data-record-route],[data-storage-filter],[data-source-route]';
  const owners = [...document.querySelectorAll('.view, dialog')].filter(owner => owner.matches('.view') || Object.hasOwn(dialogRoutes,owner.id));
  for (const owner of owners) {
    const title = tidy(el(owner.getAttribute('aria-labelledby'))?.textContent || owner.querySelector('h1,h2')?.textContent);
    if (!title) continue;
    const groupName = owner.id;
    for (const node of owner.querySelectorAll('button,input,select,textarea,summary')) {
      if (node.closest('.view,dialog') !== owner || node.matches('[type=hidden]') || node.closest('#home-chat-form')) continue;
      const form = node.closest('form[id]');
      const stableField = form && (node.name || (node.tagName === 'BUTTON' && node.hasAttribute('value'))) && !node.closest('tbody');
      if (!node.id && !stableField && !node.matches(stableRoutes) && !node.matches('details > summary')) continue;
      const label = node.tagName === 'SUMMARY' ? tidy(node.textContent) : controlLabel(node);
      if (!label || /^(close|hide)$/i.test(label)) continue;
      const address = node.id || (stableField ? form.id + '-' + (node.name || node.value) + (node.type === 'radio' ? '-' + node.value : '')
        : node.tagName === 'SUMMARY' ? node.parentElement.id || labelKey(label) : labelKey(label));
      const id = 'locate:' + groupName + ':' + address;
      if (locations.has(id)) continue;
      const entry = {label,title,node,owner};
      locations.set(id,entry);
      catalog.set(id,'Show ' + label + ' in ' + title);
    }
  }

  const groupedLabels = new Map();
  for (const [id,entry] of locations) {
    const name = catalog.get(id);
    if (!groupedLabels.has(name)) groupedLabels.set(name,[]);
    groupedLabels.get(name).push([id,entry]);
  }
  for (const [name,matches] of groupedLabels) {
    if (matches.length < 2) continue;
    for (const [id,entry] of matches) {
      const parent = entry.node.closest('section,fieldset,header,[role=group]');
      const section = parent?.getAttribute('aria-label') || parent?.querySelector('h2,h3,legend')?.textContent;
      const detail = tidy(section || entry.node.id || entry.node.getAttribute('data-capture-tab'));
      catalog.set(id,name + ' · ' + detail);
    }
  }

  // Read only the named action tiles. File lists, case records and device identifiers
  // are never used as command labels. Tiles are rebuilt on each device refresh.
  const dynamicIds = new Set();
  function syncPhone(phone) {
    for (const id of dynamicIds) { locations.delete(id); catalog.delete(id); }
    dynamicIds.clear();
    if (!phone || !currentPhone() || phoneKey(phone) !== phoneKey(currentPhone())) return;
    for (const containerId of ['phone-management','phone-quick-actions','phone-export-categories']) {
      const container = el(containerId);
      const owner = el('my-devices');
      const area = containerId === 'phone-export-categories' ? 'Saved exports' : 'My devices';
      for (const tile of container.querySelectorAll('button.phone-category')) {
        const label = tidy(tile.querySelector('strong')?.textContent);
        if (!label) continue;
        const id = 'locate:' + containerId + ':' + labelKey(label);
        locations.set(id,{label,title:area,owner,container});
        catalog.set(id,'Show ' + label + ' in ' + area);
        dynamicIds.add(id);
      }
    }
  }
  function locateCommand(phrase) {
    const match = /^(?:show|locate|find control|go to control) (.+)$/.exec(labelKey(phrase));
    if (!match) return;
    const matches = [...locations].filter(([id,entry]) => [catalog.get(id).slice(5),entry.label,entry.label + ' in ' + entry.title,
      entry.label + ' in ' + entry.owner.id].some(alias => labelKey(alias) === match[1]));
    if (matches.length > 1) throw Error('Several controls match. Use the command directory to choose a workspace.');
    if (matches.length) return {id:matches[0][0]};
  }
  async function locate(id,phone,fromImage,openView) {
    const {node:original,owner,label,title,container} = locations.get(id);
    const node = container ? [...container.querySelectorAll('button.phone-category')].find(tile => controlLabel(tile) === label) : original;
    if (!node?.isConnected) throw Error('That control changed. Open the workspace again.');
    if (owner.matches('dialog')) {
      await dialogRoutes[owner.id](phone,fromImage);
      if (!owner.open) throw Error('Select a compatible connected phone to open ' + title + '.');
    } else {
      const analysis = node.closest('#forensics > section[tabindex]');
      if (analysis) openAnalysis(analysis.id);
      else {
        if (owner.hidden) await openView(owner.id);
        const tab = node.closest('#capture .capture-panel');
        if (tab) showCaptureTab(tab.id.replace('capture-panel-',''));
      }
    }
    for (let ancestor=node.parentElement; ancestor && ancestor !== owner; ancestor=ancestor.parentElement) {
      if (ancestor.tagName === 'DETAILS') ancestor.open = true;
    }
    if (owner.hidden || !node.getClientRects().length) {
      status(label + ' becomes available after choosing a compatible source or mode in ' + title + '.');
      return;
    }
    node.scrollIntoView({block:'center'});
    if (!node.disabled) node.focus({preventScroll:true});
    status(node.disabled ? label + ' is disabled until its required inputs are ready.' : 'Review ' + label + ' in ' + title + '.');
  }

  function groupOf(id) {
    if (locations.has(id)) return locations.get(id).owner.id;
    if (id.startsWith('setting:')) return 'settings-values';
    return id.startsWith('view:') ? 'workspaces' : 'actions';
  }
  const fixedGroups = [['actions','Actions'],['workspaces','Workspaces'],['settings-values','Change settings']];
  const groups = new Map(fixedGroups);
  for (const {owner,title} of locations.values()) groups.set(owner.id,title);
  for (const [value,label] of groups) group.add(new Option(label,value));
  function render() {
    const terms = labelKey(query.value).split(' ').filter(Boolean);
    const results = [...catalog].filter(([id,label]) => !id.startsWith('prefs:') && (!group.value || group.value === groupOf(id))
      && terms.every(term => labelKey(label + ' ' + groups.get(groupOf(id))).includes(term)));
    list.replaceChildren();
    for (const [id,label] of results.slice(0,limit)) {
      const button = text('button',label);
      button.type = 'button';
      button.dataset.commandId = id;
      button.onclick = () => { directory.open = false; choose(id); el('composer-apply').focus(); };
      list.append(button);
    }
    el('composer-directory-count').textContent = results.length === 1 ? '1 matching command' : results.length + ' matching commands';
    more.hidden = results.length <= limit;
  }
  function filter() { limit = 24; render(); }
  query.oninput = filter;
  // Enter in the filter stays inside the directory.
  query.onkeydown = event => { if (event.key === 'Enter') { event.preventDefault(); list.querySelector('button')?.focus(); } };
  group.onchange = filter;
  more.onclick = () => { limit += 48; render(); };
  directory.ontoggle = () => { if (directory.open) render(); };
  function showList(settings) {
    directory.open = true;
    query.value = '';
    group.value = settings ? 'settings-values' : '';
    filter();
    query.focus();
  }
  return {settingCommand,validateSettings,applySetting,locateCommand,locate,showList,syncPhone};
}
