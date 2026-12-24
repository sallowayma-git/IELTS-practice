"""Exercise listening wrong-fill history against deterministic IPC in a Vite browser."""

import argparse
import re

from playwright.sync_api import expect, sync_playwright


def switch_locale(page, locale):
    # A running Vite server can append an HMR query to the module the app loaded.
    page.evaluate("""async locale => {
        const urls = new Set(performance.getEntriesByType('resource')
            .map(entry => new URL(entry.name))
            .filter(url => url.origin === location.origin && url.pathname === '/src/i18n/index.js')
            .map(url => url.href));
        if (!urls.size) throw new Error('The UI locale module was not loaded');
        for (const url of urls) (await import(url)).applyUiLocale(locale);
    }""", locale)


def verify(base_url):
    with sync_playwright() as playwright, playwright.chromium.launch() as browser:
        page = browser.new_page(reduced_motion="reduce")
        page.add_init_script("""
            const rows = [];
            const occurrence = (attemptId, assetId, answer, assetFingerprint, day) => ({
                attemptId, assetId, questionId:'q1', activity:'listening', answer, assetFingerprint, reasonIds:[],
                questionKind:'sentence_completion', questionLabel:'21', title:assetId,
                completedAt:`2026-11-${String(day).padStart(2,'0')}T12:00:00Z`
            });
            rows.push(occurrence('latest','fill-paper','maple troe','same',27));
            rows.push(occurrence('new-version','changed-paper','wrong version answer','old',26));
            rows[1].note = '原来的听力笔记';
            rows.push(occurrence('logged-out','jiufen-native-logged-out','retained answer','remote',25));
            rows.push(occurrence('remote','jiufen-native-remote','essay papers','remote',24));
            for (let day=23; day>=7; day--) rows.push(occurrence(`other-${day}`,'fill-paper',234,'same',day));
            rows.push(occurrence('earlier','fill-paper','maple','same',1));
            const ok = data => ({ok:true,data});
            const makePayload = (fingerprint, answers, sentence) => ({
                asset:{id:'fill-paper', fingerprint, title:'Fill paper', schemaVersion:1},
                payload:{
                    schemaVersion:1, examId:'fill-paper', questionOrder:['q1'],
                    questionGroups:[{groupId:'g1',kind:'sentence_completion',section:3,questionIds:['q1'],
                        bodyHtml:'<p>Another unit buys <input type="text" name="q1"></p>'}],
                    questionDisplayMap:{q1:'21'}, answerKey:{q1:answers},
                    studyMaterial:material(sentence)
                }
            });
            function material(text) {
                return {
                    parts:[{id:'part3',section:3,paragraphs:[{id:'p1',sentences:[
                        {id:'q1-source',text},{id:'other-source',text:'An unlinked transcript sentence'}
                    ]}]}],
                    questions:{q1:{partId:'part3',sentenceIds:['q1-source']}}
                };
            }
            window.fillTest = { calls:[] };
            const invoke = async (name, args={}) => {
                if (['mistake_book_get','listening_get_asset_payload','jiufen_asset_payload',
                     'jiufen_review','dictionary_lookup'].includes(name)) window.fillTest.calls.push([name,args]);
                switch (name) {
                    case 'mistake_book_get': return ok({occurrences:rows,reasons:[]});
                    case 'listening_get_asset_payload': return ok(args.assetId === 'changed-paper'
                        ? makePayload('new','misleading future key','Misleading future original')
                        : makePayload('same',['maple tree','maple',7],'They sold a maple tree.'));
                    case 'dictionary_lookup': return ok({found:true,phonetic:'/ˈmeɪpəl/',example:'Ignore dictionary example'});
                    case 'jiufen_is_connected': return true;
                    case 'jiufen_asset_payload': {
                        if (args.assetId === 'jiufen-native-logged-out') throw new Error('请先登录');
                        return makePayload('remote',null,'Provider base text');
                    }
                    case 'jiufen_review': return {answerKey:{q1:['exam papers','exam papers with notes']},
                        studyMaterial:material('Bring the exam papers to the office.')};
                    case 'list_history': case 'list_history_attempts': return ok({items:[],total:0});
                    case 'get_history_detail': return ok({attempt:{id:args.attemptId,answers:[],status:'completed',
                        assetId:'fill-paper',activity:'listening'}});
                    default: return ok([]);
                }
            };
            window.__TAURI_INTERNALS__ = {invoke};
            window.__TAURI__ = {core:{invoke}};
        """)
        page.goto(f'{base_url.rstrip("/")}/#/history?section=mistake-book&mistakeView=listening-fills')
        listing = page.get_by_role("list", name="筛选后的听力错填")
        detail = page.locator('[data-mistake-detail]')
        expect(listing.get_by_role("listitem")).to_have_count(20)
        expect(page.get_by_text("22 次错填")).to_be_visible()
        assert page.evaluate("fillTest.calls.map(x => x[0])") == ["mistake_book_get"]
        assert page.evaluate("fillTest.calls[0][1].listeningFills") is True

        listing.get_by_role("button", name=re.compile("maple troe")).click()
        expect(detail.get_by_text("They sold a maple tree.")).to_be_visible()
        expect(detail.get_by_text("maple tree", exact=True)).to_be_visible()
        expect(detail.get_by_text("/ˈmeɪpəl/")).to_be_visible()
        expect(detail.get_by_text("7", exact=True)).to_be_visible()
        expect(detail.get_by_text("An unlinked transcript sentence")).to_have_count(0)
        expect(detail.get_by_text("Ignore dictionary example")).to_have_count(0)
        expect(page.locator("dialog.mistake-book__modal")).to_have_attribute("open", "")
        assert page.evaluate("fillTest.calls.filter(x => x[0] === 'dictionary_lookup').map(x => x[1].term)") == ["maple"]
        page.go_back()
        expect(detail).to_have_count(0)

        listing.get_by_role("button", name=re.compile("wrong version answer")).click()
        expect(detail.get_by_text("题库版本已变化", exact=False)).to_be_visible()
        expect(detail.get_by_text("wrong version answer", exact=True)).to_be_visible()
        expect(detail.get_by_text("misleading future key")).to_have_count(0)
        expect(detail.get_by_text("Misleading future original")).to_have_count(0)
        note = detail.locator('[data-mistake-note]')
        note.fill("尚未保存的修改")
        evidence_calls = page.evaluate("fillTest.calls.length")
        switch_locale(page, "en-US")
        expect(detail.get_by_text("The question bank changed", exact=False)).to_be_visible()
        expect(detail.get_by_text("题库版本已变化", exact=False)).to_have_count(0)
        expect(note).to_have_value("尚未保存的修改")
        page.context.grant_permissions(["clipboard-read", "clipboard-write"])
        detail.get_by_role("button", name="Copy question").click()
        expect(page.get_by_text("Copied this fill-in mistake.")).to_be_visible()
        copied = page.evaluate("navigator.clipboard.readText()")
        assert "Material status: The question bank changed" in copied, copied
        assert "原来的听力笔记" in copied, copied
        assert page.evaluate("fillTest.calls.length") == evidence_calls
        switch_locale(page, "zh-CN")
        expect(detail.get_by_text("题库版本已变化", exact=False)).to_be_visible()
        expect(note).to_have_value("尚未保存的修改")

        page.keyboard.press("Escape")
        expect(detail).to_have_count(0)
        listing.get_by_role("button", name=re.compile("retained answer")).click()
        expect(detail.get_by_text("retained answer", exact=True)).to_be_visible()
        expect(detail.get_by_text("题面或解析暂不可用", exact=False)).to_be_visible()
        evidence_calls = page.evaluate("fillTest.calls.length")
        switch_locale(page, "en-US")
        expect(detail.get_by_text("The question or explanation is unavailable", exact=False)).to_be_visible()
        assert page.evaluate("fillTest.calls.length") == evidence_calls
        switch_locale(page, "zh-CN")
        page.keyboard.press("Escape")
        expect(detail).to_have_count(0)
        listing.get_by_role("button", name=re.compile("essay papers")).click()
        expect(detail.get_by_text("Bring the exam papers to the office.")).to_be_visible()
        expect(detail.get_by_text("exam papers", exact=True)).to_be_visible()
        expect(detail.get_by_text("exam papers with notes", exact=True)).to_be_visible()

        page.keyboard.press("Escape")
        expect(detail).to_have_count(0)
        page.get_by_role("button", name="下一页").click()
        expect(listing.get_by_role("listitem")).to_have_count(2)
        listing.get_by_role("button", name=re.compile("本人答案 · maple ")).click()
        expect(detail.get_by_role("link", name="在本次复盘中查看")).to_have_attribute(
            "href", re.compile(r"#/listening/fill-paper/review/earlier\?question=q1")
        )
        detail.get_by_role("link", name="在本次复盘中查看").click()
        page.wait_for_url(re.compile(r"/review/earlier\?question=q1"))
        page.go_back()
        expect(detail.get_by_text("maple", exact=True).first).to_be_visible()
        expect(page.get_by_text("2 / 2", exact=True)).to_be_visible()
        page.keyboard.press("Escape")
        expect(detail).to_have_count(0)

        # The default 1280x720 window is compact: the filters open from one button.
        page.locator("[data-mistake-filters]").click()
        page.get_by_label("起始日期").fill("2026-11-27")
        expect(listing.get_by_role("listitem")).to_have_count(1)
        expect(listing.get_by_text("maple troe", exact=False)).to_be_visible()
        page.locator('[data-mistake-view="overview"]').click()
        expect(page.get_by_role("list", name="筛选后的错题")).to_be_visible()
        assert page.evaluate("fillTest.calls.filter(x => x[0] === 'mistake_book_get').at(-1)[1].listeningFills") is None

        switch_locale(page, "en-US")
        page.evaluate("location.hash = '#/history?q=unmatched-entry'")
        expect(page.get_by_text("No records match these filters.", exact=True)).to_be_visible()
        expect(page.get_by_text("当前筛选条件下没有记录。", exact=True)).to_have_count(0)
    print("listening mistake book: passed")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("base_url")
    verify(parser.parse_args().base_url)
