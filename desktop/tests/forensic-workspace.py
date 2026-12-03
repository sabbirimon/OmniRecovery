"""Exercise rendered forensic routes with a deterministic native bridge fixture.

Run with Playwright and its Chromium browser installed. CHROME_BIN may point
to a local Chromium-based browser. UPDATE_GUIDE_IMAGES refreshes the guide.
"""

import os
from pathlib import Path

from playwright.sync_api import expect, sync_playwright

root = Path(__file__).resolve().parents[2]
js = Path(__file__).with_name("forensic-fixture.js").read_text()
with sync_playwright() as p:
    b = p.chromium.launch(headless=True, executable_path=os.environ.get("CHROME_BIN"))
    page = b.new_page(viewport={"width": 1240, "height": 900})
    errors = []
    page.on("pageerror", lambda e: errors.append(str(e)))
    page.add_init_script(js)
    page.goto((root / "desktop/frontend/index.html").as_uri())
    q = page.locator
    home = q("#toolbox")
    expect(q("#home-phones .inventory-device")).to_have_count(2)
    expect(q("#home-phones")).to_contain_text("Samsung Galaxy A20s")
    expect(q("#home-phones")).to_contain_text("Sharp AQUOS R7")
    assert page.evaluate(
        "Array.from(document.querySelectorAll('#home-phones img')).every(i=>i.complete && i.naturalWidth>0)"
    )
    if os.environ.get("UPDATE_GUIDE_IMAGES"):
        page.screenshot(
            path=root / "docs/images/evidence-workspace.png", full_page=True
        )
    q("#home-phones button").first.click()
    expect(q("#phone-usb-setup")).to_be_hidden()
    q("#toggle-screen").click()
    expect(q("#phone-screen-frame")).to_be_visible()
    expect(q("#phone-art-caption")).to_contain_text("Live screen")
    q("#phone-quick-actions button").filter(has_text="Find trashed files").click()
    expect(q("#phone-files")).to_be_visible()
    expect(q("#phone-live-rows")).to_contain_text("MediaStore")
    assert page.evaluate("calls.filter(x=>x.name==='browse_phone').at(-1).args.category") == "trash"
    assert not page.evaluate("calls.some(x=>x.name==='open_phone_window')")
    q("[data-view=capture]").click()
    expect(q("#phone-screen-frame")).to_be_hidden()
    expect(q("#acquisition-form")).to_be_hidden()
    for key in ["ios", "camera", "android"]:
        q("#capture [data-source-route=" + key + "]").click()
        expect(q("#acquisition-form")).to_be_visible()
        expect(q("#acquisition-transport")).to_have_value(key)
        expect(
            q("#acquisition-scope-label")
        ).to_be_visible() if key == "android" else expect(
            q("#acquisition-scope-label")
        ).to_be_hidden()
    q("#capture [data-source-route=ios]").click()
    q("#acquisition-device").select_option("A")
    q("#start-acquisition").click()
    q("#examine-capture").click()
    expect(q("#scan-source")).to_have_value("ios_export")
    expect(q("#catalogue-source-name")).to_contain_text("training-capture")
    q("#workspace-home").click()
    for route in [
        "ios_backup_manifest",
        "android_trashed_media",
        "companion_inspection",
        "chromium_history",
        "firefox_history",
    ]:
        home.locator("[data-record-route=" + route + "]").click()
        expect(q("#record-kind")).to_have_value(route)
        q("#workspace-home").click()
    home.locator("[data-record-route=firefox_history]").click()
    q("#pick-record-file").click()
    q("#read-records").click()
    expect(q("#record-table")).to_contain_text("example.invalid")
    q("#workspace-home").click()
    home.locator("[data-forensic-route=keyword-analysis]").click()
    expect(q("#keyword-analysis")).to_be_visible()
    expect(q("#carving-analysis")).to_be_hidden()
    q("#pick-evidence").click()
    q("#keyword-text").fill("alpha")
    q("#run-keyword").click()
    expect(q("#evidence-detail")).to_contain_text("2, 14")
    if os.environ.get("UPDATE_GUIDE_IMAGES"):
        page.screenshot(
            path=root / "docs/images/keyword-examination.png", full_page=True
        )
    q("#forensics [data-forensic-route=artifact-analysis]").click()
    expect(q("#open-portable-parser")).to_have_text("Open ALEAPP")
    q("#open-portable-parser").click()
    assert page.evaluate("calls.filter(x=>x.name==='launch_portable_parser').at(-1).args.parser") == "aleapp"
    q("#leapp-mode").select_option("ios_filesystem")
    expect(q("#open-portable-parser")).to_be_disabled()
    expect(q("#portable-parser-status")).to_contain_text("Extract")
    q("#forensics [data-forensic-route=carving-analysis]").click()
    engine = q("#image-engine")
    engine.select_option("bulk_extractor")
    q("#run-image-engine").click()
    expect(q("#external-forensic-preview")).to_contain_text("bulk_extractor")
    engine.select_option("foremost")
    q("#image-rule-mode").select_option("custom")
    expect(q("#run-image-engine")).to_be_disabled()
    q("#pick-carver-config").click()
    q("#run-image-engine").click()
    assert page.evaluate("calls.filter(x=>x.name==='analyze_image').at(-1).args") == {
        "tool": "foremost", "customRules": True
    }
    engine.select_option("scalpel")
    expect(q("#run-image-engine")).to_be_disabled()
    expect(q("#image-engine-status")).to_contain_text("Install scalpel")
    q("#autopsy-copy").click()
    expect(q("#external-forensic-preview")).to_contain_text("data/capture.dd")
    q("#forensics [data-forensic-route=deleted-analysis]").click()
    q("#list-fat").click()
    expect(q("#fat-entry")).to_contain_text("_EST.TXT")
    q("#save-fat").click()
    assert (
        page.evaluate(
            "calls.filter(x=>x.name==='recover_fat_candidate').at(-1).args.entry"
        )
        == 42
    )
    q("#fat-offset").fill("512")
    expect(q("#fat-results")).to_be_hidden()
    q("#run-timeline").click()
    expect(q("#external-forensic-preview")).to_contain_text("SEED.TXT")
    q("#forensics [data-forensic-route=memory-analysis]").click()
    expect(q("#memory-os")).to_be_visible()
    expect(q("#keyword-analysis")).to_be_hidden()
    expect(q("#run-memory")).to_be_enabled()
    q("#workspace-home").click()
    for w in [790, 980, 1240]:
        page.set_viewport_size({"width": w, "height": 810})
        assert page.evaluate("document.documentElement.scrollWidth<=innerWidth"), w
    assert not errors, errors
    print(
        "Passed computer/mobile navigation, two catalog images, screen toggling, trash route, 3 acquisition modes, capture handoff, 5 parsers, keyword report, memory tool and 3 widths."
    )
