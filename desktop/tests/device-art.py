"""Exercise Windows phone names and image-loading failures in the shipped UI."""
import os
import time
from pathlib import Path
from playwright.sync_api import sync_playwright

with sync_playwright() as playwright:
    endpoint = os.environ.get("OMNI_WEBVIEW_CDP")
    if endpoint:
        for retry in range(45):
            try:
                browser = playwright.chromium.connect_over_cdp(endpoint)
                break
            except Exception:
                if retry == 44:
                    raise
                time.sleep(1)
        context = browser.contexts[0]
        page = context.pages[0] if context.pages else context.wait_for_event("page")
    else:
        browser = playwright.chromium.launch(executable_path=os.environ.get("CHROME_BIN"))
        page = browser.new_page()
        page.add_init_script(path=Path(__file__).with_name("forensic-fixture.js"))
        page.goto((Path(__file__).resolve().parents[1] / "frontend/index.html").as_uri())
    page.wait_for_function("typeof presentPhone === 'function' && !!document.getElementById('issue-form')")
    for name, model, mode, expected in [
        ("Samsung Android", "SM-A207F", "android", "galaxy-a20s.jpg"),
        ("Galaxy A20s", None, "android", "galaxy-a20s.jpg"),
        ("Samsung SM-A207F", None, "mtp", "galaxy-a20s.jpg"),
        ("A202SH", None, "mtp", "aquos-r7.png"),
        ("AQUOS R7", None, "android", "aquos-r7.png"),
        ("Galaxy A20", None, "mtp", "svg"),
        ("Pixel 9", None, "android", "svg"),
        ("iPhone", None, "ios", "svg"),
    ]:
        actual = page.evaluate("""async ([name, model, transport]) => {
          const art = productArt(presentPhone({name, model, transport}));
          document.body.append(art);
          if (art.tagName === 'IMG') await art.decode();
          const result = art.tagName === 'IMG' && art.naturalWidth > 0
            ? art.src.split('/').at(-1) : art.localName;
          art.remove();
          return result;
        }""", [name, model, mode])
        assert actual == expected, (name, actual)
    page.evaluate("""() => {
      const host = document.createElement('div'); host.id = 'fallback-fixture'; document.body.append(host);
      host.append(productArt({name:'Fixture',transport:'android',photo:{asset:'models/missing-photo.png'}}));
    }""")
    page.wait_for_selector("#fallback-fixture svg", state="attached")
    print("Verified bundled Samsung and Sharp images, USB and MTP aliases, unknown models and broken image fallback.")
    browser.close()
