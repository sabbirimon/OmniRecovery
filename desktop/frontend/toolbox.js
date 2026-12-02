'use strict';

const searchTools = document.getElementById('tool-search');
const toolbox = document.getElementById('toolbox');
const searchableGroups = toolbox.querySelectorAll('.primary-workflows, .workbench-panel');
searchTools.addEventListener('input', () => {
  const query = searchTools.value.trim().toLocaleLowerCase();
  let found = false;
  for (const group of searchableGroups) {
    const tiles = group.querySelectorAll('.primary-workflow, .workflow-link, .source-tile');
    if (!tiles.length) {
      group.hidden = Boolean(query);
      continue;
    }
    let visible = 0;
    const groupName = group.querySelector('summary, h2')?.textContent.toLocaleLowerCase() || '';
    for (const tile of tiles) {
      tile.hidden = Boolean(query) && !groupName.includes(query) && !tile.textContent.toLocaleLowerCase().includes(query);
      if (!tile.hidden) visible++;
    }
    group.hidden = visible === 0;
    found ||= visible > 0;
    if (group instanceof HTMLDetailsElement) {
      if (query && group.dataset.searchOpen === undefined) group.dataset.searchOpen = String(group.open);
      if (query && visible) group.open = true;
      if (!query && group.dataset.searchOpen !== undefined) {
        group.open = group.dataset.searchOpen === 'true';
        delete group.dataset.searchOpen;
      }
    }
  }
  document.getElementById('tool-search-empty').hidden = !query || found;
});

const checkedEngines = () => [...el('image-suite-panel').querySelectorAll('input:checked')].map(input => input.value);
el('image-suite-panel').addEventListener('change', controls);
pick('mobile-source-picker', 'leapp_export', 'leapp-export-name', () => {});
let lastMobileSource, lastImageSource;
document.addEventListener('selection-changed', () => {
  const mobile = selections.get('leapp_export');
  if (mobile !== lastMobileSource) {
    el('mobile-suite-source').textContent = mobile?.name || '';
    el('mobile-suite-result').textContent = '';
    lastMobileSource = mobile;
  }
  const image = selections.get('evidence');
  if (image !== lastImageSource) el('image-suite-result').textContent = '';
  lastImageSource = image;
});
for (const mode of ['mobile', 'image']) {
  el('run-' + mode + '-suite').addEventListener('click', () => run('Analyzing the selected source…', async () => {
    const field = el(mode + '-suite-result');
    field.textContent = '';
    const result = await invoke('run_analysis_suite', { checks: mode === 'image' ? checkedEngines() : null });
    if (!result) return '';
    const lines = [];
    if (mode === 'mobile') lines.push(result.files_inventoried + ' files inventoried · ' + result.skipped_paths + ' skipped paths');
    lines.push(result.completed + ' completed · ' + result.failed + ' failed');
    for (const row of result.engines || []) lines.push(words(row.engine) + ' · ' + (row.error || row.status));
    lines.push('Saved to ' + result.output);
    field.textContent = lines.join('\n');
    return result.logging_warning || '';
  }));
}
