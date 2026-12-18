"""Run with python3 and Playwright Chromium. Pass a new PNG path to export the app icon."""
import base64
from pathlib import Path
import subprocess
import sys

from playwright.sync_api import sync_playwright


def page_source(icon):
    # System Python has GTK bindings. Keep Playwright out of the installed app.
    script = """import runpy, sys
app = runpy.run_path(sys.argv[1], run_name="orbit")
print(app["markup"](sys.argv[2] == "icon", inline=True))"""
    launcher = Path(__file__).with_name("wasatch-launcher")
    return subprocess.check_output(["/usr/bin/python3", "-c", script, launcher,
                                    "icon" if icon else "app"], text=True)


def settle(page, condition):
    for _ in range(100):
        if page.evaluate(condition):
            return
        page.wait_for_timeout(100)
    raise AssertionError(condition)


def check(page):
    page.evaluate("""() => {
      window.webkit={messageHandlers:{launch:{postMessage:s=>window.command=JSON.parse(s)}}};
      window.errors=[];
      function sample(){
        const p=$('pin').getBoundingClientRect();
        errors.push(Math.hypot(p.left+p.width/2-cx,p.top+p.height/2-cy));
        requestAnimationFrame(sample);
      }
      sample();
    }""")
    assert not page.is_visible("aside")
    page.mouse.click(1323, 540)
    page.wait_for_selector("body.active #left")
    settle(page, "Math.abs(zoom-1.57)<.002")
    page.click("nav button")
    settle(page, "Math.abs(lon-aimLon)<.01")
    page.click("#go")
    walk = page.evaluate("command")
    assert walk["point"] == [40.701214, -111.858794] and not walk["plane"]
    assert walk["display"][0] == 2 and walk["time"] == "15:30"
    page.click("#scenes")
    page.keyboard.press("End")
    page.keyboard.press("Enter")
    page.click("#fly")
    assert page.evaluate("command.plane && command.scene==='west' && command.time==='Original'")
    page.locator("#time").press("Home")
    page.click("#cloud")
    page.keyboard.press("End")
    page.keyboard.press("Enter")
    page.click("#go")
    assert page.evaluate("command.time==='06:00' && command.weather===4")
    page.mouse.move(960, 540)
    page.mouse.down()
    page.mouse.move(780, 430, steps=8)
    page.mouse.up()
    page.click("#go")
    assert page.evaluate("!command.scene && command.point[0]===aimLat && command.point[1]===aimLon")
    assert page.evaluate("errors.length>1 && Math.max(...errors)===0")
    print("Marker stayed centered over", page.evaluate("errors.length"), "frames")
    page.click("#scenes")
    page.get_by_role("option", name="Khumbu Himal").click()
    page.click("#fly")
    assert page.evaluate("command.plane && !command.scene && command.point.join(',')==='27.977,86.853'")
    page.click("#scenes")
    page.get_by_role("option", name="Himalaya west").click()
    page.click("#fly")
    assert page.evaluate("command.plane && !command.scene && command.point.join(',')==='27.978,86.853'")
    page.click("#scenes")
    page.get_by_role("option", name="San Francisco Bay").click()
    page.click("#fly")
    assert page.evaluate("command.plane && !command.creative && !command.scene && command.point.join(',')==='37.822,-122.419'")
    page.click("#coords")
    page.fill("#coords", "-33.905, 18.399")
    page.keyboard.press("Enter")
    page.click("#flight")
    page.get_by_role("option", name="Creative").click()
    page.click("#fly")
    assert page.evaluate("command.plane && command.creative && command.point.join(',')==='-33.905,18.399'")
    page.click("#coords")
    page.fill("#coords", "91, 0")
    page.keyboard.press("Enter")
    assert not page.evaluate("$('coords').checkValidity()")
    page.keyboard.press("Escape")
    page.click("#options")
    for name in ("size", "lens", "depth", "fps"):
        button = page.locator("#" + name)
        original = button.inner_text()
        button.click()
        page.keyboard.press("End")
        page.keyboard.press("Escape")
        assert button.inner_text() == original and not page.is_visible("#menu")
        assert page.is_visible("#settings")
    page.click("#done")
    page.evaluate("notify({step:3,total:9,status:'Reading terrain',stop:'Cancel'})")
    settle(page, "Math.abs(cy-innerHeight*.36)<.01")
    assert page.get_attribute("#orbit", "aria-valuenow") == "3"
    page.keyboard.press("Escape")
    page.click("#stop")
    assert page.evaluate("command.action==='stop'")
    page.evaluate("$('session').close()")
    settle(page, "cy===innerHeight/2")
    page.evaluate("notify({step:6,total:9,status:'Preparing the atmosphere',stop:'Cancel'})")
    page.evaluate("notify({live:true,total:9,status:'World running',stop:'Stop world',canRecord:true})")
    page.wait_for_selector("#live")
    page.click("#moment")
    page.keyboard.press("End")
    page.keyboard.press("Enter")
    assert page.evaluate("command.action==='time 6'")
    page.click("#weather")
    page.click("#option-1")
    assert page.evaluate("command.action==='weather 1'")
    page.evaluate("notify({live:true,status:'Recording',recording:true,canRecord:true,stop:'Stop world'})")
    assert page.inner_text('[data-action="record"]') == "Stop clip"
    page.evaluate("$('session').close()")
    page.click("#approach")
    page.click("#back")
    page.wait_for_selector("aside", state="hidden")


if __name__ == "__main__":
    export = len(sys.argv) == 2
    with sync_playwright() as pw:
        browser = pw.chromium.launch(args=["--disable-gpu", "--use-angle=swiftshader", "--enable-unsafe-swiftshader"])
        viewport = {"width": 512, "height": 512} if export else {"width": 1920, "height": 1080}
        page = browser.new_page(viewport=viewport)
        page.set_content(page_source(export))
        page.wait_for_selector("canvas[data-ready]")
        if export:
            with open(sys.argv[1], "xb") as output:
                output.write(base64.b64decode(page.evaluate("canvas.toDataURL().split(',')[1]")))
        else:
            check(page)
        browser.close()
