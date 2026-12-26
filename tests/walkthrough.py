"""Exercise the local walkthrough in Chrome. Pass --map to refresh the editable diagram."""
import base64
import hashlib
import json
from pathlib import Path
import sys

from playwright.sync_api import sync_playwright

DOCS = Path(__file__).resolve().parents[1] / "docs"
MAP = DOCS / "flow.excalidraw"


def exercise(page, capture):
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.on("request", lambda request: errors.append(request.url) if not request.url.startswith("file:") else None)
    page.add_init_script("""
      let tick
      window.setInterval = (fn) => {tick = fn; return 1}
      window.clearInterval = () => {tick = null}
      window.advance = n => {while (n-- > 0 && tick) tick()}
    """)
    page.goto((DOCS / "walkthrough.html").as_uri())
    term = page.locator("#window")

    def has(*strings):
        contents = " ".join(term.inner_text().split())
        assert all(item in contents for item in strings), (strings, contents)

    def start(example):
        page.locator(f'[data-start="{example}"]').click()

    def press(*keys):
        for key in keys:
            page.keyboard.press(key)

    def frame(title):
        if capture:
            capture(title, term.screenshot())

    has("SIMULATION", "8.4", "+0.4", "-4.0")
    frame("Scorecard")
    press("Enter")
    has("6.0 / 10", "Accepted conflicting winners")
    frame("Explain the drop")
    press("p")
    has("Prior answer", "Rejected both")
    frame("Check the old answer")
    press("Escape", "Escape", "c")
    frame("Change baseline")
    press("Enter")
    has("vs #42", "+1.1")

    start("new")
    frame("Choose a skill")
    press("ArrowDown", "ArrowDown", "ArrowLeft", "ArrowLeft")
    has("− 8 +")
    press("Enter")
    page.locator("#edit").fill("10")
    press("Enter", "ArrowDown", "ArrowLeft")
    has("Skill vs none")
    press("ArrowDown", "Enter")
    has("Planned trials", "20")
    frame("Review ten tests")
    press("ArrowDown", "Enter")
    has("Result (none)", "Repair restore")
    frame("Read the assignment")
    press("1")
    has("Source 1")
    press("Escape", "e")
    has("Rejects conflicting winners")
    frame("Inspect the rubric")
    press("Escape", "r")
    page.evaluate("advance(3)")
    has("6/20 trials", "Scoring")
    frame("Work in progress")
    press("Escape")
    has("Interrupted")
    frame("Keep completed work")
    press("k")
    page.evaluate("advance(7)")
    has("20/20 trials", "8.4")
    frame("Resume to completion")
    press("x")
    has("Without skill", "7.3")
    frame("Without the skill")

    start("version")
    has("From #41")
    frame("Reuse the suite")
    press("b")
    page.locator("#edit").fill("Normalize imports.\nDo not guess.")
    press("F2")
    has("Normal")
    press("h", "i", "Escape")
    has("Normal")
    press("F2")
    assert page.locator("#edit").input_value().endswith("Do not guess.")
    frame("Paste a revision")
    press("Tab", "Enter")
    has("Pasted skill", "Run")
    press("i")
    has("Normalize imports.")
    frame("Inspect saved input")
    press("Escape", "Enter")
    page.evaluate("advance(10)")
    has("Revision of #41", "vs #41", "8.4")
    assert "Conflicting rows" in page.locator(".selected").inner_text()
    frame("Compare with parent")
    press("m", "Enter")
    has("Revision of #41", "8.4")

    start("failed")
    has("Judge timeout", "Result (none)")
    frame("Judge timeout")
    press("r", "o")
    has("Saved answer", "saved = row")
    frame("Read saved output")
    press("Escape", "a")
    has("Timed out")
    frame("Inspect attempts")
    press("Escape", "Escape")
    has("Unscored", "9/10 tests")
    frame("Partial scorecard")

    page.locator("#mono").click()
    assert page.evaluate("getComputedStyle(document.body).filter") == "grayscale(1)"
    for size in ("80", "40"):
        page.select_option("#size", size)
        start("results")
        has("8.4", "Rerun", "New version")
        assert page.locator("#terminal").evaluate("e=>e.scrollWidth<=e.clientWidth")
        press("ArrowDown", "Enter", "e")
        has("Retry budget")
        page.select_option("#size", "39")
        has("Resize to 40")
        press("ArrowDown")
        page.select_option("#size", size)
        has("Retry budget", "Expected")
    assert not errors, errors


def write_map(frames):
    elements, files = [], {}
    lanes = ["Decide what to keep", "Review the work", "Run and recover",
             "Try a revision", "Investigate a missing score"]

    def add(kind, x, y, width, height, **values):
        n = len(elements) + 1
        elements.append(dict(type=kind, id=f"mb{n:03}", x=x, y=y, width=width, height=height,
                             angle=0, strokeColor="#192331", backgroundColor="transparent",
                             fillStyle="solid", strokeWidth=2, strokeStyle="solid", roughness=0,
                             opacity=100, groupIds=[], frameId=None, roundness=None, seed=n,
                             version=1, versionNonce=n, isDeleted=False, boundElements=[],
                             updated=1, link=None, locked=False) | values)

    def label(x, y, value, size, **style):
        add("text", x, y, len(value)*size*.63, size*1.25, text=value, originalText=value,
            fontFamily=2, fontSize=size, lineHeight=1.25, textAlign="left",
            verticalAlign="top", containerId=None, autoResize=True, **style)

    label(0, -145, "mdBench   /   Skill evaluation", 52)
    label(0, -64, "Interactive walkthrough   ·   Read each row from left to right   ·   Simulated results", 25)
    for i, (title, png) in enumerate(frames):
        lane, col = divmod(i, 4)
        x, y = col * 940, lane * 850
        if col == 0:
            label(0, y, f"0{lane+1}    {lanes[lane]}", 34, strokeColor="#126757")
        group = [f"screen-{i}"]
        label(x, y+70, title, 24, groupIds=group)
        fid = hashlib.sha256(png).hexdigest()[:40]
        url = "data:image/png;base64," + base64.b64encode(png).decode("ascii")
        files[fid] = dict(id=fid, mimeType="image/png", dataURL=url, created=1, lastRetrieved=1)
        w, h = (int.from_bytes(png[j:j+4],"big") for j in (16,20))
        add("image", x, y+120, 810, 810*h/w, fileId=fid, status="saved",
            scale=[1,1], crop=None, groupIds=group)
        if col < 3:
            add("arrow", x+830, y+430, 90, 0, strokeColor="#126757", points=[[0,0],[90,0]],
                lastCommittedPoint=None, startBinding=None, endBinding=None,
                startArrowhead=None, endArrowhead="arrow", elbowed=False)

    MAP.write_text(json.dumps(dict(type="excalidraw", version=2, source="mdBench", elements=elements,
                                  appState=dict(viewBackgroundColor="#f4f7f6"), files=files),
                              separators=(",",":"))+"\n")


if __name__ == "__main__":
    frames = []
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(channel="chrome")
        page = browser.new_page(viewport={"width": 1050, "height": 900})
        exercise(page, (lambda title, png: frames.append((title, png))) if "--map" in sys.argv else None)
        browser.close()
    if frames:
        assert len(frames) == 20
        write_map(frames)
    data = json.loads(MAP.read_text())
    images = [el["fileId"] for el in data["elements"] if el["type"] == "image"]
    assert len(set(images)) == 20
    assert sum(el["type"] == "arrow" for el in data["elements"]) == 15
    for fid in images:
        png = base64.b64decode(data["files"][fid]["dataURL"].split(",")[1], validate=True)
        assert png.startswith(b"\x89PNG") and hashlib.sha256(png).hexdigest().startswith(fid)
    print("Chrome journeys passed, 20 embedded screens and 15 arrows verified")
