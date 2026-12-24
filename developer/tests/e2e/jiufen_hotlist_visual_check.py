"""Exercise hotlist tags and combined filters through the existing library views."""
import json
import os
from pathlib import Path

from playwright.sync_api import expect, sync_playwright
from exam_freeze_visual_check import serve, settle


REPORTS = Path(__file__).parent / "reports"
MOCK = r"""
(() => {
  const remote = ['reading','listening'].flatMap(channel => [
    {id:channel+'-hot',title:'Hot '+channel,channel,parts:['P1','P2'],available:true,
      albums:[{id:'z',title:'Z家精选'}], hotlist:[{part:'P2',rank:3,averageAccuracy:0.73},{part:'P2',rank:4}]},
    {id:channel+'-first',title:'Z first '+channel,channel,parts:['P2'],available:true,
      albums:[], hotlist:[{part:'P2',rank:1}]},
    {id:channel+'-plain',title:'Plain '+channel,channel,parts:['P2'],available:true,albums:[]}
  ]);
  for (const part of ['P1', 'P3', 'P4']) {
    remote.push({
      id:'single-'+part, title:'Listening '+part+' · Planning a community garden', channel:'listening',
      parts:[part], available:true, questionKinds:['single_choice', 'map_labelling'],
      albums:[{id:'garden', title:'社区花园规划'}], hotlist:[]
    });
  }
  const invoke = async (command, args = {}) => {
    if (['suite_list_active','online_suite_list','endless_list_active'].includes(command)) return {ok:true,data:[]};
    if (command === 'practice_library_progress') return {ok:true,data:[{
      assetId:'jiufen:'+args.activity+':'+args.activity+'-first',attemptCount:1,averageAccuracy:null,
      timedAttemptCount:0,totalDurationMs:0,isFavorite:false,isManuallyDone:false
    }]};
    if (command === 'jiufen_restore' || command === 'jiufen_is_connected') return true;
    if (command === 'jiufen_library') return {items:remote,warning:null};
    if (command === 'reading_list_assets' || command === 'listening_list_assets') {
      const activity = command.split('_')[0];
      return {ok:true,data:[{id:activity+'-local',activity,title:'Local '+activity,
        category:'P2',frequency:'high',schemaVersion:2,sourceKind:'builtin'}]};
    }
    if (command === 'list_settings') return {ok:true,data:[]};
    if (command === 'list_history') return {ok:true,data:{items:[],total:0,limit:20,offset:0,nextCursor:null}};
    return {ok:true,data:null};
  };
  window.__TAURI__ = {core:{invoke}};
  window.__TAURI_INTERNALS__ = {invoke};
})();
"""


def check_listening_selection(page, width):
    page.locator("#listening-search").fill("missing")
    page.locator("[data-listening-suite-open]").click()
    page.locator('[data-suite-method="custom"]').click()
    page.locator('[data-suite-flow-mode="classic"]').click()
    page.locator("[data-suite-confirm]").click()
    bar = page.locator("[data-listening-suite-draft]")
    expect(bar.locator("strong")).to_contain_text("0/4")
    expect(page.locator("#listening-search")).to_have_value("")
    expect(page.locator("[data-hotlist-filter]")).to_have_attribute("aria-pressed", "false")
    expect(page.locator("[data-listening-suite-pick]")).to_have_count(5)
    confirm = bar.locator("[data-custom-suite-confirm]")
    expect(confirm).to_be_disabled()
    for part in ("P1", "P2", "P3", "P4"):
        bar.locator(f"[data-custom-suite-category={part}] button").first.click()
        expect(page.locator(f"[data-library-part={part}]")).to_have_attribute("aria-pressed", "true")
        bar.get_by_role("button", name="收起", exact=True).click()
        card = page.locator("[data-listening-asset-id]").first
        expect(card.locator("[data-part]")).to_have_text(part)
        pick = card.locator("[data-listening-suite-pick]")
        pick.click()
        expect(pick).to_have_attribute("aria-pressed", "true")
        bar.get_by_role("button", name="展开已选题", exact=True).click()
    expect(bar.locator("strong")).to_contain_text("4/4")
    expect(confirm).to_be_enabled()
    page.screenshot(path=str(REPORTS / f"listening-custom-suite-{width}.png"), full_page=True)
    bar.locator("[data-custom-suite-category=P4] button").last.click()
    expect(confirm).to_be_disabled()
    bar.locator("[data-custom-suite-cancel]").click()
    expect(bar).to_have_count(0)


def main():
    base = os.environ.get("READING_LIBRARY_VISUAL_BASE_URL")
    process = None
    if not base:
        process, base = serve()
    report = []
    try:
        with sync_playwright() as playwright:
            browser = playwright.chromium.launch()
            try:
                disconnected = browser.new_page()
                disconnected.add_init_script(MOCK.replace("return true;", "return false;"))
                for route in ("/?view=browse", "/listening"):
                    disconnected.goto(f"{base}/#{route}", wait_until="networkidle")
                    source = disconnected.locator('select[aria-label="题源"]')
                    expect(source.locator('option[value="zjia-reading"]')).to_have_count(0)
                    connect = disconnected.get_by_role("link", name="前往设置连接账号")
                    # The default 1280x720 window is compact: the source select is behind 筛选.
                    disconnected.locator("[data-library-filter-toggle]").click()
                    for value in ("jiufen", "idictation", "idictation-exam"):
                        source.select_option(value)
                        expect(connect).to_be_visible()
                    disconnected.locator("[data-library-filter-done]").click()
                    expect(connect).to_be_visible()
                    connect.click()
                    expect(disconnected.locator("#settings-general")).to_be_visible()
                disconnected.close()
                for width in (1440, 360, 320):
                    page = browser.new_page(viewport={"width": width, "height": 900}, reduced_motion="reduce")
                    page.add_init_script(MOCK)
                    for channel, route, selector in (
                        ("reading", "/?view=browse", ".reading-card"),
                        ("listening", "/listening", ".listening-card"),
                    ):
                        page.goto(f"{base}/#{route}", wait_until="networkidle")
                        settle(page, selector)
                        cards = page.locator(selector)
                        expect(cards).to_have_count(7 if channel == "listening" else 4)
                        boxes = cards.evaluate_all("els => els.map(el => el.getBoundingClientRect().toJSON())")
                        assert all(box["left"] >= -1 and box["right"] <= width + 1 for box in boxes)
                        if width == 1440:
                            assert boxes[1]["top"] == boxes[0]["top"] and boxes[0]["width"] < width / 2
                        else:
                            assert boxes[1]["top"] >= boxes[0]["bottom"]
                        if channel == "listening":
                            expect(page.locator("[data-listening-category-filter]")).to_have_count(0)
                            expect(page.locator("[data-part=P4]")).to_have_count(1)
                            page.screenshot(path=str(REPORTS / f"listening-library-cards-{width}.png"), full_page=True)
                        # Compact layouts keep the filters and sort behind the 筛选 button.
                        filters = page.locator("[data-library-filter-toggle]")
                        if filters.count():
                            filters.click()
                        ranks = page.locator("[data-hotlist-tag]")
                        expect(ranks).to_have_count(2)
                        toggle = page.locator("[data-hotlist-filter]")
                        expect(toggle).to_have_attribute("aria-pressed", "false")
                        if channel == "reading":
                            page.locator("#browse-sort-select").select_option("frequency-desc")
                        toggle.click()
                        if channel == "reading":
                            expect(page.locator("#browse-sort-select")).to_have_value("hotlist-rank")
                            expect(page.locator("#browse-sort-select")).to_be_disabled()
                        expect(cards).to_have_count(2)
                        expect(cards.first).to_contain_text(f"Z first {channel}")
                        expect(cards.last).to_contain_text(f"Hot {channel}")
                        expect(ranks).to_contain_text(["#1", "#3"])
                        expect(cards.first.locator('[data-accuracy-band]')).to_have_attribute('data-accuracy-band', 'done')
                        expect(cards.last.locator('[data-accuracy-band]')).to_have_attribute('data-accuracy-band', 'none')
                        expect(cards.last.locator("[data-part]")).to_have_text(["P1", "P2"])
                        expect(cards.first.locator(f"[data-{channel}-attempt-count] strong")).to_have_text("1")
                        expect(page.locator('.inline-message-error')).to_have_count(0)
                        page.locator("[data-library-part=P1]").click()
                        expect(cards).to_have_count(0)
                        page.locator("[data-library-part=P2]").click()
                        expect(cards).to_have_count(2)
                        expect(cards.last.locator(f"[data-{channel}-average-accuracy] strong")).to_have_text("73%")
                        page.locator('select[aria-label="题源"]').select_option("local")
                        expect(cards).to_have_count(0)
                        page.locator('select[aria-label="题源"]').select_option("jiufen")
                        expect(cards).to_have_count(2)
                        expect(ranks).to_contain_text(["#1", "#3"])
                        page.locator('select[aria-label="题源"]').select_option("all")
                        if channel == "reading":
                            expect(page.locator("[data-frequency-filter]")).to_have_count(3)
                            page.locator('[data-index-action="filter-frequency"]').select_option("high")
                        else:
                            page.locator("[data-listening-frequency-filter]").select_option("high")
                        expect(cards).to_have_count(0)
                        toggle.click()
                        expect(cards).to_have_count(1)
                        expect(cards).to_contain_text(f"Local {channel}")
                        if channel == "reading":
                            expect(page.locator('[data-index-action="filter-frequency"]')).to_have_value("high")
                            page.locator('[data-index-action="filter-frequency"]').select_option("all")
                        else:
                            page.locator("[data-listening-frequency-filter]").select_option("all")
                        toggle.click()
                        expect(cards).to_have_count(2)
                        expect(ranks).to_contain_text(["#1", "#3"])
                        toggle.scroll_into_view_if_needed()
                        geometry = toggle.bounding_box()
                        assert geometry and geometry["x"] >= -1 and geometry["x"] + geometry["width"] <= width + 1
                        assert page.evaluate("document.documentElement.scrollWidth <= innerWidth + 1"), f"{channel}/{width} overflows"
                        page.screenshot(path=str(REPORTS / f"jiufen-hotlist-{channel}-{width}.png"), full_page=True)
                        if filters.count():
                            page.locator("[data-library-filter-done]").click()
                        if channel == "listening":
                            check_listening_selection(page, width)
                        report.append({"channel": channel, "width": width, "status": "passed"})
                    page.close()
            finally:
                browser.close()
    finally:
        if process:
            process.terminate()
            process.wait()
    REPORTS.joinpath("jiufen-hotlist-visual-report.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
    print(json.dumps(report))


if __name__ == "__main__":
    main()
