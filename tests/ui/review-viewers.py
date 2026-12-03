"""Exercise scan selection, long conversations and reopening a saved report."""
import json
import os
from pathlib import Path

from playwright.sync_api import expect, sync_playwright

root = Path(__file__).resolve().parents[2]
fixture = (root / "desktop/tests/forensic-fixture.js").read_text()
fixture += """
const previous = window.__TAURI__.core.invoke;
window.__TAURI__.core.invoke = async (name, args) => {
  if (!['select_deleted_image','run_deleted_recovery','save_review_selection',
        'close_scan_review','inspect_export_records','desktop_update'].includes(name)) return previous(name,args);
  calls.push({name,args});
  if(name==='desktop_update')return {state:({check:'available',download:'downloaded',install:'opened'})[args.action],installed:'v0.3.17-r12',tag:'v0.3.17-r13',bytes:4096};
  if(name==='select_deleted_image') return {name:'card.img',bytes:4096};
  if(name==='run_deleted_recovery') return {source:'card.img',token:'scan1',partial:true,
    items:Array.from({length:102},(_,i)=>({name:'Image '+i,bytes:8,recoverable:i!==101,
    evidence:[i===100 || i===101?'Deleted record':'Present']}))};
  if(name==='save_review_selection')return {saved:args.indices.length,failed:0,output:'copies'};
  if(name==='inspect_export_records')return {
    kind:'android_sms',records:Array.from({length:1400},(_,i)=>({
      conversation_id:4,party:'Ada',direction:1,text:'Message '+i,time:1700000000000+i,id:i
    })).reverse(),source_sha256:'f'.repeat(64),time_encoding:'unix_milliseconds'
  };
};
"""
expect.set_options(timeout=30000)
with sync_playwright() as runner:
    browser = runner.chromium.launch(executable_path=os.environ.get("CHROME_BIN"))
    page = browser.new_page()
    errors = []
    page.on("pageerror", lambda e: errors.append(str(e)))
    page.add_init_script(fixture)
    page.goto((root / "desktop/frontend/index.html").as_uri())
    q = page.locator
    q("#home-phones button").filter(has_text="Sharp").click()
    q("#phone-quick-actions button").filter(has_text="Recover permanently deleted").click()
    q("#deleted-path").fill("/fixture/card.img")
    q("#deleted-run").click()
    expect(q("#scan-findings")).to_be_visible()
    expect(q("#findings-source")).to_contain_text("Partial coverage")
    q("#findings-next").click()
    expect(q("#findings-count")).to_contain_text("81–102")
    q("#findings-evidence").select_option("Deleted record")
    q("#findings-select").click()
    expect(q("#findings-count")).to_contain_text("1 selected")
    expect(q("#findings-body input").last).to_be_disabled()
    q("#findings-export").click()
    expect(q("#findings-status")).to_contain_text("1 saved")
    assert page.evaluate("calls.filter(c=>c.name==='save_review_selection').at(-1).args") == {"token":"scan1","indices":[100]}
    q("#findings-close").click()
    q("#deleted-close").click()
    q("[data-view=records-review]").click()
    q("#record-kind").select_option("android_sms")
    q("#pick-record-file").click()
    q("#inspect-conversation").click()
    expect(q("#message-count")).to_contain_text("of 1400")
    expect(q("#conversation-messages p").first).to_have_text("Message 0")
    q("#message-next").click()
    expect(q("#conversation-messages p").first).to_have_text("Message 80")
    q("#message-find").fill("Message 1399")
    expect(q("#conversation-messages p")).to_have_text("Message 1399")
    q("#conversation-close").click()
    report = {"kind":"telegram_export","records":[{"conversation_id":3,"conversation":"Study",
        "sender":"Example User","text":"<script>Read as text</script>","id":12,"reply_to_message_id":11}]}
    q("#load-chat-report").set_input_files({"name":"case.json","mimeType":"application/json",
                                           "buffer":json.dumps(report).encode()})
    expect(q("#conversation-name")).to_have_text("Study")
    q("#conversation-find").fill("example user")
    expect(q("#conversation-messages")).to_contain_text("Reply to 11")
    expect(q("#conversation-messages p")).to_have_text("<script>Read as text</script>")
    q("#conversation-close").click()
    report={"kind":"telegram_export","records":[
        {"conversation_id":1,"conversation":"Room A","id":5,"sender":"Alex","sender_id":"user42","text":"First","attachment_reference":"photo.jpg"},
        {"conversation_id":2,"conversation":"Room B","id":5,"sender":"Alex","sender_id":"user77","text":"Other Alex"},
        {"conversation_id":2,"conversation":"Room B","id":6,"sender":"Alex","sender_id":"user42","text":"Reply","reply_to_message_id":5}]}
    def reopen(report):
        q("#load-chat-report").set_input_files({"name":"fixture.json","mimeType":"application/json",
                                                "buffer":json.dumps(report).encode()})
    reopen(report)
    q("#chat-grouping").select_option("participant")
    expect(q("#conversation-list button")).to_have_count(2)
    q("#conversation-list button").filter(has_text="user42").click()
    expect(q("#message-count")).to_contain_text("of 2")
    expect(q("#conversation-messages")).to_contain_text("Room A")
    expect(q("#conversation-messages")).to_contain_text("Room B")
    q("#chat-record-filter").select_option("attachments")
    expect(q("#conversation-messages p")).to_have_text("First")
    q("#chat-record-filter").select_option("replies")
    expect(q("#conversation-messages p")).to_have_text("Reply")
    q("#chat-grouping").select_option("account")
    expect(q("#conversation-list button")).to_have_count(2)
    q("#conversation-close").click()
    reopen({"kind":"android_sms","records":[
        {"party":"+1 (202) 555-0101","direction":1,"text":"Incoming"},
        {"party":"+1-202-555-0101","direction":2,"text":"Outgoing"},
        {"party":"2025550101","direction":1,"text":"Local number"},
        {"party":"Bank","direction":1,"text":"Short name"}]})
    q("#chat-grouping").select_option("number")
    expect(q("#conversation-list button")).to_have_count(3)
    q("#conversation-list button").filter(has_text="+12025550101").click()
    expect(q("#conversation-messages p")).to_have_count(2)
    expect(q("#conversation-messages")).to_contain_text("Device owner")
    q("#conversation-close").click()
    q("[data-view=settings]").click()
    q("#update-check").click()
    expect(q("#update-status")).to_contain_text("r13 is available")
    q("#update-download").click()
    expect(q("#update-install")).to_be_visible()
    q("#update-install").click()
    expect(q("#update-status")).to_contain_text("has opened")
    assert page.evaluate("calls.filter(c=>c.name==='desktop_update').at(-1).args.expectedTag")=="v0.3.17-r13"
    assert not errors, errors
    browser.close()
print("Scan review, selected export, long conversation paging and saved report reopening passed.")
