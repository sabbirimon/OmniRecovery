"""Check every workspace preference, route destinations and device-state transitions."""
import os
from pathlib import Path

from playwright.sync_api import expect, sync_playwright

root = Path(__file__).resolve().parents[2]
fixture = Path(__file__).with_name("forensic-fixture.js").read_text()
url = (root / "desktop/frontend/index.html").as_uri()
key = "omnirecovery-workspace-settings-v1"
fixture += """
window.fixturePhones = phones;
const invokeFixture = window.__TAURI__.core.invoke;
window.__TAURI__.core.invoke = async (name, args) => {
  if (name === 'open_tool_window') { calls.push({name,args}); return true; }
  if (name === 'activity_logs') return [];
  if (name === 'discover_devices') return {disks:[],usb:[]};
  return invokeFixture(name,args);
};
"""
defaults = dict(separate=False, compact=False, refresh=True, interval=5, scope="shared",
                usbQuality="balanced", wifiQuality="low_bandwidth")
custom = dict(separate=False, compact=True, refresh=False, interval=20, scope="downloads",
              usbQuality="low_bandwidth", wifiQuality="high_quality")

with sync_playwright() as driver:
    browser = driver.chromium.launch(executable_path=os.environ.get("CHROME_BIN"))
    context = browser.new_context()
    context.add_init_script(fixture)
    page = context.new_page()
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    q = page.locator
    page.clock.install()
    page.goto(url)
    expect(q("#home-phones button")).to_have_count(2)
    nav = q("#workspace-nav")
    views = nav.locator("[data-view]").evaluate_all("buttons=>buttons.map(b=>b.dataset.view)")
    for view in views:
        button = nav.locator(f'[data-view="{view}"]')
        button.click()
        expect(q("#" + view)).to_be_visible()
        expect(button).to_have_attribute("aria-current", "page")
        expect(q("#current-location")).to_have_text(q("#" + view + " h1").inner_text())
    q("#open-mirror-nav").click()
    expect(q("#mirror")).to_be_visible()

    q("#workspace-home").click()
    home = q("#toolbox")
    for attr in ("record-route", "forensic-route", "source-route"):
        links = home.locator("[data-" + attr + "]")
        for i in range(links.count()):
            link = links.nth(i)
            link.evaluate("b=>{let d=b.closest('details');if(d)d.open=true}")
            dest = link.get_attribute("data-" + attr)
            link.click()
            if attr == "record-route":
                expect(q("#records-review")).to_be_visible()
                expect(q("#record-kind")).to_have_value(dest)
            elif attr == "forensic-route" or dest == "image":
                expect(q("#forensics")).to_be_visible()
                expect(q("#" + (dest if attr == "forensic-route" else "evidence-input"))).to_be_visible()
            elif dest == "folder":
                expect(q("#scan-source")).to_have_value("folder")
            else:
                expect(q("#acquisition-transport")).to_have_value(dest)
            q("#workspace-home").click()

    settings = nav.locator('[data-view=settings]')
    settings.click()
    for select, expected in (("settings-interval", "5"), ("settings-scope", "shared"),
                             ("settings-usb-quality", "balanced"), ("settings-wifi-quality", "low_bandwidth")):
        expect(q("#" + select)).to_have_value(expected)
    q("#settings-windows").uncheck()
    q("#settings-sidebar").check()
    expect(q("#sidebar-toggle")).to_have_attribute("aria-pressed", "true")
    for option in q("#settings-scope option").all():
        scope = option.get_attribute("value")
        q("#settings-scope").select_option(scope)
        expect(q("#acquisition-scope")).to_have_value(scope)
    for control in ("settings-usb-quality", "settings-wifi-quality", "settings-interval"):
        for option in q("#" + control + " option").all():
            value = option.get_attribute("value")
            q("#" + control).select_option(value)
            if control == "settings-usb-quality":
                expect(q("#mirror-profile")).to_have_value(value)
    q("#settings-scope").select_option("downloads")
    q("#settings-usb-quality").select_option("low_bandwidth")
    q("#settings-refresh").uncheck()
    expect(q("#settings-interval")).to_be_disabled()
    assert page.evaluate("(key)=>JSON.parse(localStorage.getItem(key))", key) == custom
    page.reload()
    settings.click()
    expect(q("#settings-refresh")).not_to_be_checked()
    expect(q("#settings-interval")).to_have_value("20")
    expect(q("#settings-windows")).not_to_be_checked()
    expect(q("#sidebar-toggle")).to_have_attribute("aria-pressed", "true")
    expect(q("#settings-scope")).to_have_value("downloads")
    expect(q("#settings-wifi-quality")).to_have_value("high_quality")
    expect(q("#mirror-profile")).to_have_value("low_bandwidth")

    mirror = context.new_page()
    mirror.add_init_script("window.start={view:'mirror',phone:{transport:'android_wireless',id:'wifi-1'}}")
    mirror.goto(url)
    expect(mirror.locator("#mirror")).to_be_visible()
    expect(mirror.locator("#mirror-profile")).to_have_value("high_quality")
    expect(mirror.locator("#mirror-transport")).to_be_disabled()
    expect(mirror.locator("#mirror-transport")).to_have_value("android_wireless")
    usb = context.new_page()
    usb.add_init_script("window.start={view:'mirror'}")
    usb.goto(url)
    expect(usb.locator("#mirror")).to_be_visible()
    expect(usb.locator("#mirror-profile")).to_have_value("low_bandwidth")
    usb.locator("#mirror-transport").select_option("android_wireless")
    expect(usb.locator("#mirror-profile")).to_have_value("high_quality")
    usb.locator("#mirror-transport").select_option("android")
    expect(usb.locator("#mirror-profile")).to_have_value("low_bandwidth")

    q("#workspace-home").click()
    more = home.locator("details").filter(has=page.locator(".tool-tile")).last
    if not more.evaluate("d=>d.open"):
        more.locator("summary").click()
    more.locator(".tool-tile[data-jump=compare]").click()
    expect(q("#compare")).to_be_visible()
    settings.click()
    q("#settings-windows").check()
    q("#workspace-home").click()
    more.locator(".tool-tile[data-jump=compare]").click()
    expect(q("#toolbox")).to_be_visible()
    assert page.evaluate("calls.filter(c=>c.name==='open_tool_window').at(-1).args.view") == "compare"

    nav.locator("[data-view=my-devices]").click()
    expect(q("#phone-card-list button")).to_have_count(2)
    expect(q("#phone-detail")).to_be_hidden()
    q("#refresh-phones").click()
    count = lambda: page.evaluate("calls.filter(c=>c.name==='discover_phones').length")
    first = count()
    page.clock.fast_forward(25000)
    assert count() == first
    settings.click()
    q("#settings-refresh").check()
    nav.locator("[data-view=my-devices]").click()
    q("#refresh-phones").click()
    first = count()
    page.clock.fast_forward(9000)
    assert count() == first
    page.clock.fast_forward(12000)
    page.wait_for_function("(n)=>calls.filter(c=>c.name==='discover_phones').length > n", arg=first)
    q("#phone-card-list button").first.click()
    expect(q("#phone-detail")).to_be_visible()
    page.evaluate("window.fixturePhones.splice(0)")
    q("#refresh-phones").click()
    expect(q("#phone-detail")).to_be_hidden()
    expect(q("#phone-usb-setup")).to_be_visible()
    settings.click()
    q("#reset-settings").click()
    assert page.evaluate("(key)=>JSON.parse(localStorage.getItem(key))", key) == defaults
    expect(q("#settings-interval")).to_be_enabled()
    expect(q("#sidebar-toggle")).to_have_attribute("aria-pressed", "false")
    expect(mirror.locator("#mirror-profile")).to_have_value("low_bandwidth")
    expect(usb.locator("#mirror-profile")).to_have_value("balanced")
    page.reload()
    settings.click()
    expect(q("#settings-windows")).not_to_be_checked()
    expect(q("#settings-scope")).to_have_value("shared")
    assert not errors, errors
    browser.close()
print(f"{len(views)} sidebar views, mirror route, toolbox source/forensic/record routes, all 7 preferences and USB transitions passed.")
