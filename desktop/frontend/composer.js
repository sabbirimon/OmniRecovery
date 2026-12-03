'use strict';

(() => {
  const dialog = el('composer-dialog');
  const input = el('composer-message');
  const reply = el('composer-response');
  const plan = el('composer-plan');
  const catalog = new Map();
  let proposed = [];
  let generation = 0;
  let pending = false;
  let imageName = '';
  const turns = [];
  let targetStamp = '';
  let lastCheck = null;
  let conversationScope = null;

  const views = ['toolbox','my-devices','devices','scan','forensics','automation','repair','compare','capture','transfer','records-review','logs','settings','device-doctor','security','service','sanitize','phone-files','live-screen','mirror','service-ios','service-android','service-firmware'];
  for (const view of views) {
    const title = el(view)?.querySelector('h1')?.textContent;
    if (title) catalog.set('view:' + view, 'Open ' + title);
  }
  for (const [key, label] of Object.entries({
    'combined:media':'Combined media scan', 'combined:photos':'Combined photo scan',
    'combined:videos':'Combined video scan', 'combined:audio':'Combined audio scan',
    'recover:media':'Recover deleted media', 'recover:photos':'Recover deleted photos',
    'recover:audio':'Recover deleted audio', 'recover:videos':'Recover deleted videos', 'recover:all':'Recover all deleted file types',
    'phone:photos':'Browse phone photos', 'phone:videos':'Browse phone videos',
    'phone:files':'Browse phone files', 'phone:trash':'Browse phone trash',
    'live:copies':'Find surviving media copies on this phone', 'live:trash':'Check phone trash',
    'image:pick':'Choose a disk image to scan', 'repair:inspect':'Inspect a damaged file',
    'agent:auto':'Set up automatic investigation', 'agent:review':'Set up reviewed investigation',
    'agent:manual':'Set up manual investigation', 'prefs:compact-on':'Turn on compact navigation',
    'prefs:compact-off':'Turn off compact navigation', 'prefs:refresh-on':'Turn on automatic device refresh',
    'prefs:refresh-off':'Turn off automatic device refresh', 'ref:recovery':'Look up PhotoRec documentation',
    'ref:android':'Look up Android storage documentation', 'ref:ios':'Look up iOS documentation',
    'ref:tsk':'Look up Sleuth Kit documentation', 'models:manage':'Manage models',
    'models:default':'Choose a default installed model', 'models:off':'Turn AI off',
  })) catalog.set(key,label);

  for (const [label,category] of livePhoneCategories) {
    if (!catalog.has('phone:' + category)) catalog.set('phone:' + category, 'Browse phone ' + label.toLowerCase());
  }
  function chooseCommand(id) {
    invalidate();
    input.value = catalog.get(id);
    stage([{id}]);
    suggest();
  }
  const directory = createComposerDirectory(catalog, chooseCommand);

  const localControlIds = new Set([
    'refresh-phones','refresh-devices','refresh-scan-phones','phone-files-details','phone-open-details',
    'phone-files-refresh','phone-live-next','phone-live-prev','phone-files-recover','portable-recover',
    'scan-combined','scan-combined-options','image-deleted-recovery','offline-deleted-recovery','toolbox-deleted-recovery','service-deleted',
    'pick-image','start-scan','demo-image','read-hex','pick-damaged','start-repair','pick-evidence',
    'list-fat','scan-to-agent','verify-evidence','scan-evidence','agent-preview','agent-list-models',
    'agent-model-fit','check-image-helpers','refresh-helper-list','choose-phone','batch-open',
    'portable-refresh','portable-up','refresh-acquisition','detect-normal-ios',
  ]);
  const navigationControl = 'button[data-view],button[data-jump],button[data-forensic-route],button[data-record-route],button[data-category],button[data-storage-filter],button[data-source-route],button.storage-row,button.inventory-device,button.library-shortcut';
  const normalize = value => String(value || '').trim().replace(/\s+/g,' ').toLowerCase();
  const visibleView = () => document.querySelector('.view:not([hidden])')?.id;
  function clickMatches(label) {
    return [...document.querySelectorAll('.view:not([hidden]) button, #workspace-nav button')].filter(button => {
      if (!button.getClientRects().length || getComputedStyle(button).visibility !== 'visible') return false;
      const names = [button.getAttribute('aria-label'),button.innerText,button.querySelector('strong')?.innerText];
      return names.some(name => normalize(name) === normalize(label));
    });
  }
  function clickCommand(label) {
    const matches = clickMatches(label);
    if (matches.length !== 1) throw Error(matches.length ? 'Several visible controls have that label. Choose the intended control in the workspace.'
      : 'No visible control matches that exact label on the current page.');
    const button = matches[0];
    if (button.disabled) throw Error('That control is disabled. Complete its required inputs first.');
    if (!localControlIds.has(button.id) && !button.matches(navigationControl))
      throw Error('Use this control directly in its workspace to review the operation.');
    return {id:'ui:click',label,target:button,view:visibleView()};
  }
  function clearPlan() {
    proposed = [];
    plan.hidden = true;
    plan.querySelector('ol').replaceChildren();
  }
  function stage(steps) {
    clearPlan();
    if (!steps.length || steps.some(step => !catalog.has(step.id) && !(step.id === 'ui:click' && step.target))) return;
    // A picker or tool workspace hands control back to the operator. It must be last.
    if (steps.slice(0,-1).some(step => !['prefs','view','setting'].includes(step.id.split(':')[0]))) {
      reply.textContent = 'Put the operation that opens a picker or recovery tool at the end of the plan.';
      return;
    }
    const phone = phoneForComposer();
    if (steps.some(step => step.id.startsWith('live:')) && !selectedLivePhone()) {
      reply.textContent = 'Select a connected Android phone in My devices, then review this command.';
      return;
    }
    const sourceName = phone?.name || (!el('scan').hidden && sourceSlot() === 'image' && selections.get('image')?.name);
    targetStamp = sourceContext();
    proposed = steps;
    for (const step of steps) {
      if (step.id.startsWith('live:')) {
        const detail = [phone.name, phone.transport === 'android' ? 'USB' : 'Paired Wi-Fi',
          step.folder || 'Internal shared storage', step.name, step.sha256 && ('SHA-256 ' + step.sha256 + ' · ' + step.bytes + ' bytes')].filter(Boolean).join(' · ');
        plan.querySelector('ol').append(text('li', catalog.get(step.id) + ' · ' + detail));
        continue;
      }
      if (step.id === 'models:default' && step.model) {
        plan.querySelector('ol').append(text('li','Set default model to ' + step.model));
        continue;
      }
      plan.querySelector('ol').append(text('li', (step.id === 'ui:click' ? 'Click “' + step.label + '”' : catalog.get(step.id)) + (step.path ? ' · ' + step.path : sourceName && /^(agent:|recover:|combined:|phone:|ui:click|view:(phone-files|live-screen|mirror)$)/.test(step.id) ? ' · ' + sourceName : '')));
    }
    plan.hidden = false;
  }
  function suggest() {
    const area = el('composer-suggestions');
    area.replaceChildren();
    const words = input.value.toLowerCase().trim().split(/\s+/);
    const options = input.value.trim()
      ? [...catalog].filter(([id, label]) => words.every(word => (id + ' ' + label).toLowerCase().includes(word))).slice(0,4)
      : (selectedLivePhone() ? ['live:copies','live:trash','recover:media','agent:review'] : ['recover:media','repair:inspect','view:settings','ref:recovery']).map(id => [id,catalog.get(id)]);
    for (const [id, label] of options) {
      const button = text('button',label);
      button.type = 'button';
      button.onclick = () => chooseCommand(id);
      area.append(button);
    }
  }
  function validFolder(folder) {
    return !folder || (folder.length <= 1024 && !/[\\\u0000-\u001f]/.test(folder)
      && folder.split('/').every(part => part && part !== '..' && part !== '.'));
  }
  function liveCommand(raw) {
    const phrase = raw.trim().replace(/[?]$/, '').replace(/\s+(?:on|from) (?:my |this |the |selected )?(?:android )?phone$/i,'');
    if (/^(?:(?:check|scan|inspect|count)(?: the| my)? (?:phone(?:'s)? |android )?(?:trash|recycle bin)|how many (?:items|files|photos) are in (?:my |the )?(?:phone )?trash)$/i.test(phrase))
      return {id:'live:trash'};
    const exact = /^(?:find|search for) (?:exact )?copies (?:by|with|matching) sha-?256\s+([0-9a-f]{64})\s+(?:and\s+)?(?:size\s+)?(\d{1,16})\s+bytes?(?:\s+in\s+(.+))?$/i.exec(phrase);
    if (exact) {
      const bytes = Number(exact[2]);
      const folder = exact[3]?.trim().replace(/^(["'])(.*)\1$/, '$2');
      if (!Number.isSafeInteger(bytes) || bytes < 1 || !validFolder(folder)) return null;
      return {id:'live:copies',sha256:exact[1].toLowerCase(),bytes,folder};
    }
    const copies = /^(?:find|search for|look for|check for) (?:surviving |remaining |matching )?(?:media |photo |video )?copies(?:\s+(?:of|named)\s+(.+))?$/i.exec(phrase);
    if (copies) {
      const fields = copies[1]?.split(/\s+in\s+(?=(?:["']?[\w.-]+\/)|[\w.-]+$)/i) || [];
      if (fields.length > 2) return null;
      const [name,folder] = fields.map(field => field.trim().replace(/^(["'])(.*)\1$/, '$2'));
      if (name && (name.length > 255 || /[\\/\u0000-\u001f]/.test(name))) return null;
      if (!validFolder(folder)) return null;
      return {id:'live:copies',name,folder};
    }
    if (/^(?:find|recover|search for|scan for) (?:my )?(?:permanently )?deleted (?:media|photos?|videos?|pictures?) (?:on|from) (?:my |this |the |selected )?(?:android )?phone[?]?$/i.test(raw.trim()))
      return {id:'live:copies'};
    return null;
  }

  function parseCommand(raw) {
    const phrase = raw.trim();
    const lower = phrase.toLowerCase();
    const model = /^set default (?:local )?model to(?:\s+(.+))?$/i.exec(phrase);
    if (model) {
      const tag = model[1]?.trim();
      if (!tag || tag.length > 160 || /\s|[\x00-\x1f\x7f]/.test(tag))
        throw Error('Enter the exact installed model tag, for example qwen2.5:0.5b.');
      return {id:'models:default',model:tag};
    }
    const setting = directory.settingCommand(phrase);
    if (setting) return setting;
    const live = liveCommand(phrase);
    if (live) return live;
    const exact = /^click\s+(.+)$/i.exec(phrase);
    if (exact) return clickCommand(exact[1].replace(/^[“"](.+)["”]$/, '$1'));
    const browse = /^(?:browse|show|open|list) (?:my |the )?(?:phone )?(photos|videos|files|trash)(?: (?:on|from) (?:my |the |this )?phone)?$/i.exec(lower);
    if (browse) return {id:'phone:' + browse[1]};
    for (const [id, label] of catalog) {
      if (id === lower || (!id.startsWith('locate:') && label.toLowerCase() === lower)) return {id};
    }
    const location = directory.locateCommand(phrase);
    if (location) return location;
    const combined = /^(?:(?:start|run|open) )?(?:a )?combined\b/.test(lower);
    if (combined || /^(recover|restore|undelete|find deleted|scan for deleted)\b/.test(lower)) {
      const match = /\s+from\s+(.+)$/i.exec(phrase);
      const goal = match ? lower.slice(0,match.index) : lower;
      const requested = [
        ['photos', /\b(photo|image|picture)s?\b/],
        ['videos', /\b(video|movie)s?\b/],
        ['audio', /\b(audio|music|sound|songs?|voice memos?)\b/],
      ].filter(([, pattern]) => pattern.test(goal));
      const scope = /\ball(\s+deleted)?\s+(file|type)|\beverything\b/.test(goal) ? 'all'
        : requested.length === 1 ? requested[0][0] : 'media';
      const path = match?.[1].trim().replace(/^(["'])(.*)\1$/, '$2');
      if (path && !/^(?:\/|[A-Za-z]:[\\/]|\\\\)/.test(path) &&
          !/^(?:(?:a|the|my|this)\s+)?(?:disk image|phone|storage|disk|sd card|image)$/i.test(path)) return null;
      return {id:combined ? 'combined:' + (scope === 'all' ? 'media' : scope) : 'recover:' + scope, path:path && /^(?:\/|[A-Za-z]:[\\/]|\\\\)/.test(path) ? path : ''};
    }
    if (/\b(guide|documentation|reference|look up|research)\b/.test(lower)) {
      if (/\bandroid\b/.test(lower)) return {id:'ref:android'};
      if (/\b(ios|iphone|ipad|apple)\b/.test(lower)) return {id:'ref:ios'};
      if (/\b(sleuth|tsk|fls)\b/.test(lower)) return {id:'ref:tsk'};
      if (/recovery|photorec/.test(lower)) return {id:'ref:recovery'};
    }
    if (/^(inspect|repair|check)\s.*(damaged|corrupt|file)/.test(lower)) return {id:'repair:inspect'};
    if (/^(pick|choose|select)\s.*image/.test(lower)) return {id:'image:pick'};
    if (/\b(agent|investigation|automation)\b/.test(lower) && /\b(manual|review|semi-automatic|automatic|auto)\b/.test(lower)) {
      return {id:'agent:' + (/manual/.test(lower) ? 'manual' : /review|semi-automatic/.test(lower) ? 'review' : 'auto')};
    }
    if (/\b(compact|automatic device refresh|auto refresh)\b/.test(lower)) {
      const setting = /compact/.test(lower) ? 'compact' : 'refresh';
      if (/\b(enable|on|disable|off)\b/.test(lower))
        return {id:'prefs:' + setting + '-' + (/\b(off|disable)\b/.test(lower) ? 'off' : 'on')};
    }
    const destination = lower.replace(/^(?:(?:open|show|visit|navigate to|go to)\s+)?(?:the\s+)?/, '').replace(/\s+(page|tab|panel)$/, '');
    for (const view of views) {
      const nav = document.querySelector('[data-view="' + view + '"] .nav-label');
      const aliases = [view.replaceAll('-',' '), catalog.get('view:' + view)?.slice(5), nav?.textContent];
      if (aliases.some(alias=>alias?.toLowerCase()===destination)) return {id:'view:' + view};
    }
    return null;
  }

  function phoneForComposer() {
    if (!el('scan').hidden && sourceSlot() !== 'phone') return;
    if (sourceSlot() === 'phone' && !el('scan').hidden)
      return [...usbPhones, ...wirelessPhones].find(phone => phoneKey(phone) === scanPhoneKey);
    return fileBrowserConnection?.phone && !el('phone-files').hidden ? fileBrowserConnection.phone : currentPhone();
  }
  function selectedLivePhone() {
    const selected = phoneForComposer();
    if (!selected || !['android','android_wireless'].includes(selected.transport)) return;
    return agentPhones().find(candidate => phoneKey(candidate) === phoneKey(selected));
  }
  function sourceContext() {
    const phone = phoneForComposer();
    if (phone) return phoneKey(phone);
    const slot = sourceSlot();
    // Separate picks may have the same basename and length in different cases.
    return selections.get(slot) || 'workspace:' + slot;
  }
  function clearAttachment() {
    imageName = '';
    el('composer-image').checked = false;
    el('composer-image').disabled = true;
    el('composer-image-name').textContent = '';
  }
  function clearConversation() {
    invalidate();
    clearAttachment();
    turns.length = 0;
    lastCheck = null;
    el('composer-live').hidden = true;
    el('composer-history').hidden = true;
    el('composer-history').querySelector('ol').replaceChildren();
  }
  function syncConversation() {
    const scope = sourceContext();
    if (conversationScope === scope) return;
    conversationScope = scope;
    clearConversation();
  }
  async function checkPhone(step, phone) {
    const active = selectedLivePhone();
    if (!phone || !active || phoneKey(active) !== phoneKey(phone))
      throw Error('Reconnect and select the Android phone to run this check.');
    const stamp = phoneKey(phone);
    const request = generation;
    const copies = step.id === 'live:copies';
    const args = {transport:phone.transport,id:phone.target};
    const search = {volume:'internal',folder:step.folder || null,name:step.name || null,
      sha256:step.sha256 || null,bytes:step.bytes || null};
    lastCheck = null;
    el('composer-live').hidden = true;
    reply.textContent = 'Reading shared storage on ' + phone.name + '…';
    const report = copies
      ? await invoke('find_phone_media_copies',{...args,...search})
      : await invoke('composer_phone_trash',args);
    if (generation !== request || !dialog.open) return;
    if (!selectedLivePhone() || phoneKey(selectedLivePhone()) !== stamp)
      throw Error('The phone disconnected or the selection changed. Select it again to repeat the check.');
    let observation, summary;
    if (copies) {
      const c = report.counts;
      observation = {check:'surviving_copies',exact_copies:c.exact_copies,
        name_candidates:c.name_candidates,location_candidates:c.location_candidates,partial:report.partial};
      summary = c.name_candidates + (c.name_candidates === 1 ? ' filename match' : ' filename matches')
        + ' · ' + c.location_candidates + (c.location_candidates === 1 ? ' location candidate. ' : ' location candidates. ');
      if (step.sha256) summary = c.exact_copies + (c.exact_copies === 1 ? ' copy matches ' : ' copies match ')
        + 'the supplied SHA-256 and length. ' + summary;
      if (c.name_candidates || c.location_candidates) summary += 'Filename and location candidates can be existing files or previews.';
      else if (!c.exact_copies) summary += 'This check found no surviving copy in the searched locations.';
    } else {
      observation = report;
      summary = report.listed_items + (report.listed_items === 1 ? ' item listed' : ' items listed') + ' in shared trash. ';
      summary += report.catalogue_queried
        ? 'Android reported ' + report.catalogue_rows_without_file + (report.catalogue_rows_without_file === 1
          ? ' additional catalogue row' : ' additional catalogue rows') + ' without a shared path.'
        : 'The Android media catalogue was unavailable.';
    }
    if (observation.partial) summary += ' Some locations could not be fully checked.';
    lastCheck = {stamp,phone,report,search,copies,observation};
    el('composer-live-heading').textContent = phone.name + ' · ' + (phone.transport === 'android' ? 'USB' : 'Paired Wi-Fi');
    el('composer-live-summary').textContent = summary;
    el('composer-live-open').textContent = copies ? 'Review and save copies…' : 'Browse phone trash';
    el('composer-live').hidden = false;
    reply.textContent = '';
  }
  el('composer-live-open').onclick = () => {
    if (!lastCheck || !selectedLivePhone() || phoneKey(selectedLivePhone()) !== lastCheck.stamp) {
      el('composer-live').hidden = true;
      reply.textContent = 'Select the phone and repeat the check to view its results.';
      return;
    }
    const {phone,report,search,copies} = lastCheck;
    dialog.close();
    if (copies) openPhoneCopies(phone,{report,...search});
    else openPhoneFiles(phone,'trash');
  };
  async function perform(step, phone, fromImage) {
    const [type, arg] = step.id.split(':');
    if (type === 'models') {
      if (arg === 'off' || (arg === 'default' && step.model)) {
        await window.setDefaultLocalModel(arg === 'off' ? '' : step.model);
        status(arg === 'off' ? 'AI is off. Built-in recovery tools are active.' : 'Default model set to ' + step.model + '.');
        return;
      }
      return window.openModelManager();
    }
    if (type === 'setting') return directory.applySetting(step.id);
    if (type === 'locate') return directory.locate(step.id,phone,fromImage,view => perform({id:'view:' + view},phone,fromImage));
    if (type === 'live') return checkPhone(step, phone);
    if (type === 'ref') {
      const request = generation;
      reply.textContent = 'Reading the official reference…';
      const ref = await invoke('composer_reference',{topic:arg});
      if (request !== generation || !dialog.open) return;
      reply.textContent = [ref.title, ref.summary, ref.url].filter(Boolean).join('\n');
      return;
    }
    if (type === 'ui') {
      const matches = clickMatches(step.label);
      if (visibleView() !== step.view || matches.length !== 1 || matches[0] !== step.target || step.target.disabled)
        throw Error('The control or page changed. Review your command again.');
      step.target.click();
      return;
    }
    if (type === 'phone') {
      if (!phone || !readyPhone(phone)) throw Error('Select a connected phone in My devices first.');
      if (phone.transport === 'ios') {
        if (arg === 'trash') throw Error('The trusted iOS connection exposes shared media. Check Recently Deleted in the Photos app on the phone.');
        if (!['photos','videos','files'].includes(arg)) throw Error('This file category requires an authorized Android phone.');
        showView('my-devices');
        window.openPortableIos(phone.target);
      } else openPhoneFiles(phone, arg);
      return;
    }
    if (type === 'prefs') {
      const [name, setting] = arg.split('-');
      savePreferences({[name]:setting === 'on'});
      return;
    }
    if (type === 'view') {
      if (arg === 'phone-files') {
        if (!phone || !readyPhone(phone)) throw Error('Select a connected phone in My devices to open its files.');
        if (phone.transport === 'ios') { showView('my-devices'); window.openPortableIos(phone.target); }
        else openPhoneFiles(phone, 'files');
      } else if (arg === 'live-screen') {
        if (!phone || !readyPhone(phone) || currentPhone()?.target !== phone.target) throw Error('Select a connected phone in My devices to open its live screen.');
        enlargePhone();
      } else if (arg === 'mirror') {
        if (phone?.transport === 'ios') throw Error('Screen mirror requires an Android device.');
        openMirrorTool(phone?.transport, phone?.target);
      }
      else showView(arg);
      return;
    }
    if (type === 'recover' || type === 'combined') {
      openDeletedRecovery({phone:fromImage ? null : phone, fromImage, scope:arg, method:type === 'combined' ? 'combined' : 'filesystem', path:step.path || ''});
      return;
    }
    if (type === 'agent') {
      if (phone && !phone.transport?.startsWith('android')) throw Error('The phone investigation supports Android. Open AI investigation and choose an image to examine an acquired iOS source.');
      openAgent(phone ? phoneKey(phone) : 'image');
      el('agent-mode').value = arg;
      el('agent-mode').dispatchEvent(new Event('change'));
      return;
    }
    if (type === 'image') {
      el('scan-source').value = 'image';
      scanSourceChanged();
      showView('scan');
      el('pick-image').click();
      return;
    }
    if (type === 'repair') {
      showView('repair');
      await run('Checking file structure and repair candidates…', async () => {
        if (!selections.has('damaged')) {
          const selected = await invoke('pick_source', {slot:'damaged'});
          if (!selected) return 'Selection canceled.';
          setSelection('damaged', selected, 'damaged-name', 'Choose a file.');
        }
        return assessRepair(false);
      });
    }
  }

  function invalidate() {
    generation++;
    pending = false;
    el('composer-send').disabled = false;
    clearPlan();
    reply.textContent = '';
  }
  function showComposer() {
    if (busy || dialog.open || document.querySelector('dialog[open]')) return;
    invalidate();
    syncConversation();
    directory.syncPhone(phoneForComposer());
    suggest();
    dialog.showModal();
    input.focus();
  }
  el('composer-open').onclick = showComposer;
  el('composer-close').onclick = () => dialog.close();
  dialog.addEventListener('close',invalidate);
  document.addEventListener('keydown', event => {
    if ((event.metaKey || event.ctrlKey) && !event.altKey && event.key.toLowerCase() === 'k' && !event.repeat) {
      event.preventDefault();
      showComposer();
    }
  });
  input.oninput = () => { invalidate(); suggest(); };
  input.onkeydown = event => {
    if (event.key === 'Enter' && !event.shiftKey && !event.isComposing) {
      event.preventDefault();
      el('composer-form').requestSubmit();
    }
  };
  el('composer-provider').onchange = () => {
    invalidate();
    const local = el('composer-provider').value === 'local';
    el('composer-local').hidden = !local;
    el('composer-send').textContent = local ? 'Ask local model' : 'Review command';
  };
  el('composer-model').oninput = invalidate;
  el('composer-image').onchange = invalidate;
  el('composer-pick').onclick = async () => {
    const button = el('composer-pick');
    if (button.disabled) return;
    button.disabled = true;
    syncConversation();
    invalidate();
    const request = generation;
    const scope = sourceContext();
    clearAttachment();
    try {
      const picked = await invoke('pick_source',{slot:'composer_image'});
      if (picked && dialog.open && request === generation && scope === sourceContext()) {
        imageName = picked.name;
        el('composer-image-name').textContent = imageName;
        el('composer-image').disabled = false;
        el('composer-image').checked = true;
      }
    } catch (error) { if (request === generation && scope === sourceContext()) reply.textContent = String(error); }
    finally { button.disabled = false; }
  };
  el('composer-form').onsubmit = async event => {
    event.preventDefault();
    if (pending) return;
    invalidate();
    syncConversation();
    const rawMessage = input.value.trim();
    const shortcut = /^\/(?:run|command)\s+(.+)$/i.exec(rawMessage);
    const message = shortcut ? shortcut[1].trim() : rawMessage;
    if (!message) { reply.textContent = 'Enter a command or choose one above.'; return; }
    const help = /^(?:\/?(?:commands|help)|(?:list|browse|show)(?: all)? (commands|settings commands)|list (settings))$/i.exec(message);
    if (help) { directory.showList(/settings/i.test(message)); return; }
    if (shortcut || /^(?:manage models$|turn AI off$|set default (?:local )?model to\b)/i.test(message) || el('composer-provider').value === 'commands') {
      let steps;
      try {
        steps = message.split(/\s+(?:and then|then)\s+/i).map(parseCommand);
      } catch (error) {
        reply.textContent = error.message;
        return;
      }
      if (steps.length > 6 || steps.some(step => !step)) {
        reply.textContent = 'Choose a matching command or use a local model for an open-ended question. Separate steps with “then”.';
      } else stage(steps);
      return;
    }
    const model = el('composer-model').value.trim();
    if (!model) { reply.textContent = 'Enter the model ID installed in local Ollama.'; return; }
    const request = generation;
    pending = true;
    el('composer-send').disabled = true;
    reply.textContent = 'Waiting for the local model…';
    try {
      const withImage = Boolean(imageName && el('composer-image').checked);
      const previous = turns.at(-1);
      const followup = previous ? 'Previous question: ' + previous.question + '\nPrevious reply: ' + previous.answer.slice(0,800) + '\nCurrent question: ' + message : message;
      const question = new TextEncoder().encode(followup).length <= 4096 ? followup : message;
      const scope = sourceContext();
      const context = lastCheck && selectedLivePhone() && phoneKey(selectedLivePhone()) === lastCheck.stamp
        ? {observation:lastCheck.observation} : {};
      const result = await invoke('composer_assist',{message:question,model,image:withImage,...context});
      if (generation !== request || !dialog.open || scope !== sourceContext()) return;
      turns.push({question:message,answer:result.reply});
      if (turns.length > 8) turns.shift();
      const history = el('composer-history');
      history.hidden = false;
      history.querySelector('ol').replaceChildren(...turns.map(turn => {
        const row = document.createElement('li');
        row.append(text('strong',turn.question), text('p',turn.answer));
        return row;
      }));
      reply.textContent = result.reply;
      if (catalog.has(result.action)) {
        const explicit = liveCommand(message);
        const name = result.action === 'live:copies' && typeof result.filename === 'string'
          && message.includes(result.filename) ? result.filename : undefined;
        stage([explicit?.id === result.action ? explicit : {id:result.action,name}]);
      }
    } catch (error) { if (request === generation) reply.textContent = String(error); }
    finally { if (request === generation) { pending = false; el('composer-send').disabled = false; } }
  };
  el('composer-clear').onclick = clearConversation;
  el('composer-apply').onclick = async () => {
    if (!proposed.length || busy || pending) return;
    const steps = proposed;
    const phone = phoneForComposer();
    const fromImage = !el('scan').hidden && sourceSlot() === 'image';
    const stamp = sourceContext();
    if (steps.some(step => /^(agent:|recover:|combined:|phone:|live:|locate:|ui:click|view:(phone-files|live-screen|mirror)$)/.test(step.id)) && stamp !== targetStamp) {
      clearPlan();
      reply.textContent = 'The selected source changed. Review your command again.';
      return;
    }
    const keepOpen = /^(ref:|live:)/.test(steps.at(-1).id);
    clearPlan();
    if (!keepOpen) dialog.close();
    const request = generation;
    if (keepOpen) { pending = true; el('composer-send').disabled = true; }
    try {
      directory.validateSettings(steps);
      for (const step of steps) await perform(step, phone, fromImage);
    } catch (error) {
      const message = error?.message || String(error);
      if (dialog.open && generation === request) reply.textContent = message;
      else if (!keepOpen) status(message, 'error');
    } finally {
      if (keepOpen && generation === request) {
        pending = false;
        el('composer-send').disabled = false;
      }
    }
  };
})();
