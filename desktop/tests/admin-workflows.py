"""Exercise diagnostics, security results, logs, planning and AI source binding with fixtures."""
import os
from pathlib import Path

from playwright.sync_api import expect, sync_playwright

root = Path(__file__).resolve().parents[2]
fixture = Path(__file__).with_name("forensic-fixture.js").read_text() + """
window.testDisks = [
  {id:'external',name:'External fixture drive',physical:true,internal:false,size:4096,volumes:[]},
  {id:'system',name:'System fixture drive',physical:true,internal:true,size:4096,volumes:[]}
];
window.fixturePhones=phones;
window.logInTrash=false;
const nativeFixture = window.__TAURI__.core.invoke;
window.__TAURI__.core.invoke = async (name,args) => {
  const reportKinds=['save_report','export_activity_log','phone_wipe_plan'];
  if (reportKinds.includes(name)) {calls.push({name,args});return 'case/report.json';}
  switch(name){
    case 'discover_devices': return {disks:testDisks,usb:[]};
    case 'device_doctor': return {checks:[{code:'usb_connected',explanation:'Fixture connected.',next_step:'Choose the phone.'}],
      helpers:[{name:'adb',selected:'bundled adb',alternatives:[]}],usb_presence:[{platform:'Android',name:'Fixture phone'}],
      adb_version:'Training ADB',scope:'Local status'};
    case 'security_scan': return {engine:args.log?'log_rules':'clamav',result:'checked',sha256:'a'.repeat(64),
      indicators:args.log?[{line:4,kind:'suspicious_line'}]:[]};
    case 'activity_logs': return args.trash===logInTrash?[{id:'log1',operation:'export_files',started_ms:1000,outcome:'completed'}]:[];
    case 'move_activity_log': calls.push({name,args});window.logInTrash=!args.fromTrash;return;
    case 'sanitize_plan': return {model:'External fixture drive',device_id:args.id,goal:args.goal,method_guidance:'Fixture guidance',verification:'readback',approval:'review'};
    case 'preview_investigation_plan': calls.push({name,args}); return {checks:args.image?['validated_media','fat32_deleted_at_offset_zero']:['shared_files','shared_trash'],warning:null};
    case 'list_local_investigation_models': return [{name:'qwen2.5:0.5b',bytes:398000000}];
    case 'local_model_fit': return {model:'qwen2.5:1.5b',download:'986 MB',ram_gib:16,arch:'x86_64'};
    case 'run_investigation': {
      calls.push({name,args});
      const assistant=args.workers ? {status:'workers_ran',jobs:[
        {worker:'verify_outputs',outcome:{status:'verified',copies:2}},
        {worker:'lookup_reference',outcome:{status:'saved_note',reference:{title:'Android file-based encryption',summary:'Offline reference fixture.'}}}
      ]} : undefined;
      return {checks:[{check:'readable_files',matches:2}],verified_copies:args.workers?2:0,output:(args.target.id||'image')+'/report.json',assistant};
    }
    case 'local_ai_advice': calls.push({name,args});return {advice:'Fixture connection guidance.'};
    case 'portable_devices': return [];
    default: return nativeFixture(name,args);
  }
};
"""

with sync_playwright() as driver:
    browser=driver.chromium.launch(executable_path=os.environ.get("CHROME_BIN"))
    page=browser.new_page()
    page.add_init_script(fixture)
    page.goto((root/"desktop/frontend/index.html").as_uri())
    errors=[]
    page.on("pageerror", lambda error: errors.append(str(error)))
    q=page.locator

    def navigate(view):
        q(f"#workspace-nav [data-view={view}]").click()

    def last(name):
        return page.evaluate("(n)=>calls.filter(c=>c.name===n).at(-1)?.args",name)

    navigate("device-doctor")
    q("#run-doctor").click()
    expect(q("#doctor-results")).to_be_visible()
    expect(q("#doctor-usb")).to_contain_text("Fixture phone")
    expect(q("#doctor-helpers")).to_contain_text("bundled adb")
    q("#save-doctor").click()
    assert last("save_report")=={"kind":"device_doctor"}

    navigate("security")
    expect(q("#scan-sample")).to_be_disabled()
    q("#pick-security").click()
    q("#scan-sample").click()
    expect(q("#security-detail")).to_contain_text("clamav")
    expect(q("#security-indicators")).to_be_hidden()
    q("#scan-security-log").click()
    expect(q("#security-rows")).to_contain_text("suspicious line")
    q("#save-security-report").click()
    assert last("save_report")=={"kind":"security"}

    navigate("logs")
    q("#log-rows button").click()
    expect(q("#log-json")).to_contain_text("export_files")
    q("#export-log").click()
    assert last("export_activity_log")=={"id":"log1","trash":False}
    page.once("dialog",lambda dialog:dialog.dismiss())
    q("#move-log").click()
    assert last("move_activity_log") is None
    page.once("dialog",lambda dialog:dialog.accept())
    q("#move-log").click()
    expect(q("#logs-empty")).to_be_visible()
    q("#log-view").select_option("trash")
    q("#log-rows button").click()
    q("#move-log").click()
    expect(q("#logs-empty")).to_be_visible()
    assert last("move_activity_log")=={"id":"log1","fromTrash":True}

    navigate("sanitize")
    q("#sanitize-disk").select_option("external")
    expect(q("#sanitize-disk option[value=system]")).to_have_count(0)
    q("#make-sanitize-plan").click()
    expect(q("#sanitize-detail")).to_contain_text("external")
    q("#sanitize-goal").select_option("purge")
    expect(q("#sanitize-output")).to_be_hidden()
    q("#make-sanitize-plan").click()
    expect(q("#sanitize-detail")).to_contain_text("purge")
    q("#save-sanitize-report").click()
    assert last("save_report")=={"kind":"sanitize"}
    page.evaluate("testDisks.shift()")
    q("#refresh-sanitize").click()
    expect(q("#sanitize-output")).to_be_hidden()
    expect(q("#make-sanitize-plan")).to_be_disabled()
    q("#sanitize-phone").select_option("B")
    q("#sanitize-phone-case").fill("fixture")
    q("#save-phone-wipe-plan").click()
    assert last("phone_wipe_plan")=={"case":"fixture","id":"B"}

    navigate("automation")
    q("#agent-pick").click()
    q("#agent-run").click()
    expect(q("#agent-result")).to_contain_text("image/report.json")
    navigate("my-devices")
    q("#phone-card-list button").filter(has_text="Samsung").click()
    page.get_by_role("button",name="AI investigation Run checks on this phone").click()
    expect(q("#agent-result")).to_be_empty()
    q("#agent-run").click()
    expect(q("#agent-result")).to_contain_text("A/report.json")
    assert last("run_investigation")=={"target":{"kind":"android","transport":"android","id":"A"},"model":None,"recover":False}
    for provider in ["ollama","compatible"]:
        q("#agent-provider").select_option(provider)
        expect(q("#agent-model-row")).to_be_visible()
        q("#agent-model").fill("fixture-model")
        if provider=="compatible":
            q("#agent-url").fill("https://model.invalid/v1/chat/completions")
            q("#agent-token").fill("fixture-token")
        if provider == "ollama":
            expect(q("#agent-verify")).to_be_disabled()
            q("#agent-save").check()
            q("#agent-verify").check()
            q("#agent-reference").check()
        else:
            expect(q("#agent-workers")).to_be_hidden()
        q("#agent-run").click()
        if provider == "ollama":
            expect(q("#agent-result")).to_contain_text("2 copies rechecked")
            expect(q("#agent-result")).to_contain_text("Offline reference fixture.")
            assert last("run_investigation")["workers"] == {"verify_outputs": True, "lookup_reference": True}
            expect(q("#agent-reference")).not_to_be_checked()
            expect(q("#agent-verify")).not_to_be_checked()
            q("#agent-save").uncheck()
        else:
            assert "workers" not in last("run_investigation")
        model=last("run_investigation")["model"]
        assert model["name"]=="fixture-model"
        assert model["token"]==("fixture-token" if provider=="compatible" else None)
    q("#agent-provider").select_option("ollama")
    q("#agent-list-models").click()
    expect(q("#agent-list-status")).to_contain_text("1 installed")
    q("#agent-installed summary").click()
    q("#agent-model-fit").click()
    expect(q("#agent-pull-command")).to_have_text("ollama pull qwen2.5:1.5b")
    for mode in ["review","manual"]:
        q("#agent-mode").select_option(mode)
        q("#agent-preview").click()
        choices=q("#agent-approved input")
        expect(choices).to_have_count(2)
        if mode=="review":
            expect(choices.nth(1)).to_be_checked()
            choices.nth(0).uncheck()
        else:
            expect(choices.nth(1)).not_to_be_checked()
            choices.nth(1).check()
        q("#agent-run").click()
        assert last("run_investigation")["approvedChecks"]==["shared_trash"]
        assert (last("run_investigation")["model"] is None)==(mode=="manual")
    q("#agent-mode").select_option("auto")
    page.evaluate("fixturePhones.splice(0,1)")
    q("#agent-refresh").click()
    expect(q("#agent-target")).to_have_value("")
    expect(q("#agent-result")).to_be_empty()
    q("#ai-model").fill("local-fixture")
    q("#ask-local-ai").click()
    expect(q("#ai-advice")).to_have_text("Fixture connection guidance.")
    assert not errors,errors
    browser.close()
print("Diagnostics, security reports, activity log delete/restore, targeted sanitization plans, model modes and investigation source changes passed.")
