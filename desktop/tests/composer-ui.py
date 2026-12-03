"""Verify approved workspace actions, source scope and local-only assistant controls."""
import os
from pathlib import Path
from playwright.sync_api import expect, sync_playwright

root = Path(__file__).resolve().parents[2]
bridge = Path(__file__).with_name('forensic-fixture.js').read_text() + """
const base = window.__TAURI__.core.invoke;
window.__TAURI__.core.invoke = async (name,args) => {
  if (name==='pick_source' && args.slot==='composer_image' && window.holdPicker) {
    await new Promise(resolve => window.releasePicker=resolve);
  }
  if (name==='composer_assist' || name==='composer_reference') calls.push({name,args});
  if (name==='composer_assist') return {reply:'A synthetic answer.',action:window.replyAction || null,filename:window.replyFilename || null};
  if (name==='list_acquisition_devices' && args.transport==='android_wireless' && window.wifiFixture)
    return [{id:'192.168.1.90:39001',state:'device',model:'WifiFixture'}];
  if (name==='find_phone_media_copies' || name==='composer_phone_trash') {
    calls.push({name,args});
    if (window.holdPhoneCheck) await new Promise(resolve => window.releasePhoneCheck=resolve);
    if (name==='composer_phone_trash')
      return {check:'shared_trash',listed_items:7,catalogue_queried:true,catalogue_rows_without_file:1,partial:false};
    return {receipt:'fixture-receipt',items:[{path:'real-private-name/sample.png',bytes:37,source:'messaging_attachment',match_basis:args.sha256?'sha256_and_size':'filename'}],
      counts:{name_candidates:args.sha256?0:1,location_candidates:0,exact_copies:args.sha256?1:0,hashes_attempted:args.sha256?1:0},partial:true};
  }
  if (name==='composer_reference') return {url:'https://www.cgsecurity.org/wiki/PhotoRec',title:'PhotoRec',summary:'Official reference excerpt'};
  return base(name,args);
};
"""

with sync_playwright() as driver:
    browser = driver.chromium.launch(executable_path=os.environ.get('CHROME_BIN'))
    page = browser.new_page(viewport={'width':1120,'height':800})
    errors = []
    page.on('pageerror',lambda e: errors.append(str(e)))
    page.add_init_script(bridge)
    page.goto((root/'desktop/frontend/index.html').as_uri())
    q = page.locator
    def menu():
        q('#composer-open').click()
    def propose(command):
        q('#composer-message').fill(command)
        q('#composer-send').click()
    def apply():
        q('#composer-apply').click()
    def tool_calls(command):
        return page.evaluate("n=>calls.filter(c=>c.name===n)", command)
    q('#home-chat-message').fill('check phone trash')
    q('#home-chat-form button').click()
    expect(q('#composer-message')).to_have_value('check phone trash')
    expect(q('#composer-plan')).to_be_hidden()
    assert not tool_calls('composer_phone_trash')
    q('#composer-close').click()
    q('#home-phones button').filter(has_text='Sharp').click()
    menu()
    propose('click Group jobs')
    expect(q('#composer-plan')).to_contain_text('Click “Group jobs”')
    expect(q('#batch-dialog')).to_be_hidden()
    apply()
    expect(q('#batch-dialog')).to_be_visible()
    q('#batch-close').click()
    menu()
    page.evaluate("""() => {
      const copy=document.getElementById('batch-open').cloneNode(true);
      copy.id='test-second-batch';
      document.getElementById('batch-open').after(copy);
    }""")
    propose('click Group jobs')
    expect(q('#composer-response')).to_contain_text('Several visible controls')
    expect(q('#composer-plan')).to_be_hidden()
    page.evaluate("document.getElementById('test-second-batch').remove()")
    propose('click Group jobs')
    expect(q('#composer-plan')).to_be_visible()
    page.evaluate("document.getElementById('batch-open').hidden=true")
    apply()
    expect(q('#batch-dialog')).to_be_hidden()
    expect(q('#status-text')).to_contain_text('control or page changed')
    page.evaluate("document.getElementById('batch-open').hidden=false")
    menu()
    propose('browse phone videos')
    apply()
    expect(q('#phone-files')).to_be_visible()
    assert tool_calls('browse_phone')[-1]['args']['id'] == 'B'
    assert tool_calls('browse_phone')[-1]['args']['category'] == 'videos'
    page.keyboard.press('Control+k')
    expect(q('#composer-message')).to_be_focused()
    propose('recover photos from /Volumes/My Card/card.dd')
    expect(q('#composer-plan')).to_contain_text('Recover deleted photos')
    assert not tool_calls('run_deleted_recovery')
    apply()
    expect(q('#deleted-recovery')).to_be_visible()
    expect(q('#deleted-context')).to_contain_text('Sharp')
    expect(q('#deleted-path')).to_have_value('/Volumes/My Card/card.dd')
    expect(q('#deleted-scope')).to_have_value('photos')
    q('#deleted-method').select_option('carve')
    expect(q('#deleted-scope')).to_have_value('photos')
    expect(q('#deleted-hidden-option')).to_be_hidden()
    q('#deleted-scope').select_option('media')
    expect(q('#deleted-run')).to_be_enabled()
    q('#deleted-close').click()
    menu()
    propose('recover deleted voice memos from /Volumes/My Card/card.dd')
    expect(q('#composer-plan')).to_contain_text('Recover deleted audio')
    apply()
    expect(q('#deleted-scope')).to_have_value('audio')
    q('#deleted-close').click()
    menu()
    propose('combined scan for videos from /Volumes/My Card/card.dd')
    expect(q('#composer-plan')).to_contain_text('Combined video scan')
    apply()
    expect(q('#deleted-context')).to_contain_text('Sharp')
    expect(q('#deleted-method')).to_have_value('combined')
    expect(q('#deleted-scope')).to_have_value('videos')
    expect(q('#deleted-path')).to_have_value('/Volumes/My Card/card.dd')
    q('#deleted-close').click()
    menu()
    propose('enable compact navigation then open settings')
    assert page.evaluate("!document.querySelector('#settings-sidebar').checked")
    apply()
    expect(q('#settings')).to_be_visible()
    expect(q('#settings-sidebar')).to_be_checked()
    menu()
    propose('set up manual investigation')
    apply()
    expect(q('#agent-mode')).to_have_value('manual')
    expect(q('#agent-target')).to_contain_text('Sharp')
    assert not tool_calls('run_investigation')
    menu()
    propose('look up recovery documentation')
    assert not tool_calls('composer_reference')
    apply()
    expect(q('#composer-response')).to_contain_text('https://www.cgsecurity.org/')
    q('#composer-provider').select_option('local')
    q('#composer-model').fill('test-model')
    q('#composer-pick').click()
    assert tool_calls('pick_source')[-1]['args'] == {'slot':'composer_image'}
    page.evaluate("window.replyAction='untrusted:erase'")
    propose('Inspect this photo')
    expect(q('#composer-response')).to_have_text('A synthetic answer.')
    expect(q('#composer-plan')).to_be_hidden()
    assert tool_calls('composer_assist')[-1]['args'] == {'message':'Inspect this photo','model':'test-model','image':True}
    q('#composer-image').uncheck()
    page.evaluate("window.replyAction='view:repair'")
    propose('What next?')
    expect(q('#composer-plan')).to_contain_text('Repair')
    assert tool_calls('composer_assist')[-1]['args']['image'] is False
    assert 'Previous question: Inspect this photo' in tool_calls('composer_assist')[-1]['args']['message']
    q('#composer-history summary').click()
    expect(q('#composer-history li')).to_have_count(2)
    apply()
    expect(q('#repair')).to_be_visible()
    # The operator can run a live phone check and ask the local model about its observed counts.
    menu()
    q('#composer-provider').select_option('commands')
    propose('Find copies of holiday.jpg in Pictures/QA on my phone')
    expect(q('#composer-plan')).to_contain_text('USB')
    expect(q('#composer-plan')).to_contain_text('holiday.jpg')
    assert not tool_calls('find_phone_media_copies')
    apply()
    expect(q('#composer-live-summary')).to_contain_text('1 filename match')
    expect(q('#composer-live-summary')).to_contain_text('could not be fully checked')
    assert tool_calls('find_phone_media_copies')[-1]['args'] == {
        'id':'B','transport':'android','volume':'internal','folder':'Pictures/QA','name':'holiday.jpg','sha256':None,'bytes':None}
    q('#composer-provider').select_option('local')
    page.evaluate("window.replyAction=null")
    propose('What did you find?')
    observed = tool_calls('composer_assist')[-1]['args']
    assert observed['observation'] == {'check':'surviving_copies','name_candidates':1,'location_candidates':0,'exact_copies':0,'partial':True}
    assert 'real-private-name' not in str(observed)
    page.evaluate("window.replyAction='live:copies'; window.replyFilename='IMG_0541.jpg'")
    propose('Do any other copies of IMG_0541.jpg survive on my phone?')
    expect(q('#composer-plan')).to_contain_text('IMG_0541.jpg')
    apply()
    expect(q('#composer-live')).to_be_visible()
    assert tool_calls('find_phone_media_copies')[-1]['args']['name']=='IMG_0541.jpg'
    # Do not let a target change between review and execution, or after a live request.
    q('#composer-provider').select_option('commands')
    propose('Find exact copies with SHA-256 ' + 'b'*64 + ' and size 37 bytes in DCIM/QA on my phone')
    expect(q('#composer-plan')).to_contain_text('37 bytes')
    apply()
    expect(q('#composer-live-summary')).to_contain_text('1 copy matches the supplied SHA-256')
    assert tool_calls('find_phone_media_copies')[-1]['args']['sha256']=='b'*64
    assert tool_calls('find_phone_media_copies')[-1]['args']['bytes']==37
    count = len(tool_calls('find_phone_media_copies'))
    q('#composer-live-open').click()
    expect(q('#phone-copies')).to_be_visible()
    expect(q('#phone-copies-results')).to_contain_text('real-private-name/sample.png')
    assert len(tool_calls('find_phone_media_copies'))==count
    q('#phone-copies-close').click()
    menu()
    propose('check phone trash')
    page.evaluate("selectedPhone=phoneKey(usbPhones.find(p=>p.target==='A'))")
    apply()
    expect(q('#composer-response')).to_contain_text('selected source changed')
    assert not tool_calls('composer_phone_trash')
    q('#composer-close').click()
    page.evaluate("async()=>{window.wifiFixture=true; phoneMode='wireless'; await loadPhones(); selectedPhone=phoneKey(wirelessPhones[0]); renderPhones();}")
    menu()
    expect(q('#composer-live')).to_be_hidden()
    propose('check phone trash')
    expect(q('#composer-plan')).to_contain_text('Paired Wi-Fi')
    apply()
    expect(q('#composer-live-summary')).to_contain_text('7 items')
    assert tool_calls('composer_phone_trash')[-1]['args']=={'id':'192.168.1.90:39001','transport':'android_wireless'}
    q('#composer-provider').select_option('local')
    page.evaluate("window.replyAction=null; window.replyFilename=null")
    propose('What did the trash check count?')
    args = tool_calls('composer_assist')[-1]['args']
    assert args['observation']['listed_items']==7 and 'Previous question:' not in args['message']
    q('#composer-provider').select_option('commands')
    page.evaluate("window.holdPhoneCheck=true")
    propose('Find surviving media copies on this phone')
    apply()
    expect(q('#composer-response')).to_contain_text('Reading shared storage')
    assert tool_calls('find_phone_media_copies')[-1]['args']['transport']=='android_wireless'
    page.evaluate("selectedPhone=phoneKey(usbPhones.find(p=>p.target==='A')); window.releasePhoneCheck()")
    expect(q('#composer-response')).to_contain_text('selection changed')
    expect(q('#composer-live')).to_be_hidden()
    # The catalog opens without the model, includes all persisted preferences, and
    # never executes a destructive or upload workflow when locating its control.
    propose('/commands')
    expect(q('#composer-directory-search')).to_be_focused()
    count = int(q('#composer-directory-count').inner_text().split()[0])
    assert count > 180, count
    q('#composer-directory-search').fill('wipe plan')
    wipe = q('#composer-directory-list button').filter(has_text='Save phone wipe plan')
    expect(wipe).to_have_count(1)
    wipe.click()
    expect(q('#composer-plan')).to_contain_text('Show Save phone wipe plan in Storage sanitization')
    assert not tool_calls('prepare_phone_wipe')
    apply()
    expect(q('#sanitize')).to_be_visible()
    assert not [item for item in page.evaluate('calls') if 'wipe' in item['name']]
    menu()
    propose('show Search evidence in Forensic analysis')
    apply()
    expect(q('#keyword-analysis')).to_be_visible()
    assert not tool_calls('forensic_keyword_search')
    menu()
    propose('list settings')
    expect(q('#composer-directory-count')).to_have_text('23 matching commands')
    q('#composer-directory summary').click()
    propose('set Wi-Fi quality to imaginary')
    expect(q('#composer-plan')).to_be_hidden()
    expect(q('#composer-response')).to_contain_text('High quality')
    propose('enable detached windows then disable compact navigation then enable auto refresh then set USB refresh interval to 10 seconds')
    apply()
    expect(q('#settings-windows')).to_be_checked()
    expect(q('#settings-sidebar')).not_to_be_checked()
    expect(q('#settings-refresh')).to_be_checked()
    expect(q('#settings-interval')).to_have_value('10')
    menu()
    propose('set capture scope to Pictures then set USB quality to high quality then set Wi-Fi mirror quality to balanced')
    apply()
    expect(q('#settings-scope')).to_have_value('pictures')
    expect(q('#settings-usb-quality')).to_have_value('high_quality')
    expect(q('#settings-wifi-quality')).to_have_value('balanced')
    values = page.evaluate("JSON.parse(localStorage.getItem('omnirecovery-workspace-settings-v1'))")
    assert values['scope'] == 'pictures' and values['interval'] == 10 and values['separate']
    menu()
    propose('disable auto refresh')
    apply()
    menu()
    propose('set refresh interval to 20 seconds')
    apply()
    expect(q('#status-text')).to_contain_text('disabled')
    expect(q('#settings-interval')).to_have_value('10')
    menu()
    propose('show Shared cache region')
    apply()
    expect(q('#android-history-dialog')).to_be_visible()
    expect(q('#gallery-region')).to_be_focused()
    assert not tool_calls('recover_live_gallery_cache')
    q('#android-history-close').click()
    menu()
    propose('show Publish with GitHub CLI in Settings')
    apply()
    expect(q('#issue-form button[value=submit]')).to_be_focused()
    assert not [c for c in tool_calls('issue_report') if c['args']['action']=='submit']
    menu()
    q('#composer-provider').select_option('local')
    earlier_model_calls = len(tool_calls('composer_assist'))
    propose('/run set USB mirror quality to balanced')
    apply()
    expect(q('#settings-usb-quality')).to_have_value('balanced')
    menu()
    propose('manage models')
    apply()
    expect(q('#model-manager')).to_be_visible()
    q('#model-manager-close').click()
    assert len(tool_calls('composer_assist')) == earlier_model_calls
    # A cleared or different case must never pass the previous native picker slot
    # to inference, including when the picker returned after the source changed.
    page.reload()
    q('#home-phones button').filter(has_text='Sharp').click()
    menu()
    q('#composer-provider').select_option('local')
    q('#composer-model').fill('fixture')
    q('#composer-pick').click()
    propose('Describe the first image')
    expect(q('#composer-response')).to_have_text('A synthetic answer.')
    q('#composer-history summary').click()
    q('#composer-clear').click()
    expect(q('#composer-image')).to_be_disabled()
    expect(q('#composer-image-name')).to_be_empty()
    propose('New conversation')
    assert tool_calls('composer_assist')[-1]['args']['image'] is False

    q('#composer-pick').click()
    expect(q('#composer-image')).to_be_checked()
    q('#composer-close').click()
    page.evaluate("selectedPhone=phoneKey(usbPhones.find(p=>p.target==='A')); renderPhones()")
    menu()
    expect(q('#composer-image')).to_be_disabled()
    expect(q('#composer-history')).to_be_hidden()
    propose('About the other phone')
    assert tool_calls('composer_assist')[-1]['args']['image'] is False

    page.evaluate('window.holdPicker=true')
    q('#composer-pick').click()
    expect(q('#composer-pick')).to_be_disabled()
    page.evaluate("selectedPhone=phoneKey(usbPhones.find(p=>p.target==='B')); window.releasePicker()")
    expect(q('#composer-pick')).to_be_enabled()
    expect(q('#composer-image-name')).to_be_empty()
    propose('About the selected phone')
    assert tool_calls('composer_assist')[-1]['args']['image'] is False
    print('Command directory entries with a selected phone:', count)
    assert not errors, errors
    browser.close()
print('Composer review, USB and paired Wi-Fi checks, filename and hash search, target changes, scoped model follow-ups, navigation and attachments passed.')
