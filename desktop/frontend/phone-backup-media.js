'use strict';

el('phone-backup-media').onclick = () => run('Recovering media from a phone backup…', async () => {
  const status = el('backup-media-status');
  status.hidden = true;
  const report = await withJobProgress(el('backup-media-progress'), 'phone-backup-media-progress',
    'Choose the source backup and a separate output folder', jobId => invoke('scan_phone_backup_media', {jobId}));
  if (!report) return 'Canceled.';
  status.textContent = (report.partial ? 'Partial scan. ' : '') + number.format(report.unique) +
    ' unique media files saved from ' + number.format(report.observations) + ' backup entries. ' +
    number.format(report.skipped) + ' unavailable, empty or over the scan limit. ' +
    (report.cache_objects_checked ? number.format(report.cache_objects_saved) + ' cache objects validated by content, ' + number.format(report.cache_objects_unrecognized) + ' unrecognized or incomplete. ' : '') + 'Report saved to ' + report.manifest;
  status.hidden = false;
  return 'Backup media recovery finished.';
});
