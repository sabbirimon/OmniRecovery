"""Check the progress dialog through the normal scan, carve and save buttons."""
from pathlib import Path
import os
from playwright.sync_api import expect, sync_playwright

root = Path(__file__).resolve().parents[2]
fixture = Path(__file__).with_name('forensic-fixture.js').read_text() + """
const core = window.__TAURI__.core.invoke;
const handlers = new Map();
window.__TAURI__.event = {listen: async (channel,fn) => {
  handlers.set(channel,fn);return () => handlers.delete(channel);
}};
window.__TAURI__.core.invoke = async (name,args)=>{
  if(name==='media_saving_available')return true;
  if(name==='discover_phones')return {phones:[]};
  if(name==='scan_phone_backup_media'){
    calls.push({name,args});
    handlers.get('phone-backup-media-progress')({payload:{jobId:args.jobId,phase:'backup',message:'Reading saved backup',completed:1,total:3,unit:'files'}});
    await new Promise(resolve=>window.finishBackupJob=resolve);
    return {unique:2,observations:3,partial:true,skipped:1,manifest:'/training/backup-report.json'};
  }
  if(name==='preview_media')return {hex:'ff00'};
  if(!['scan_image','carve_scan_image','save_media'].includes(name))return core(name,args);
  calls.push({name,args});
  const fn=handlers.get(name==='save_media'?'media-recovery-progress':'media-scan-progress');
  fn({payload:{jobId:'another-window',phase:'wrong',message:'Wrong job',completed:4,total:5,unit:'files'}});
  if(name==='scan_image')fn({payload:{jobId:args.jobId,phase:'scan',message:'Reading card',completed:50,total:200,unit:'bytes'}});
  else fn({payload:{jobId:args.jobId,phase:'processing',message:'Working',completed:null,total:null}});
  await new Promise(resolve=>window.finishMediaJob=resolve);
  if(name==='scan_image')return {findings:[{media_type:'png',length:60,offset:40,confidence:3}],rejected:[],triage:{decode_verified:1,container_verified:0},observed_ranges_fully_scanned:true,observed_bytes_scanned:200};
  return name==='save_media'?'checked-file.png':{output:'/out',candidates:2};
};
"""
with sync_playwright() as driver:
    browser = driver.chromium.launch(executable_path=os.environ.get('CHROME_BIN'))
    page = browser.new_page()
    page.add_init_script(fixture)
    page.goto((root/'desktop/frontend/index.html').as_uri())
    q=page.locator
    q('[data-view=scan]').click()
    q('#scan-source').select_option('image')
    q('#pick-image').click()
    q('#start-scan').click()
    expect(q('#media-progress-dialog')).to_be_visible()
    expect(q('#media-progress-widget progress')).to_have_attribute('value','50')
    expect(q('#media-progress-widget .progress-stats')).to_contain_text('50 B / 200 B')
    q('#media-progress-close').click()
    expect(q('#start-scan')).to_be_disabled()
    page.evaluate('finishMediaJob()')
    expect(q('#scan-output')).to_be_visible()
    q('#scan-progress-review').click()
    expect(q('#media-progress-widget')).to_contain_text('Job finished.')
    q('#media-progress-close').click()
    q('#findings button').click()
    q('#save-finding').click()
    expect(q('#media-progress-title')).to_have_text('Recover file')
    expect(q('#media-progress-widget [role=status]')).to_have_text('Working')
    assert q('#media-progress-widget progress').get_attribute('value') is None
    page.evaluate('finishMediaJob()')
    expect(q('#status-text')).to_contain_text('checked-file.png')
    q('#scan-media').select_option('carve-photos')
    expect(q('#scan-progress-review')).to_be_hidden()
    q('#start-scan').click()
    expect(q('#media-progress-widget [role=status]')).to_have_text('Working')
    page.evaluate('finishMediaJob()')
    expect(q('#carve-result')).to_contain_text('2 carved candidates')
    jobs=page.evaluate("calls.filter(c=>['scan_image','save_media','carve_scan_image'].includes(c.name)).map(c=>c.args)")
    assert len({j['jobId'] for j in jobs})==3
    assert jobs[-1]['format']=='photos'
    q('[data-view=capture]').click()
    expect(q('#phone-backup-media')).to_be_enabled()
    q('#phone-backup-media').click()
    expect(q('#backup-media-progress [role=status]')).to_have_text('Reading saved backup')
    page.evaluate('finishBackupJob()')
    expect(q('#backup-media-status')).to_contain_text('Partial scan. 2 unique media files saved from 3 backup entries.')
    expect(q('#backup-media-status')).to_contain_text('backup-report.json')
    assert page.evaluate("calls.filter(c=>c.name==='scan_phone_backup_media').length")==1
    browser.close()
print('Scan, carve and export progress events, elapsed view, stale job rejection, result history, source reset and completed UI passed.')
