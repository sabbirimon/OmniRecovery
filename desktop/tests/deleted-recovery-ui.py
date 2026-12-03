"""Exercise low-level recovery entry points on a deterministic native bridge."""
import os
from pathlib import Path

from playwright.sync_api import expect, sync_playwright

root = Path(__file__).resolve().parents[2]
fixture = Path(__file__).with_name('forensic-fixture.js').read_text()
fixture += """
const baseInvoke = window.__TAURI__.core.invoke;
const listeners = new Map();
window.__TAURI__.event = {listen: async (channel,callback) => {
  listeners.set(channel,callback);return () => listeners.delete(channel);
}};
window.__TAURI__.core.invoke = async (name,args) => {
  if (name === 'discover_devices') return {disks:[{
    id:'drive1',name:'Camera SD card',physical:true,internal:false,size:4096,
    volumes:[{id:'part1',name:'Camera volume',mount:'/mnt/camera',selectable:true}]}],usb:[]};
  if (!['select_deleted_image','run_deleted_recovery'].includes(name)) return baseInvoke(name,args);
  calls.push({name,args});
  if (name === 'select_deleted_image') {
    if (args.path === 'bad') throw 'Enter an absolute path.';
    return {name:args.fromImage ? 'training-image.dd' : 'card.dd',bytes:4096};
  }
  if (window.cancelDest) return null;
  const emit = listeners.get('deleted-recovery-progress');
  emit({payload:{jobId:args.jobId,phase:'units',message:'Copying deleted records',completed:1,total:4,unit:'files'}});
  emit({payload:{jobId:'stale',phase:'wrong',message:'Unrelated job',completed:3,total:4,unit:'files'}});
  if (window.pauseScan) await new Promise(resolve => window.finishScan=resolve);
  if (args.method === 'combined') return {method:'combined',output:'out/combined',recovered:2,failed:0,details:{
    existing:1,deleted:1,hidden:0,signature_only:1,reassembled:1,partial:true,manifest:'out/combined/report.json',
    stages:[{phase:'filesystem',engine:'directory_records',status:'partial',message:'One partition was unavailable'},{phase:'signatures',engine:'native',status:'complete'}],
    items:[{saved:'media/1.jpg',bytes:10,
      observations:[{provenance:'allocated_existing',original_path:'DCIM/frame.jpg',volume_offset:0,address:'8'},{provenance:'deleted_record',original_path:'_RAME.JPG',volume_offset:0,address:'9'}]},
      {saved:'media/2.png',bytes:1040,observations:[{provenance:'reassembled_candidate',extents:[{offset:512,length:1024},{offset:4096,length:16}]}]}]}};
  return {output:'out/recovery',method:args.method,recovered:2,failed:1,details:{
    partial:true,hidden:args.includeHidden?1:0,items:[{original_path:'DCIM/test.jpg',saved:'saved.jpg',bytes:250,status:'candidate',provenance:'deleted_record'},{original_path:'.hidden/test.jpg',saved:'hidden.jpg',bytes:100,status:'candidate',provenance:'allocated_dot_path'}],manifest:'out/recovery/report.json',volumes:[{offset:512,engine:'fat32',status:'complete'}]}};
};
"""

with sync_playwright() as driver:
    browser = driver.chromium.launch(executable_path=os.environ.get('CHROME_BIN'))
    page = browser.new_page(viewport={'width': 1040, 'height': 820})
    errors = []
    page.on('pageerror', lambda error: errors.append(str(error)))
    page.add_init_script(fixture)
    page.goto((root / 'desktop/frontend/index.html').as_uri())
    q = page.locator
    q('#home-phones button').filter(has_text='Sharp').click()
    q('#phone-quick-actions button').filter(has_text='Recover permanently deleted').click()
    expect(q('#deleted-context')).to_contain_text('Sharp')
    expect(q('#deleted-context')).to_contain_text('image')
    q('#deleted-path').fill('bad')
    q('#deleted-run').click()
    expect(q('#deleted-status')).to_contain_text('absolute path')
    assert not page.evaluate("calls.some(c=>c.name==='run_deleted_recovery')")
    q('#deleted-path').fill(r'F:\evidence\card.dd')
    q('#deleted-advanced summary').click()
    q('#deleted-offset').fill('-1')
    q('#deleted-run').click()
    expect(q('#deleted-status')).to_contain_text('nonnegative')
    q('#deleted-offset').fill('4')
    q('#deleted-sector').select_option('4096')
    q('#deleted-hidden').check()
    page.evaluate('window.pauseScan=true')
    q('#deleted-run').click()
    expect(q('#deleted-progress-widget [role=status]')).to_have_text('Copying deleted records')
    expect(q('#deleted-progress-widget progress')).to_have_attribute('value','1')
    expect(q('#deleted-progress-widget progress')).to_have_attribute('max','4')
    expect(q('#deleted-run')).to_be_disabled()
    page.evaluate('window.pauseScan=false; window.finishScan()')
    expect(q('#deleted-status')).to_contain_text('2 copies from deleted records')
    expect(q('#deleted-results')).to_contain_text('out/recovery')
    assert page.evaluate("calls.filter(c=>c.name==='select_deleted_image').at(-1).args.path") == r'F:\evidence\card.dd'
    args = page.evaluate("calls.filter(c=>c.name==='run_deleted_recovery').at(-1).args")
    assert len(args.pop('jobId')) >= 32
    assert args == {'method':'filesystem','scope':'media','sectorOffset':4,'sectorSize':4096,'includeHidden':True,'reviewFirst':True}
    q('#deleted-items summary').click()
    expect(q('#deleted-items tbody')).to_contain_text('Existing · dot-prefixed path')
    expect(q('#deleted-items tbody')).to_contain_text('Deleted record')
    assert not page.evaluate("calls.some(c=>c.name==='browse_phone')")
    q('#deleted-method').select_option('carve')
    expect(q('#deleted-results')).to_be_hidden()
    expect(q('#deleted-advanced')).to_be_hidden()
    expect(q('#deleted-hidden-option')).to_be_hidden()
    q('#deleted-scope').select_option('all')
    q('#deleted-run').click()
    expect(q('#deleted-status')).to_contain_text('signature candidates')
    assert page.evaluate("calls.filter(c=>c.name==='run_deleted_recovery').at(-1).args.sectorOffset") is None
    q('#deleted-close').click()
    q('[data-view=devices]').click()
    q('#disk-list button').filter(has_text='Camera SD card').click()
    q('#storage-detail-actions button').filter(has_text='permanently deleted').click()
    expect(q('#deleted-context')).to_contain_text('Camera SD card')
    expect(q('#deleted-source-name')).to_contain_text('Choose a disk')
    expect(q('#deleted-results')).to_be_hidden()
    page.evaluate('window.cancelDest=true')
    q('#deleted-run').click()
    expect(q('#deleted-status')).to_contain_text('canceled')
    assert page.evaluate("calls.filter(c=>c.name==='pick_source').at(-1).args.slot") == 'deleted_image'
    q('#deleted-close').click()
    q('[data-view=scan]').click()
    q('#scan-source').select_option('image')
    q('#pick-image').click()
    q('#image-deleted-recovery').click()
    expect(q('#deleted-source-name')).to_contain_text('training-image.dd')
    q('#deleted-run').click()
    expect(q('#deleted-status')).to_contain_text('canceled')
    assert page.evaluate("calls.filter(c=>c.name==='select_deleted_image').at(-1).args") == {'fromImage':True}
    q('#deleted-close').click()
    page.evaluate('window.cancelDest=false')
    q('#scan-combined').click()
    expect(q('#deleted-status')).to_contain_text('Saved 2 unique files')
    expect(q('#deleted-results')).to_contain_text('Unique files found only by signature')
    expect(q('#combined-outcome')).to_contain_text('One partition was unavailable')
    expect(q('#deleted-recovery-title')).to_have_text('Combined media scan')
    expect(q('#deleted-status')).to_contain_text('Partial recovery')
    expect(q('#deleted-volumes')).to_be_hidden()
    expect(q('#deleted-items')).to_be_visible()
    q('#deleted-items > summary').click()
    q('#deleted-items td summary').first.click()
    expect(q('#deleted-items tbody')).to_contain_text('Record 9')
    expect(q('#deleted-items tbody')).to_contain_text('Deleted record · _RAME.JPG')
    expect(q('#deleted-results')).to_contain_text('Reassembled PNG observations')
    q('#deleted-items td summary').last.click()
    expect(q('#deleted-items tbody')).to_contain_text('Reassembled PNG')
    extents = q('#deleted-items [aria-label="Source extents in reconstruction order"] li')
    expect(extents.first).to_have_text('Byte offset 512 · 1,024 bytes')
    expect(extents.last).to_have_text('Byte offset 4,096 · 16 bytes')
    request=page.evaluate("calls.filter(c=>c.name==='run_deleted_recovery').at(-1).args")
    assert request['method']=='combined' and request['scope']=='media' and request['includeHidden'] is False
    expect(q('#deleted-advanced')).to_be_hidden()
    q('#deleted-close').click()
    count=page.evaluate("calls.filter(c=>c.name==='run_deleted_recovery').length")
    q('#scan-combined-options').click()
    assert count==page.evaluate("calls.filter(c=>c.name==='run_deleted_recovery').length")
    expect(q('#deleted-scope option[value=all]')).to_be_disabled()
    q('#deleted-scope').select_option('videos')
    q('#deleted-hidden').check()
    q('#deleted-run').click()
    expect(q('#deleted-status')).to_contain_text('Saved 2 unique files')
    request=page.evaluate("calls.filter(c=>c.name==='run_deleted_recovery').at(-1).args")
    assert request['scope']=='videos' and request['sectorOffset'] is None and request['includeHidden'] is True
    q('#deleted-method').select_option('filesystem')
    expect(q('#combined-outcome')).to_be_hidden()
    expect(q('#deleted-scope option[value=all]')).to_be_enabled()
    q('#deleted-close').click()
    q('[data-view=my-devices]').click()
    q('#phone-quick-actions button').filter(has_text='Combined media scan').click()
    expect(q('#deleted-context')).to_contain_text('Sharp')
    expect(q('#deleted-method')).to_have_value('combined')
    expect(q('#deleted-source-name')).to_contain_text('Choose a disk')
    q('#deleted-close').click()
    bound = browser.new_page()
    bound.add_init_script(fixture + ";window.start={view:'phone-files',phone:{transport:'android',id:'B'},phone_category:'trash'}")
    bound.goto((root / 'desktop/frontend/index.html').as_uri())
    expect(bound.locator('#phone-live-rows')).to_contain_text('MediaStore #42')
    bound.locator('#phone-files-recover').click()
    expect(bound.locator('#deleted-context')).to_contain_text('Sharp')
    assert not errors, errors
    browser.close()

print('Deleted recovery dashboard, custom path, range validation, source isolation, picker, methods and bound phone window passed.')
