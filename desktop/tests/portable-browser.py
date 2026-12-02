"""Exercise the USB file browser against a synthetic, controllable native bridge."""
import os
import re
from pathlib import Path

from playwright.sync_api import expect, sync_playwright


root = Path(__file__).resolve().parents[2]
url = (root / "desktop/frontend/index.html").as_uri()
fixture = Path(__file__).with_name("forensic-fixture.js").read_text() + """
const nativeFixture = window.__TAURI__.core.invoke;
window.portableFixture = {
  devices:{mtp:[{id:'alpha',name:'Galaxy USB'},{id:'beta',name:'Aquos USB'}],
           ios:[{id:'apple',name:'iPhone USB'}]},
  folders:{alpha:{'':[{id:'photos',name:'DCIM',is_dir:true,size:null}]},
           beta:{'':[{id:'music',name:'Music',is_dir:true,size:null}]},
           apple:{'':[{id:'applephoto',name:'iPhone image.jpg',is_dir:false,size:14}]}},
  error:'', pause:false, saves:[]
};
portableFixture.folders.alpha.photos = [{id:'pic',name:'IMG 001.jpg',is_dir:false,size:12}];
window.__TAURI__.core.invoke = async (name,args) => {
  const state=window.portableFixture;
  if (!['portable_devices','portable_list','portable_save','ios_create_folder','ios_import_file'].includes(name)) return nativeFixture(name,args);
  calls.push({name,args});
  if (state.error===name) throw new Error('Training connection lost');
  if (name==='portable_devices') return state.devices[args.transport];
  if (name==='ios_create_folder' || name==='ios_import_file') {
    const folder=name==='ios_create_folder';
    const entry={name:folder?args.name:'sample.txt',id:folder?'/'+args.name:'/sample.txt',is_dir:folder,size:folder?null:6};
    state.folders[args.device][args.folder].push(entry);
    return entry;
  }
  if (name==='portable_save') {
    state.saves.push(args);
    return {transport:args.transport,output:'case/IMG 001.jpg',bytes:12,sha256:'a'.repeat(64)};
  }
  const entries=state.folders[args.device][args.folder];
  if (state.pause) {
    state.pause=false;
    return new Promise(resolve=>{state.resume=()=>resolve(entries)});
  }
  return entries;
};
"""


def main():
    with sync_playwright() as driver:
        browser = driver.chromium.launch(executable_path=os.environ.get("CHROME_BIN"))
        page = browser.new_page()
        page.add_init_script(fixture)
        errors = []
        page.on("pageerror", lambda error: errors.append(str(error)))
        page.goto(url)
        page.locator("#workspace-nav [data-view=my-devices]").click()
        q = page.locator
        devices = q("#portable-device")
        rows = q("#portable-rows")
        status = q("#portable-status")
        path = q("#portable-path")
        transport = q("#portable-transport")
        refresh = q("#portable-refresh")
        up = q("#portable-up")

        refresh.click()
        expect(devices.locator("option[value=alpha]")).to_have_count(1)
        expect(devices.locator("option[value=beta]")).to_have_count(1)
        expect(devices).to_have_value("")
        expect(rows.get_by_role("button")).to_have_count(0)
        devices.select_option("alpha")
        rows.get_by_role("button", name="DCIM").click()
        expect(path).to_contain_text("DCIM")
        expect(rows).to_contain_text("IMG 001.jpg")
        rows.get_by_role("button", name="Save copy").click()
        expect(status).to_contain_text(re.compile(r"saved|exported|SHA-?256", re.I))
        saved = page.evaluate("portableFixture.saves")
        assert saved == [{"transport": "mtp", "device": "alpha", "file": "pic", "name": "IMG 001.jpg", "size": 12}], saved
        up.click()
        expect(rows.get_by_role("button", name="DCIM")).to_be_visible()

        page.evaluate("portableFixture.pause=true")
        rows.get_by_role("button", name="DCIM").click()
        page.wait_for_function("typeof portableFixture.resume==='function'")
        transport.select_option("ios")
        expect(devices).to_have_value("apple")
        expect(rows).to_contain_text("iPhone image.jpg")
        page.evaluate("portableFixture.resume()")
        expect(rows).not_to_contain_text("IMG 001.jpg")
        expect(rows).to_contain_text("iPhone image.jpg")
        expect(path).not_to_contain_text("DCIM")

        q("#portable-ios-actions summary").click()
        q("#portable-folder-name").fill("Case copies")
        q("#portable-mkdir button").click()
        expect(rows).to_contain_text("Case copies")
        expect(status).to_contain_text("/Case copies")
        q("#portable-import").click()
        expect(rows).to_contain_text("sample.txt")
        expect(status).to_contain_text("/sample.txt")

        page.evaluate("portableFixture.error='portable_list'")
        refresh.click()
        expect(status).to_contain_text("Training connection lost")
        expect(rows.get_by_role("button")).to_have_count(0)
        page.evaluate("portableFixture.error=''; portableFixture.folders.apple['']=[]")
        refresh.click()
        expect(status).to_contain_text(re.compile(r"empty|0 (entries|files|folders|items)|no (files|items|entries)", re.I))
        expect(rows.get_by_role("button")).to_have_count(0)

        page.evaluate("portableFixture.error='portable_devices'")
        refresh.click()
        expect(status).to_contain_text("Training connection lost")
        page.evaluate("portableFixture.error=''; portableFixture.devices.ios=[]")
        refresh.click()
        expect(devices.locator("option[value=apple]")).to_have_count(0)
        expect(status).to_contain_text(re.compile(r"no |connect|pair|trust", re.I))
        transport.select_option("mtp")
        expect(devices.locator("option[value=beta]")).to_have_count(1)
        expect(devices).to_have_value("")
        devices.select_option("beta")
        expect(rows.get_by_role("button", name="Music")).to_be_visible()
        assert not errors, errors
        browser.close()
    print("MTP/iOS chooser, directory navigation, selected file export, out-of-order results, failures and empty states passed.")


if __name__ == "__main__":
    main()
