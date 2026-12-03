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
    q('#phone-copies-results button').first.click()
    expect(q('#phone-copies-status')).to_contain_text('Saved and verified.')
    assert page.evaluate("calls.find(c=>c.name==='save_phone_media_copy').args.index") == 0
    assert page.evaluate("calls.find(c=>c.name==='save_phone_media_copy').args.receipt") == '19'
    assert page.evaluate("calls.find(c=>c.name==='find_phone_media_copies').args.folder") == 'Pictures/QA'
    page.evaluate('window.stale=true')
    q('#phone-copies-results button').last.click()
    expect(q('#phone-copies-status')).to_contain_text('search changed')
    q('#phone-copies-name').fill('another.jpg')
    expect(q('#phone-copies-results')).to_be_hidden()
    q('#phone-copies-close').click()
    assert not errors, errors
    browser.close()
print('Manual live-copy search, hash validation, source-bound export and stale receipt passed.')
