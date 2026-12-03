'use strict';

(() => {
  const pageLength = 80;
  let review = null,
    matches = [],
    chosen = new Set(),
    findingPage = 0,
    exporting = false;
  function openScanFindings(report) {
    review = report;
    chosen.clear();
    findingPage = 0;
    el('findings-source').textContent =
      report.source + (report.partial ? ' · Partial coverage' : '');
    el('findings-search').value = '';
    el('findings-status').textContent = '';
    const labels = new Set(report.items.flatMap((item) => item.evidence));
    el('findings-evidence').replaceChildren(
      new Option('All evidence', ''),
      ...Array.from(labels)
        .sort()
        .map((l) => new Option(l, l)),
    );
    filterFindings();
    el('scan-findings').showModal();
  }
  function filterFindings() {
    const label = el('findings-evidence').value,
      query = el('findings-search').value.trim().toLocaleLowerCase();
    matches = review.items
      .map((item, index) => ({ item, index }))
      .filter(
        ({ item }) =>
          (!label || item.evidence.includes(label)) &&
          item.name.toLocaleLowerCase().includes(query),
      );
    findingPage = 0;
    renderFindings();
  }
  function renderFindings() {
    const count = matches.length,
      start = findingPage * pageLength;
    el('findings-count').textContent =
      (count
        ? start + 1 + '–' + Math.min(start + pageLength, count) + ' of ' + count
        : '0 matches') +
      ' · ' +
      chosen.size +
      ' selected';
    el('findings-body').replaceChildren(
      ...matches.slice(start, start + pageLength).map(({ item, index }) => {
        const tr = document.createElement('tr'),
          cell = document.createElement('td'),
          check = document.createElement('input');
        check.type = 'checkbox';
        check.disabled = item.recoverable === false;
        check.checked = chosen.has(index);
        check.setAttribute('aria-label', 'Select ' + item.name);
        check.onchange = () => {
          if (check.checked) chosen.add(index);
          else chosen.delete(index);
          renderFindings();
          el('findings-body')
            .querySelectorAll('input')
            [matches.findIndex((m) => m.index === index) - start]?.focus();
        };
        const evidenceCell = text('td', item.evidence.join(' · '));
        if (item.recoverable === false)
          evidenceCell.append(
            text('small', ' · Record only, content unavailable'),
          );
        if (item.observations?.length) {
          const details = document.createElement('details');
          details.append(
            text('summary', 'Source details'),
            text('pre', JSON.stringify(item.observations, null, 2)),
          );
          evidenceCell.append(details);
        }
        cell.append(check);
        tr.append(
          cell,
          text('td', item.name),
          evidenceCell,
          text('td', item.bytes == null ? '—' : size(item.bytes)),
        );
        return tr;
      }),
    );
    el('findings-export').disabled = exporting || !chosen.size;
    el('findings-back').disabled = !findingPage;
    el('findings-next').disabled = start + pageLength >= count;
  }
  el('findings-evidence').onchange = filterFindings;
  el('findings-search').oninput = filterFindings;
  el('findings-next').onclick = () => {
    findingPage++;
    renderFindings();
  };
  el('findings-back').onclick = () => {
    findingPage--;
    renderFindings();
  };
  el('findings-select').onclick = () => {
    for (const m of matches)
      if (m.item.recoverable !== false) chosen.add(m.index);
    renderFindings();
  };
  el('findings-clear').onclick = () => {
    chosen.clear();
    renderFindings();
  };
  el('findings-export').onclick = async () => {
    if (exporting || !chosen.size) return;
    exporting = true;
    el('findings-close').disabled = true;
    renderFindings();
    try {
      const result = await invoke('save_review_selection', {
        token: review.token,
        indices: [...chosen],
      });
      el('findings-status').textContent = result
        ? result.saved +
          ' saved · ' +
          result.failed +
          ' failed · ' +
          result.output
        : 'Save canceled.';
    } catch (e) {
      el('findings-status').textContent = String(e);
    } finally {
      exporting = false;
      el('findings-close').disabled = false;
      renderFindings();
    }
  };
  el('findings-close').onclick = () => el('scan-findings').close();
  el('scan-findings').oncancel = (e) => {
    if (exporting) e.preventDefault();
  };
  el('scan-findings').onclose = () => {
    const token = review?.token;
    review = null;
    matches = [];
    chosen.clear();
    el('findings-body').replaceChildren();
    if (token)
      invoke('close_scan_review', { token }).catch((e) =>
        status(String(e), 'error'),
      );
  };
  el('review-phone-scan').onclick = () =>
    run('Scanning the selected phone…', async () => {
      const phone = fileBrowserConnection?.phone;
      if (!phone)
        throw Error('Reconnect the selected phone and refresh its files.');
      const result = await invoke('scan_phone_for_review', {
        id: phone.target,
        transport: phone.transport,
        volume: el('browse-volume').value,
        method: el('review-phone-method').value,
      });
      result.source = phone.name + ' · ' + result.source;
      openScanFindings(result);
    });

  const chatKinds = new Set([
    'android_sms',
    'ios_sms',
    'whatsapp_export',
    'whatsapp_database',
    'messenger_export',
    'telegram_export',
    'snapchat_export',
    'chat_transcript',
  ]);
  let threads = [],
    currentThread = null,
    messagePage = 0;
  function conversationAddress(kind, row) {
    if (kind === 'snapchat_export') {
      const participants = [row.from, row.to]
        .filter((v) => typeof v === 'string')
        .sort();
      return [
        JSON.stringify([row.group, ...participants]),
        participants.join(' ↔ ') || row.group || 'Snapchat conversation',
      ];
    }
    const id =
      row.conversation_id ?? row.conversation ?? row.party ?? row.party_id;
    return [
      id == null ? 'export' : typeof id + ' ' + String(id),
      String(
        row.conversation ||
          row.party ||
          (id != null ? 'Conversation ' + id : 'Exported conversation'),
      ),
    ];
  }
  function messageFields(row, kind) {
    const own =
      row.outgoing === 1 ||
      row.outgoing === true ||
      (kind === 'android_sms' && row.direction === 2);
    const sender = own
      ? 'Device owner'
      : row.sender ||
        row.from ||
        row.party ||
        row.sender_id ||
        (row.party_id != null
          ? 'Handle ' + row.party_id
          : 'Sender unavailable');
    let stamp =
      row.time_raw ?? row.created ?? row.time ?? row.timestamp_ms ?? '';
    let order = null;
    if (
      row.timestamp_ms != null ||
      (row.time != null && ['android_sms', 'whatsapp_database'].includes(kind))
    ) {
      order = Number(row.timestamp_ms ?? row.time);
      if (Number.isFinite(new Date(order).valueOf()))
        stamp = new Date(order).toISOString();
    } else if (row.unix_time_raw != null)
      order = Number(row.unix_time_raw) * 1000;
    else if (kind === 'ios_sms' && row.time != null) {
      order = Number(row.time);
      stamp = 'Apple time ' + row.time;
    }
    const body =
      row.text ||
      row.transcript_text ||
      row.attachment_reference ||
      (row.attachment_count
        ? 'Attachments: ' + row.attachment_count
        : 'No message text in this record');
    return {
      sender: String(sender),
      stamp: String(stamp),
      order: Number.isFinite(order) ? order : null,
      body: String(body),
      own,
      id: row.id ?? row.source_line,
      reply: row.reply_to_message_id,
    };
  }
  function showConversationReport(report, source) {
    if (
      !report ||
      !chatKinds.has(report.kind) ||
      !Array.isArray(report.records) ||
      report.records.length > 20000 ||
      !report.records.every(
        (r) => r && typeof r === 'object' && !Array.isArray(r),
      )
    )
      throw Error(
        'Choose an exported OmniRecovery chat records report (up to 20,000 messages).',
      );
    const groups = new Map();
    for (const row of report.records) {
      const [id, title] = conversationAddress(report.kind, row);
      if (!groups.has(id))
        groups.set(id, { title, members: new Set(), messages: [] });
      const group = groups.get(id),
        msg = messageFields(row, report.kind);
      group.members.add(msg.sender);
      group.messages.push(msg);
    }
    threads = [...groups.values()];
    for (const t of threads) {
      if (t.messages.every((m) => m.order !== null))
        t.messages.sort((a, b) => a.order - b.order);
    }
    el('conversation-source').textContent =
      source +
      ' · ' +
      report.records.length +
      ' records' +
      (report.has_more ? ' · Partial import' : '') +
      (report.source_sha256 ? ' · Source SHA-256 ' + report.source_sha256 : '');
    el('conversation-find').value = '';
    el('message-find').value = '';
    currentThread = threads[0] || null;
    messagePage = 0;
    renderThreads();
    el('conversation-dialog').showModal();
  }
  function renderThreads() {
    const query = el('conversation-find').value.toLocaleLowerCase();
    const list = threads.filter((t) =>
      [t.title, ...t.members].join(' ').toLocaleLowerCase().includes(query),
    );
    if (!list.includes(currentThread)) {
      currentThread = list[0] || null;
      messagePage = 0;
    }
    el('conversation-list').replaceChildren(
      ...list.map((t) => {
        const label =
          t.title === 'Exported conversation'
            ? [...t.members].slice(0, 3).join(', ')
            : t.title;
        const b = text('button', label + ' (' + t.messages.length + ')');
        b.setAttribute('aria-pressed', String(t === currentThread));
        b.onclick = () => {
          currentThread = t;
          messagePage = 0;
          el('message-find').value = '';
          renderThreads();
        };
        return b;
      }),
    );
    renderMessages();
  }
  function renderMessages() {
    const q = el('message-find').value.trim().toLocaleLowerCase();
    const messages = (currentThread?.messages || []).filter(
      (m) =>
        !q ||
        [m.sender, m.body, m.id].join(' ').toLocaleLowerCase().includes(q),
    );
    const start = messagePage * pageLength;
    el('conversation-name').textContent =
      currentThread?.title || 'No matching conversation';
    el('message-count').textContent = messages.length
      ? start +
        1 +
        '–' +
        Math.min(start + pageLength, messages.length) +
        ' of ' +
        messages.length +
        ' messages'
      : '0 messages';
    el('conversation-messages').replaceChildren(
      ...messages.slice(start, start + pageLength).map((m) => {
        const entry = document.createElement('li');
        if (m.own) entry.className = 'outgoing-message';
        entry.append(
          text('strong', m.sender),
          text(
            'small',
            [
              m.stamp,
              m.id != null ? 'Record ' + m.id : '',
              m.reply != null ? 'Reply to ' + m.reply : '',
            ]
              .filter(Boolean)
              .join(' · '),
          ),
          text('p', m.body),
        );
        return entry;
      }),
    );
    el('conversation-messages').scrollTop = 0;
    el('message-back').disabled = !messagePage;
    el('message-next').disabled = start + pageLength >= messages.length;
  }
  el('conversation-find').oninput = renderThreads;
  el('message-find').oninput = () => {
    messagePage = 0;
    renderMessages();
  };
  el('message-back').onclick = () => {
    messagePage--;
    renderMessages();
  };
  el('message-next').onclick = () => {
    messagePage++;
    renderMessages();
  };
  el('conversation-close').onclick = () => el('conversation-dialog').close();
  el('conversation-dialog').onclose = () => {
    threads = [];
    currentThread = null;
    el('conversation-list').replaceChildren();
    el('conversation-messages').replaceChildren();
  };
  el('inspect-conversation').onclick = () =>
    run('Reading conversation history…', async () => {
      const kind = el('record-kind').value;
      if (!chatKinds.has(kind) || !selections.has('artifact'))
        throw Error('Choose a chat profile and an export file first.');
      const records = await invoke('inspect_export_records', {
        kind,
        conversation: true,
      });
      chatRecords = records;
      renderChatRecords();
      showConversationReport(records, el('record-file-name').textContent);
    });
  el('load-chat-report').onchange = (e) => {
    const file = e.target.files[0];
    e.target.value = '';
    if (file)
      run('Opening saved conversation report…', async () => {
        if (file.size > 96 * 1024 * 1024)
          throw Error('Saved chat reports can be up to 96 MiB.');
        showConversationReport(JSON.parse(await file.text()), file.name);
      });
  };

  window.openScanFindings = openScanFindings;
})();
