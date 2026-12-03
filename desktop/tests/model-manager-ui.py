"""Verify optional local model management without changing a real model installation."""
import os
from pathlib import Path
from playwright.sync_api import expect, sync_playwright

root = Path(__file__).resolve().parents[2]
bridge = Path(__file__).with_name("forensic-fixture.js").read_text() + """
const base=window.__TAURI__.core.invoke;
const listeners=new Map();
window.__TAURI__.event={listen:async(name,cb)=>{listeners.set(name,cb);return ()=>listeners.delete(name)}};
window.models=[{name:'fixture:local',bytes:100000000}];
window.__TAURI__.core.invoke=async(name,args)=>{
  if (['composer_assist','composer_phone_trash','find_phone_media_copies','run_investigation'].includes(name)){
    calls.push({name,args}); throw 'Unexpected chat or phone operation';
  }
  if (!['local_model_fit','inspect_local_models','pull_local_model','delete_local_model','cancel_local_model_pull'].includes(name))return base(name,args);
  calls.push({name,args});
  if(name==='local_model_fit')return {ram_gib:16,model:'qwen2.5:1.5b',download:'986 MB'};
  if(name==='inspect_local_models'){if(window.modelOffline)throw 'Start Ollama and refresh.';return models;}
  if(name==='pull_local_model'){
    if(window.modelFailure)throw 'Download failed: disk full';
    listeners.get('model-download-progress')({payload:{jobId:args.jobId,progress:{status:'Downloading layer',completed:3,total:10}}});
    await new Promise((resolve,reject)=>{window.finishDownload=resolve;window.stopDownload=()=>reject('Download canceled.');});
    models.push({name:args.model,bytes:42});
  }
  if(name==='cancel_local_model_pull')window.stopDownload();
  if(name==='delete_local_model')window.models=models.filter(m=>m.name!==args.model);
};
"""
with sync_playwright() as driver:
    browser=driver.chromium.launch(executable_path=os.environ.get("CHROME_BIN"))
    page=browser.new_page(viewport={"width":1120,"height":820})
    errors=[]
    page.on("pageerror",lambda e:errors.append(str(e)))
    page.add_init_script(bridge)
    page.goto((root/"desktop/frontend/index.html").as_uri())
    q=page.locator
    def calls(name):
        return page.evaluate("n=>calls.filter(x=>x.name===n)", name)
    def review(command):
        q('#composer-open').click()
        q('#composer-message').fill(command)
        q('#composer-send').click()
        expect(q('#composer-plan')).to_be_visible()
    def apply():
        q('#composer-apply').click()
    page.evaluate("models.push({name:'qwen2.5:0.5b',bytes:42})")
    review('set default model to qwen2.5:0.5b')
    expect(q('#composer-plan')).to_contain_text('qwen2.5:0.5b')
    assert not calls('inspect_local_models')
    expect(q('#composer-provider')).to_have_value('commands')
    apply()
    expect(q('#settings-model-label')).to_have_text('qwen2.5:0.5b')
    assert page.evaluate("localStorage.getItem('omnirecovery-default-local-model-v1')") == 'qwen2.5:0.5b'
    review('/run set default model to fixture:local')
    apply()
    expect(q('#agent-model')).to_have_value('fixture:local')
    expect(q('#ai-model')).to_have_value('fixture:local')
    review('/run set default model to qwen2.5:0.5b')
    page.evaluate("window.models=models.filter(m=>m.name!=='qwen2.5:0.5b')")
    apply()
    expect(q('#status-text')).to_contain_text('is not installed')
    expect(q('#composer-model')).to_have_value('fixture:local')
    page.evaluate('window.modelOffline=true')
    review('/run set default model to fixture:local')
    apply()
    expect(q('#status-text')).to_contain_text('Could not verify installed models')
    assert page.evaluate("localStorage.getItem('omnirecovery-default-local-model-v1')") == 'fixture:local'
    checks = len(calls('inspect_local_models'))
    review('/run turn AI off')
    apply()
    expect(q('#agent-provider')).to_have_value('standard')
    expect(q('#composer-provider')).to_have_value('commands')
    assert page.evaluate("localStorage.getItem('omnirecovery-default-local-model-v1')") is None
    review('turn AI off')
    apply()
    assert len(calls('inspect_local_models')) == checks
    for unexpected in ['pull_local_model','delete_local_model','composer_assist','composer_phone_trash','find_phone_media_copies','run_investigation']:
        assert not calls(unexpected), unexpected
    page.evaluate('window.modelOffline=false')
    q('#home-models').click()
    expect(q('#model-manager')).to_be_visible()
    q('#model-manager-close').click()
    q('[data-view=settings]').click()
    q('#settings-model-manager').click()
    expect(q('#model-manager')).to_be_visible()
    expect(q('#model-manager-fit')).to_contain_text('16 GiB')
    expect(q('#model-manager-list')).to_contain_text('fixture:local')
    expect(q('#model-manager-default')).to_have_value('')
    assert not calls('pull_local_model') and not calls('delete_local_model')
    q('#model-manager-default').select_option('fixture:local')
    q('#model-manager-close').click()
    q('#composer-open').click()
    expect(q('#composer-provider')).to_have_value('local')
    expect(q('#composer-model')).to_have_value('fixture:local')
    expect(q('#agent-provider')).to_have_value('ollama')
    expect(q('#ai-model')).to_have_value('fixture:local')
    q('#composer-model-manager').click()
    expect(q('#model-manager-default')).to_have_value('fixture:local')
    q('#model-manager-download').click()
    expect(q('#model-manager-progress')).to_have_attribute('value','3')
    q('#model-manager-cancel').click()
    expect(q('#model-manager-status')).to_contain_text('canceled')
    page.evaluate('window.modelFailure=true')
    q('#model-manager-download').click()
    expect(q('#model-manager-status')).to_contain_text('disk full')
    page.evaluate('window.modelFailure=false')
    q('#model-manager-download').click()
    expect(q('#model-manager-progress')).to_be_visible()
    page.evaluate('window.finishDownload()')
    expect(q('#model-manager-list')).to_contain_text('qwen2.5:1.5b')
    expect(q('#model-manager-default')).to_have_value('fixture:local')
    q('button[aria-label="Remove fixture:local"]').click()
    expect(q('#model-manager-list')).to_contain_text('Confirm removal')
    q('#model-manager-list button').filter(has_text='Keep model').click()
    assert not calls('delete_local_model')
    # Reload validates the saved choice even before opening the manager.
    page.reload()
    q('#composer-open').click()
    expect(q('#composer-model')).to_have_value('fixture:local')
    q('#composer-model-manager').click()
    page.evaluate('window.modelOffline=true')
    q('#model-manager-refresh').click()
    expect(q('#model-manager-provider')).to_contain_text('Start Ollama')
    expect(q('#model-manager-download')).to_be_disabled()
    expect(q('#model-manager-default')).to_have_value('fixture:local')
    page.evaluate('window.modelOffline=false')
    q('#model-manager-refresh').click()
    q('button[aria-label="Remove fixture:local"]').click()
    q('#model-manager-list button').filter(has_text='Confirm removal').click()
    expect(q('#model-manager-status')).to_contain_text('Removed fixture:local')
    expect(q('#model-manager-default')).to_have_value('')
    expect(q('#composer-provider')).to_have_value('commands')
    expect(q('#agent-provider')).to_have_value('standard')
    assert calls('delete_local_model')[-1]['args']=={'model':'fixture:local'}
    assert not errors,errors
    browser.close()
print('Model manager defaults, persistence, hardware suggestion, progress, cancel, failed/complete pull, deletion confirmation and offline handling passed.')
