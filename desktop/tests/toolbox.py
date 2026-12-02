"""Verify Toolbox navigation, searching and analysis results using a local native-bridge fixture."""

import os
from pathlib import Path

from playwright.sync_api import expect, sync_playwright

root = Path(__file__).resolve().parents[2]
fixture = Path(__file__).with_name("forensic-fixture.js").read_text()
suite_bridge = """
const normalInvoke = window.__TAURI__.core.invoke;
window.__TAURI__.core.invoke = async (name, args) => {
  if (name === 'pick_source' && args.slot === 'leapp_export') {
    calls.push({name,args});
    return {name:'training-phone-export',bytes:null};
  }
  if (name !== 'run_analysis_suite') return normalInvoke(name, args);
  calls.push({name,args});
  if (args.checks === null) return {
    files_inventoried:12, skipped_paths:2, completed:2, failed:0,
    engines:[], output:'training-phone-report'
  };
  return {
    completed:1, failed:1, output:'training-image-report',
    engines:[{engine:'media',status:'completed'},{engine:'scalpel',status:'failed',error:'Scalpel executable missing'}]
  };
};
"""

with sync_playwright() as driver:
    browser = driver.chromium.launch(executable_path=os.environ.get("CHROME_BIN"))
    page = browser.new_page(viewport={"width": 1240, "height": 900})
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.add_init_script(fixture + suite_bridge)
    page.goto((root / "desktop/frontend/index.html").as_uri())
    q = page.locator
    home = q("#toolbox")
    expect(home.locator("#home-phones button")).to_have_count(2)
    expect(home.locator("#home-phones")).to_contain_text("Sharp AQUOS R7")
    if os.environ.get("TOOLBOX_PREVIEW"):
        page.screenshot(path=os.environ["TOOLBOX_PREVIEW"], animations="disabled")

    home.locator("#home-mobile-recovery").click()
    expect(q("#scan-source")).to_have_value("phone")
    expect(q("#scan-phone")).to_have_value("")
    q("#workspace-home").click()
    home.locator(".primary-workflow[data-jump=my-devices]").click()
    q("#phone-card-list button").filter(has_text="Sharp").click()
    expect(q("#phone-name")).to_have_text("Sharp AQUOS R7")
    q("#workspace-home").click()

    search = home.get_by_role("searchbox")
    search.fill("no-such-tool-12345")
    expect(q("#tool-search-empty")).to_be_visible()
    search.fill("ileapp")
    expect(q("#tool-search-empty")).to_be_hidden()
    home.locator("[data-forensic-route=artifact-analysis]").click()
    expect(q("#run-mobile-suite")).to_be_disabled()
    q("#mobile-source-picker").click()
    expect(q("#mobile-suite-source")).to_have_text("training-phone-export")
    q("#run-mobile-suite").click()
    expect(q("#mobile-suite-result")).to_contain_text("12 files inventoried · 2 skipped paths")
    expect(q("#mobile-suite-result")).to_contain_text("2 completed · 0 failed")
    expect(q("#mobile-suite-result")).to_contain_text("training-phone-report")
    assert page.evaluate("calls.filter(c=>c.name==='run_analysis_suite').at(-1).args.checks === null")
    q("#workspace-home").click()

    carving = home.locator("[data-forensic-route=carving-analysis]")
    for query in ("PhotoRec", "Foremost", "Scalpel", "Bulk Extractor"):
        search.fill(query)
        expect(carving).to_be_visible()
    carving.click()
    expect(q("#run-image-suite")).to_be_disabled()
    q("#pick-evidence").click()
    engines = q("#image-suite-panel")
    engines.get_by_label("Built-in media scan").uncheck()
    expect(q("#run-image-suite")).to_be_disabled()
    engines.get_by_label("Built-in media scan").check()
    engines.get_by_label("Scalpel").check()
    q("#run-image-suite").click()
    expect(q("#image-suite-result")).to_contain_text("1 completed · 1 failed")
    expect(q("#image-suite-result")).to_contain_text("Scalpel executable missing")
    expect(q("#image-suite-result")).to_contain_text("training-image-report")
    assert page.evaluate("calls.filter(c=>c.name==='run_analysis_suite').at(-1).args.checks") == ["media", "scalpel"]
    q("#pick-evidence").click()
    expect(q("#image-suite-result")).to_be_empty()

    q("#workspace-home").click()
    search.fill("")
    expect(home.locator("#home-phones button")).to_have_count(2)
    assert not errors, errors
    browser.close()
print("Toolbox search, device selection, mobile export and partial image analysis passed.")
