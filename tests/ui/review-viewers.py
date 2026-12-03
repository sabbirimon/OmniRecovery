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
        'close_scan_review','inspect_export_records'].includes(name)) return previous(name,args);
  calls.push({name,args});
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
    assert not errors, errors
    browser.close()
print("Scan review, selected export, long conversation paging and saved report reopening passed.")
