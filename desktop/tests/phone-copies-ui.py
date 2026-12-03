"""Exercise the manual phone-copy search, evidence labels and receipt-bound export."""
import os
from pathlib import Path
from playwright.sync_api import expect, sync_playwright

here = Path(__file__).resolve().parent
fixture = (here / 'forensic-fixture.js').read_text() + """
const native = window.__TAURI__.core.invoke;
window.__TAURI__.core.invoke = async (name,args) => {
  if(name==='find_phone_media_copies'){
    calls.push({name,args});
    return {receipt:'19',volume:'internal',partial:true,limitations:['candidate_limit'],
      items:[{path:'Pictures/QA/kept.jpg',bytes:2000,source:'shared_media',match_basis:'sha256_and_size'},
        {path:'Pictures/QA/cache/opaque.cnt',bytes:704,source:'app_cache',match_basis:'location',media_kind:'png',signature_match:'header_and_trailer'}]};
  }
  if(name==='preview_phone_file'){
    calls.push({name,args});return {kind:'gallery',count:0,images:[],bytes:2048};
  }
  if(name==='run_investigation'){
    calls.push({name,args});return {checks:[{partial:true}],verified_copies:1,output:'qa-result'};
  }
  if(name==='preview_phone_media_copy'){
    calls.push({name,args});return {kind:'text',text:'<script>literal preview</script>',bytes:32};
  }
  if(name==='save_phone_media_copy'){
    calls.push({name,args});
    if(window.stale)throw Error('The phone search changed. Search the selected phone again.');
    return {sha256:'e'.repeat(64)};
  }
  return native(name,args);
};
"""
with sync_playwright() as driver:
    browser = driver.chromium.launch(executable_path=os.environ.get('CHROME_BIN'))
    page = browser.new_page(viewport={'width': 1120, 'height': 830})
    errors = []
    page.on('pageerror', lambda error: errors.append(str(error)))
    page.add_init_script(fixture)
    page.goto((here.parent/'frontend/index.html').as_uri())
    q = page.locator
    q('[data-view=my-devices]').click()
    q('#refresh-phones').click()
    q('[data-view=toolbox]').click()
    q('#home-phones button').filter(has_text='Sharp').click()
    q('#phone-quick-actions button').filter(has_text='Find surviving media copies').click()
    expect(q('#phone-copies-device')).to_contain_text('USB')
    q('#phone-copies-folder').fill('Pictures/QA')
    q('#phone-copies-form details summary').click()
    q('#phone-copies-sha').fill('e'*64)
    q('#phone-copies-run').click()
    expect(q('#phone-copies-status')).to_contain_text('original size')
    q('#phone-copies-bytes').fill('2000')
    q('#phone-copies-run').click()
    expect(q('#phone-copies-status')).to_contain_text('Partial search. 2 candidates.')
    expect(q('#phone-copies-results')).to_contain_text('Exact reference match')
    expect(q('#phone-copies-results')).to_contain_text('App cache')
    q('#phone-copies-results').get_by_role('button',name='Preview').first.click()
    expect(q('#phone-preview-content pre')).to_have_text('<script>literal preview</script>')
    assert page.evaluate("calls.find(c=>c.name==='preview_phone_media_copy').args.receipt") == '19'
    q('#photo-dialog button').click()
    q('#phone-copies-results').get_by_role('button',name='Save…').first.click()
    expect(q('#phone-copies-status')).to_contain_text('Saved and verified.')
    assert page.evaluate("calls.find(c=>c.name==='save_phone_media_copy').args.index") == 0
    assert page.evaluate("calls.find(c=>c.name==='save_phone_media_copy').args.receipt") == '19'
    assert page.evaluate("calls.find(c=>c.name==='find_phone_media_copies').args.folder") == 'Pictures/QA'
    page.evaluate('window.stale=true')
    q('#phone-copies-results').get_by_role('button',name='Save…').last.click()
    expect(q('#phone-copies-status')).to_contain_text('search changed')
    q('#phone-copies-name').fill('another.jpg')
    expect(q('#phone-copies-results')).to_be_hidden()
    q('#phone-copies-close').click()
    q('#phone-quick-actions button').filter(has_text='Recover cached media').click()
    expect(q('#phone-cache-recovery')).to_be_visible()
    q('#phone-live-rows').get_by_role('button',name='Preview Pictures/sample.png').click()
    expect(q('#phone-preview-note')).to_contain_text('0 of 0 cached previews')
    q('#photo-dialog button').click()
    q('#phone-cache-stop').select_option('first')
    q('#phone-cache-run').click()
    expect(q('#phone-cache-status')).to_contain_text('1 verified copy')
    args = page.evaluate("calls.find(c=>c.name==='run_investigation').args")
    assert args['approvedChecks'] == ['cache_recovery'] and args['model'] is None
    assert args['target']['first_cache_success'] and args['recover']
    assert args['target']['id'] == page.evaluate("calls.find(c=>c.name==='find_phone_media_copies').args.id")
    assert not errors, errors
    browser.close()
print('Manual live-copy search, hash validation, source-bound export and stale receipt passed.')
