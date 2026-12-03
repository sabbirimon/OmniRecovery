"""Exercise the offline DB/WAL workflow using the desktop renderer and synthetic evidence."""
import os
from pathlib import Path
from playwright.sync_api import expect, sync_playwright

root = Path(__file__).resolve().parents[2]
fixture = Path(__file__).with_name('forensic-fixture.js').read_text() + """
const original = window.__TAURI__.core.invoke;
const listeners = new Map();
window.__TAURI__.event = {listen:async(name,fn)=>{listeners.set(name,fn);return ()=>listeners.delete(name)}};
window.__TAURI__.core.invoke = async (name, args) => {
  if(name==='discover_phones' && !window.showPhone) return {phones:[]};
  if(name==='recover_live_gallery_cache'){
    calls.push({name,args});
    listeners.get('live-gallery-cache-progress')({payload:{jobId:args.jobId,phase:'region',message:'Copying the selected cache region',completed:128,total:512,unit:'bytes'}});
    await new Promise(resolve=>window.finishGallery=resolve);
    if(window.galleryError) throw 'Gallery region is unavailable to the authorized phone connection';
    return {recovered:1,mode:window.noIndex?'sequential':'indexed',partial:!!window.noIndex,rejected_records:window.noIndex?1:0,output:'/training/gallery',
      manifest:'/training/gallery/source.json',source_sha256:'d'.repeat(64),index_sha256:window.noIndex?null:'e'.repeat(64),region_path:args.regionPath};
  }
  if(name==='recover_android_thumbnail_cache'){
    calls.push({name,args});
    listeners.get('android-thumbnail-progress')({payload:{jobId:args.jobId,phase:'reading',message:'Reading cached thumbnail slots',completed:10000,total:20000,unit:'bytes'}});
    return {recovered:1,partial:false,slots_examined:2,empty_slots:1,skipped:0,output:'/training/cache',manifest:'/training/cache/thumbdata-v3.json',
      source_sha256:'c'.repeat(64),skipped_reasons:{},items:[{slot:1,payload_offset:10013,width:96,height:96,bytes:1500,saved:'preview-00000001.jpg'}]};
  }
  if(name!=='recover_android_media_history') return original(name,args);
  calls.push({name,args});
  if(window.stopAtPicker) return null;
  if(window.badPair) throw 'WAL header is invalid.';
  const notify=listeners.get('android-media-history-progress');
  notify({payload:{jobId:args.jobId,phase:'snapshots',message:'Comparing committed database snapshots',completed:2,total:3,unit:'commits'}});
  notify({payload:{jobId:'other',phase:'wrong',message:'Unrelated job',completed:1,total:2,unit:'files'}});
  await new Promise(resolve=>window.finishHistory=resolve);
  return {recovered:1,partial:true,valid_frames:7,valid_commits:3,snapshots_examined:3,latest_commit:3,
    pairing:'Copied pair',manifest:'/training/report.json',tsv:'/training/history.tsv',warnings:['Incomplete trailing frame.'],
    database_sha256:'a'.repeat(64),wal_sha256:'b'.repeat(64),
    items:[{table:'files',id:7,name:'training.jpg',relative_path:'DCIM',last_seen_commit:2,payload_recovered:false}]};
};
"""

with sync_playwright() as driver:
    browser = driver.chromium.launch(executable_path=os.environ.get('CHROME_BIN'))
    page = browser.new_page(viewport={'width':1024,'height':780})
    errors = []
    page.on('pageerror',lambda err: errors.append(str(err)))
    page.add_init_script(fixture)
    page.goto((root/'desktop/frontend/index.html').as_uri())
    q=page.locator
    q('[data-view=scan]').click()
    q('#scan-source').select_option('image')
    q('#scan-android-history').click()
    expect(q('#android-history-source')).to_contain_text('previously acquired')
    expect(q('#gallery-live')).to_be_hidden()
    q('#android-history-start').click()
    expect(q('#android-history-progress [role=status]')).to_have_text('Comparing committed database snapshots')
    expect(q('#android-history-progress')).to_contain_text('2 / 3 commits')
    expect(q('#android-history-start')).to_be_disabled()
    page.keyboard.press('Escape')
    expect(q('#android-history-dialog')).to_be_visible()
    page.evaluate('finishHistory()')
    expect(q('#android-history-status')).to_contain_text('1 historical record is absent')
    expect(q('#android-history-status')).to_contain_text('metadata only')
    expect(q('#android-history-receipt')).to_contain_text('/training/history.tsv')
    expect(q('#android-history-warnings')).to_contain_text('Incomplete trailing frame.')
    q('#android-history-rows summary').click()
    expect(q('#android-history-rows tbody')).to_contain_text('training.jpg')
    expect(q('#android-history-rows tbody')).to_contain_text('files · ID 7')
    expect(q('#android-history-rows tbody')).to_contain_text('DCIM')
    page.evaluate('window.stopAtPicker=true')
    q('#android-history-start').click()
    expect(q('#android-history-status')).to_contain_text('Selection canceled')
    expect(q('#android-history-receipt')).to_be_hidden()
    expect(q('#android-history-rows')).to_be_hidden()
    page.evaluate('window.stopAtPicker=false;window.badPair=true')
    q('#android-history-start').click()
    expect(q('#android-history-status')).to_contain_text('WAL header is invalid')
    expect(q('#android-history-warnings')).to_be_hidden()
    q('#android-thumb-start').click()
    expect(q('#android-history-status')).to_contain_text('1 cached preview saved.')
    expect(q('#android-history-status')).to_contain_text('deletion status are unknown')
    expect(q('#android-history-receipt')).to_contain_text('/training/cache/thumbdata-v3.json')
    q('#android-history-rows summary').click()
    expect(q('#android-history-rows tbody')).to_contain_text('10,013')
    expect(q('#android-history-rows tbody')).to_contain_text('96 × 96')
    expect(q('#android-history-rows tbody')).to_contain_text('preview-00000001.jpg')
    assert not q('#android-history-receipt').inner_text().__contains__('backup-report')
    q('#android-history-close').click()
    page.evaluate('window.showPhone=true')
    q('[data-view=my-devices]').click()
    q('#refresh-phones').click()
    q('[data-view=toolbox]').click()
    q('#home-phones button').filter(has_text='Sharp').click()
    q('#phone-quick-actions button').filter(has_text='Recover Android media history').click()
    expect(q('#android-history-source')).to_contain_text('Sharp')
    expect(q('#gallery-live')).to_be_visible()
    q('#gallery-region').fill('Pictures/../bad.0')
    q('#gallery-start').click()
    expect(q('#android-history-status')).to_contain_text('Choose a .0 or .1')
    assert not page.evaluate("calls.some(c=>c.name==='recover_live_gallery_cache')")
    for path,indexed in [('Android/data/com.coloros.gallery3d/cache/imgcache.0',True),('Pictures/Training/imgcache.1',False)]:
        page.evaluate('window.noIndex='+str(not indexed).lower())
        q('#gallery-region').fill(path)
        q('#gallery-start').click()
        expect(q('#android-history-progress')).to_contain_text('Copying the selected cache region')
        expect(q('#gallery-start')).to_be_disabled()
        page.evaluate('window.finishGallery()')
        expect(q('#android-history-status')).to_contain_text('1 cached preview saved.')
        expect(q('#android-history-receipt')).to_contain_text('Matching index' if indexed else 'Sequential records')
        expect(q('#android-history-receipt')).to_contain_text('d'*64)
        expect(q('#android-history-receipt')).to_contain_text('e'*64 if indexed else 'No readable matching index')
        args=page.evaluate("calls.filter(c=>c.name==='recover_live_gallery_cache').at(-1).args")
        assert args['id']=='B' and args['transport']=='android' and args['regionPath']==path and args['jobId']
    page.evaluate('window.galleryError=true')
    q('#gallery-start').click()
    expect(q('#gallery-start')).to_be_disabled()
    page.evaluate('window.finishGallery()')
    expect(q('#android-history-status')).to_contain_text('unavailable')
    expect(q('#android-history-receipt')).to_be_hidden()

    assert len(set(page.evaluate("calls.filter(c=>c.name==='recover_android_media_history').map(c=>c.args.jobId)")))==3
    assert not page.evaluate("calls.some(c=>['capture_usb_device','browse_phone'].includes(c.name))")
    assert not errors,errors
    browser.close()
print('Offline and selected-phone entries, WAL progress, partial metadata receipt, cancel, error and stale results passed.')
