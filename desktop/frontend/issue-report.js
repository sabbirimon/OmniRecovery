(() => {
  const form = document.getElementById('issue-form');
  const field = name => form.elements.namedItem(name);
  const message = form.querySelector('[role=status]');
  const native = async (action, title = '', body = '') => {
    if (window.omni) {
      const reply = await window.omni.issueReport(action, title, body);
      if (!reply.ok) throw new Error(reply.error);
      return reply.result;
    }
    return window.__TAURI__.core.invoke('issue_report', {action, title, body});
  };
  const say = value => { message.textContent = String(value); };
  const crash = field('crashes');
  crash.disabled = true;
  native('status').then(value => { crash.checked = value === 'true'; crash.disabled = false; }).catch(say);
  native('flush').catch(say);
  for (const event of ['error', 'unhandledrejection']) {
    window.addEventListener(event, () => { if (crash.checked) native('ui-fault').catch(() => {}); });
  }
  crash.onchange = async () => {
    crash.disabled = true;
    try { await native(crash.checked ? 'enable' : 'disable'); say('Crash reporting preference saved.'); }
    catch (error) { crash.checked = !crash.checked; say(error); }
    finally { crash.disabled = false; }
  };
  field('recent').onclick = async () => {
    try {
      const lines = (await window.__TAURI__.core.invoke('activity_logs', {trash:false})).slice(0, 20)
        .map(item => [new Date(item.started_ms).toISOString(), item.operation, item.outcome].join(' · '));
      if (!lines.length) { say('No recent activity is available.'); return; }
      field('logs').value = [field('logs').value, ...lines].filter(Boolean).join('\n').slice(0, 32000);
      say('Recent activity added. Review the text before publishing.');
    } catch (error) { say(error.message || error); }
  };
  field('attachment').onchange = async event => {
    const file = event.target.files[0];
    event.target.value = '';
    if (!file) return;
    try {
      if (file.size > 32000) throw new Error('Select a text log under 32 KB or paste the relevant lines below.');
      const excerpt = new TextDecoder('utf-8', {fatal:true}).decode(await file.arrayBuffer());
      const combined = [field('logs').value, excerpt].filter(Boolean).join('\n');
      if (combined.includes('\0') || combined.length > 32000) throw new Error('Paste a shorter plain-text excerpt.');
      field('logs').value = combined;
      say('Review the text below. Remove anything you want to keep private.');
    } catch (error) { say(error); }
  };
  form.onsubmit = async event => {
    event.preventDefault();
    const action = event.submitter?.value || 'browser';
    const title = field('title').value.trim();
    const logs = field('logs').value.trim();
    const body = [field('description').value.trim(), logs && 'Process log or additional details\n\n' + logs].filter(Boolean).join('\n\n');
    const buttons = [...form.querySelectorAll('button')];
    buttons.forEach(button => { button.disabled = true; });
    try {
      if (new TextEncoder().encode(body).length > 50000 && action !== 'tracker') throw new Error('Shorten the report to 50 KB.');
      if (action === 'copy') { await navigator.clipboard.writeText(body); say('Report details copied.'); }
      else { say('Opening report…'); say(await native(action, title, body)); }
    } catch (error) { say(error.message || error); }
    finally { buttons.forEach(button => { button.disabled = false; }); }
  };
})();

(() => {
  const status = document.getElementById('donate-status');
  document.getElementById('sponsor-open').addEventListener('click', async () => {
    status.textContent = '';
    const title = 'Sponsorship offer';
    const body = 'What can you offer?\n\nHow could it help the project?\n';
    try {
      if (window.omni) {
        const reply = await window.omni.issueReport('browser', title, body);
        if (!reply.ok) throw new Error(reply.error);
      } else {
        await window.__TAURI__.core.invoke('issue_report', {action:'browser', title, body});
      }
    } catch (error) {
      status.textContent = error.message || String(error);
    }
  });
})();
