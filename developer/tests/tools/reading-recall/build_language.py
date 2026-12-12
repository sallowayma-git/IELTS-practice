#!/usr/bin/env python3
"""Build compact offline reading language notes from the current resource pack."""

from __future__ import annotations

import argparse
import json
import re
from collections import Counter
from html.parser import HTMLParser
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
MANIFEST = ROOT / "assets/resource-pack/reading/manifest.json"
ANALYSIS_DIR = ROOT / "assets/generated/sentence-analysis"
DICT_BUNDLE = ROOT / "assets/wordlists/ecdict_reading.bundle.js"
CORE_WORDS = ROOT / "assets/wordlists/ielts_core.json"
DIMENSIONS = ROOT / "assets/wordlists/word_dimensions.json"
OUTPUT = ROOT / "apps/writing-vue/src/modules/reading-recall/language.json"

# Only phrase relations reviewed for equivalence in reading-test contexts.
# A candidate is emitted only when the question phrase and source phrase both
# occur in the same exam's question material and passage.
STOP = set(
    "a an the and or but if while when where who whom which that this these those it its they them their he she his her we you i me my our is are was were be been being do does did have has had can could may might will would should to of in on at by for from with about as into over after before between through across during against not no than then also very more most some any all each other another such only own so too".split()
)
LOW_VALUE = set(
    "became began become begin first second third water people there made make used use got get went go much very good new many small large old young great like likely way thing things took take however therefore also still".split()
).union(STOP)


class TextCollector(HTMLParser):
    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.parts: list[str] = []

    def handle_data(self, data: str) -> None:
        t = data.strip()
        if t:
            self.parts.append(t)


def text_from_html(source: str) -> str:
    parser = TextCollector()
    parser.feed(source)
    return " ".join(parser.parts)


def load_json(path: Path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


def passage_text(payload: dict) -> str:
    parts = []
    for block in payload.get("passage", {}).get("blocks", []):
        if block.get("kind") in ("html", "text"):
            parts.append(text_from_html(block.get("html", block.get("bodyHtml", ""))))
        elif isinstance(block.get("text"), str):
            parts.append(block["text"])
    return " ".join(parts)


def load_dictionary() -> dict[str, str]:
    source = DICT_BUNDLE.read_text(encoding="utf-8-sig")
    match = re.search(r"entries:\s*(\[.*?\])\s*};", source, re.S)
    if not match:
        raise ValueError("Could not locate embedded ECDICT entries")
    entries = json.loads(match.group(1))
    result = {}
    for entry in entries:
        word = str(entry.get("w", "")).lower()
        meaning = str(entry.get("t", ""))
        # Keep only usable Chinese glosses; discard POS-only and malformed entries.
        if re.fullmatch(r"[a-z][a-z'-]{3,24}", word) and re.search(r"[\u3400-\u9fff]", meaning):
            meaning = re.sub(r"^(?:[a-z]+\.)\s*", "", meaning).split(";", 1)[0].strip(" ,，；")
            result.setdefault(word, meaning[:48])
    return result


def load_vocabulary_sources() -> tuple[dict[str, str], dict[str, dict]]:
    core = {
        x["word"].lower(): x["meaning"] for x in load_json(CORE_WORDS) if x.get("word") and x.get("meaning")
    }
    dims = load_json(DIMENSIONS).get("words", {})
    return core, dims


def clean_meaning(raw: str) -> str:
    # Keep the complete first Chinese-semicolon-delimited sense; retain commas.
    raw = re.split(r"[；;]", raw, maxsplit=1)[0].strip(" ，,")
    raw = re.sub(
        r"^(?:(?:n|v|vt|vi|a|adj|ad|adv|prep|conj|pron|num|excl)(?:\./(?:n|v|vt|vi|a|adj|ad|adv))?\.)\s*",
        "",
        raw,
        flags=re.I,
    )
    raw = re.sub(
        r"\s+(?:the|a|an|to|of|is|are|was|were|be|been|being|used|means|having|that)\b.*$",
        "",
        raw,
        flags=re.I,
    )
    raw = re.sub(r"\s+[a-z][a-z'-]*(?:\s+[a-z][a-z'-]*){3,}$", "", raw)
    return raw[:70].strip(" ，,")


def pick_words(
    passage: str, dictionary: dict[str, str], core: dict[str, str], dimensions: dict[str, dict]
) -> list[dict]:
    counts = Counter(w.lower() for w in re.findall(r"\b[A-Za-z][A-Za-z'-]{3,24}\b", passage))
    ranked = []
    for word, count in counts.items():
        if word in LOW_VALUE or (word not in core and word not in dictionary):
            continue
        # Favor meaningful lexical items repeated in the passage, while avoiding
        # proper-name candidates (capitalized at every occurrence).
        appearances = re.findall(r"\b" + re.escape(word) + r"\b", passage, re.I)
        proper = sum(1 for a in appearances if a[0].isupper()) >= max(1, len(appearances) - 1)
        if proper:
            continue
        meaning = clean_meaning(dictionary.get(word, core.get(word, "")))
        if len(meaning) < 2 or not re.search(r"[\u3400-\u9fff]", meaning):
            continue
        level = dimensions.get(word, {}).get("l", 0)
        # Prefer IELTS core and level 3+ vocabulary; exact context occurrence
        # must still be present and generic/low-value terms are excluded.
        score = (
            (12 if word in core else 0) + min(level, 5) * 1.5 + min(count, 4) * 2 + min(len(word), 12) * 0.25
        )
        ranked.append((score, word, meaning))
    ranked.sort(key=lambda x: (-x[0], x[1]))
    return [{"term": w, "meaning": meaning} for _, w, meaning in ranked[:8]]


def pick_sentences(analysis: list) -> list[dict]:
    candidates = []
    for item in analysis:
        sentence = re.sub(r"\s+", " ", item.get("text", "")).strip()
        detail = item.get("analysis", {})
        if len(sentence) < 85 or not detail.get("gist") or not detail.get("skeleton"):
            continue
        if not re.search(r"[A-Za-z].*[.!?]$", sentence):
            continue
        candidates.append(
            (len(sentence), {"text": sentence, "gist": detail["gist"], "skeleton": detail["skeleton"]})
        )
    # Select long sentences with minimal text overlap, maintaining passage order.
    selected = []
    for _, item in sorted(candidates, key=lambda x: -x[0]):
        words = set(re.findall(r"[a-z]{4,}", item["text"].lower()))
        if any(
            len(words & set(re.findall(r"[a-z]{4,}", old["text"].lower()))) / max(1, len(words)) > 0.72
            for old in selected
        ):
            continue
        selected.append(item)
        if len(selected) == 2:
            break
    return selected


def fallback_analysis(payload: dict) -> list[dict]:
    """Use reviewed sentences for new versions without a sentence pack."""
    if payload.get("examId") in MANUAL_SENTENCES:
        return [
            {
                "sentenceId": "manual",
                "text": x["text"],
                "analysis": {"skeleton": x["skeleton"], "gist": x["gist"]},
            }
            for x in MANUAL_SENTENCES[payload["examId"]]
        ]
    return []


TAG_POINTS = {
    "passive": ("被动语态", "关注主语承受的动作；by 短语可补出动作执行者。"),
    "relative_clause": ("定语从句", "关系从句补充说明前面的名词，定位时先确认关系词指代对象。"),
    "comparison": ("比较结构", "比较成分限定数量或程度；核对比较对象与比较范围。"),
    "nonfinite": ("非谓语补充动作", "非谓语结构压缩补充动作或结果，需回看其逻辑主语。"),
    "cause": ("因果关系", "因果连接成分提示原因与结果方向，避免把两者颠倒。"),
    "condition": ("条件关系", "条件从句说明主句成立的前提，注意条件是否真实发生。"),
    "negation": ("否定范围", "先确定否定词修饰的成分，避免漏掉局部否定或双重否定。"),
    "contrast": ("转折关系", "转折连接词提示前后信息方向改变，答案常落在转折后的限定内容。"),
}

MANUAL_SENTENCES = {
    "p2-medium-258": [
        {
            "text": "The key roles in the cast were invariably rich old men, usually portrayed as cowardly and disreputable; young lovers whose parents refuse to let them marry; and ingenious and quick-witted servants.",
            "gist": "剧中主要角色通常包括被塑造成懦弱且名声不佳的富有老人、父母不许成婚的年轻恋人，以及机敏聪慧的仆人。",
            "skeleton": "The key roles were rich old men; young lovers; and ingenious servants.",
        },
        {
            "text": "Pantomime offers us the anarchic excitements of a topsy-turvy world only to give us the assurance of harmony restored.",
            "gist": "哑剧先让观众体验颠倒失序世界的狂欢，最终又让人确信秩序与和谐会恢复。",
            "skeleton": "Pantomime offers excitements only to give assurance of restored harmony.",
        },
    ],
    "p1-high-118": [
        {
            "text": "There was no single moment in history when science replaced mysticism as a means of explaining the workings of the world; but the lives of two men neatly circumscribe the transition, which occurred more or less as the sixteenth century became the seventeenth.",
            "gist": "科学取代神秘主义并非发生在某个单一时刻；两位人物的生平恰好勾勒出这一转变，而转变大致发生在16世纪迈向17世纪之际。",
            "skeleton": "There was no single moment; but the lives of two men circumscribe the transition.",
        },
        {
            "text": "His investigations were so thorough and complete that, after Gilbert, nothing new was added to scientific knowledge of magnetism for two centuries, until the discovery of electromagnetism in the 1820s and the subsequent work of Michael Faraday.",
            "gist": "Gilbert的研究极为全面，此后两个世纪里，磁学知识几乎没有新进展，直到19世纪20年代电磁学被发现，以及Michael Faraday随后开展研究。",
            "skeleton": "His investigations were so thorough that nothing new was added for two centuries.",
        },
    ],
    "p2-high-124": [
        {
            "text": "When a well-run business applies its vast resources and expertise to social problems that it understands and in which it has a stake, it can have a greater impact than any other organization.",
            "gist": "经营良好的企业若把丰富资源和专业能力用于自己熟悉且有切身利益的社会问题，其影响力可能超过其他任何组织。",
            "skeleton": "a business can have a greater impact when it applies its resources to relevant social problems.",
        },
        {
            "text": "The essential test that should guide CSR is not whether a cause is worthy but whether it presents an opportunity to create shared value – that is, a meaningful benefit for society that is also valuable for the business.",
            "gist": "企业社会责任的关键判断标准不是某项事业是否值得支持，而是它能否创造共享价值，即既有益于社会、也对企业有价值。",
            "skeleton": "The essential test is not whether a cause is worthy but whether it creates shared value.",
        },
    ],
    "p2-high-128": [
        {
            "text": "Since the 1990s, virtually all of us have spent part of our day multitasking – that is, either switching from one task to another or juggling two or more things at the same time.",
            "gist": "自20世纪90年代以来，几乎每个人每天都会花一部分时间处理多项任务，也就是在任务间切换，或同时兼顾两件及以上的事情。",
            "skeleton": "virtually all of us have spent part of our day multitasking.",
        },
        {
            "text": "The study found that for all task types, the participants lost time when they had to move from one undertaking to another, and that it took significantly longer to complete what they were doing when switching between more complicated tasks.",
            "gist": "研究发现，无论任务类型如何，参与者在任务切换时都会损失时间；切换较复杂的任务时，完成手头工作的耗时显著增加。",
            "skeleton": "The study found that participants lost time, and that it took longer to complete tasks.",
        },
    ],
    "p3-high-159": [
        {
            "text": "Given that the origins of many of the Grimms’ fairy tales reach throughout Europe and into the Middle East and Orient, the question must be asked: How German are the Grimms’ tales?",
            "gist": "既然许多格林童话的源头遍及欧洲、中东和东方，就必须追问：格林童话究竟有多“德国”？",
            "skeleton": "the question must be asked: How German are the Grimms’ tales?",
        },
        {
            "text": "The tales may reflect the specific values of 19th-century German society, but that has not stopped the tales from being embraced by almost every culture and nationality in the world.",
            "gist": "这些故事或许体现19世纪德国社会的特定价值观，但这并未妨碍世界上几乎所有文化和民族接受它们。",
            "skeleton": "The tales may reflect German values, but that has not stopped them from being embraced worldwide.",
        },
    ],
    "p3-low-166": [
        {
            "text": "Since that time, two critical pieces of evidence have been found on Earth which support the idea that Mars has life.",
            "gist": "此后，地球上发现了两项关键证据，支持火星存在生命这一观点。",
            "skeleton": "two critical pieces of evidence have been found which support the idea.",
        },
        {
            "text": "A second area of support for the idea that living organisms could survive Mars’s harshness has been provided by the study of extremophiles, bacteria that have been found in increasingly hostile landscapes on Earth – acid lakes, for example, and volcanoes.",
            "gist": "极端微生物研究提供了另一项支持：这些细菌能在地球上越来越恶劣的环境中生存，例如酸性湖泊和火山区域，因此生命或能承受火星的严酷环境。",
            "skeleton": "a second area of support has been provided by the study of extremophiles.",
        },
    ],
    "p3-low-76": [
        {
            "text": "New research demonstrates that teaching such a sign language to babies who have no hearing problem improves their language skills as they develop.",
            "gist": "新研究表明，向听力正常的婴儿教授手语，能促进他们成长过程中的语言能力。",
            "skeleton": "New research demonstrates that teaching sign language improves babies’ language skills.",
        },
        {
            "text": "Studies show that even when human beings are in the initial stages of acquiring a second language, their second language vocabulary is not stored in the same area of the left side of the brain as the person's first language.",
            "gist": "研究显示，即使在人们学习第二语言的初期，第二语言词汇储存的位置也与母语词汇在大脑左侧的位置不同。",
            "skeleton": "Studies show that second-language vocabulary is not stored in the same area as first-language vocabulary.",
        },
    ],
    "p1-high-254": [
        {
            "text": "But unlike metals that can be forged or bent into any desired shape, the materials available to Maori imposed limitations on hook design because of the nature of their structure, and compromises were necessary.",
            "gist": "金属可以锻造或弯成任意形状；毛利人可获得的材料受自身结构限制，鱼钩设计因此受限，也必须作出折中。",
            "skeleton": "the materials available to Maori imposed limitations, and compromises were necessary.",
        },
        {
            "text": "Two hundred and thirty years later, a study of Maori fish hooks undertaken by Victoria University showed that the unusual design was related to how the hooks functioned - catching fish by rotating away from the direction of the point and becoming wedged under the jaw, rather than penetrating the side of the fish's mouth in the manner of a European hook, or by acting as a lever as proposed by some archaeologists.",
            "gist": "维多利亚大学的研究发现，毛利鱼钩的特殊形状与其捕捉方式有关：鱼钩转向钩尖的反方向并卡在鱼下颌，而非像欧洲鱼钩那样刺穿鱼嘴，也不是充当杠杆。",
            "skeleton": "a study showed that the unusual design was related to how the hooks functioned.",
        },
    ],
    "p1-high-257": [
        {
            "text": "One soap was outstanding; it foamed up easily, it was sweet-scented, and it met all his criteria except one - it was too expensive, because its manufacturers raised the price when they realised Lever wanted an exclusive deal.",
            "gist": "有一种肥皂表现出色：容易起泡、气味香甜，也符合Lever的所有要求，唯独价格太高，因为制造商发现他想独家采购后提高了价格。",
            "skeleton": "One soap was outstanding; it foamed, it was sweet-scented, and it met all his criteria except one.",
        },
        {
            "text": "A rapidly-increasing standard of living and the ready availability of the washing machine meant that powders were replacing bar soaps in many homes.",
            "gist": "生活水平迅速提高，加上洗衣机普及，使许多家庭开始用洗衣粉替代块状肥皂。",
            "skeleton": "A rising standard of living and the availability of washing machines meant that powders were replacing bar soaps.",
        },
    ],
    "p2-low-252": [
        {
            "text": "His greatest strength as a portraitist is that regardless of the status of the sitter, be they a king or a queen, a soldier, a priest or writer, it was the person he showed first and their position second.",
            "gist": "戈雅作为肖像画家的最大长处，是无论模特身份高低——国王、王后、士兵、牧师或作家——他总是先呈现人物本身，再呈现其社会地位。",
            "skeleton": "His greatest strength is that it was the person he showed first and their position second.",
        },
        {
            "text": "It was this trait, most apparent in his royal portraiture, which has led him to be seen as satirising the Bourbon monarchy rather than as a painter who depicted what he saw without using the usual flattering conventions.",
            "gist": "这一特点在他的王室肖像中最明显，也因此有人认为他是在讽刺波旁王朝，而非一位不采用惯常奉承手法、如实描绘所见的画家。",
            "skeleton": "It was this trait which has led him to be seen as satirising the Bourbon monarchy.",
        },
    ],
    "p2-low-253": [
        {
            "text": "Studies from numerous countries suggest that IQ scores have been rising fast since at least the 1950s - enough to mean that someone with an IQ classed as average at that time could be labelled as having low intelligence today.",
            "gist": "多国研究显示，至少从20世纪50年代起，智商分数持续快速上升；当年被列为平均水平的人，如今可能会被评为智力偏低。",
            "skeleton": "Studies suggest that IQ scores have been rising fast.",
        },
        {
            "text": "Flynn feels that his eponymous effect is meaningful, but does not interpret it as evidence that people are becoming cleverer.",
            "gist": "Flynn认为以他命名的效应确实存在，但不把它解释为人类正在变得更聪明的证据。",
            "skeleton": "Flynn feels that the effect is meaningful, but does not interpret it as evidence.",
        },
    ],
    "p3-high-255": [
        {
            "text": "However, recent publications suggest that language and music may equally be able to tell us who we are and where we are from — emotionally and biologically.",
            "gist": "不过，近期研究认为，语言和音乐都可能帮助我们了解自身身份与来源，包括情感和生物学层面。",
            "skeleton": "recent publications suggest that language and music may tell us who we are and where we are from.",
        },
        {
            "text": "Using a database of over 100,000 brief segments of speech, they noted which frequency had the greatest emphasis in each sound and discovered that the resulting frequencies corresponded closely to the chromatic scale.",
            "gist": "他们利用十万多个短语音片段组成的数据库，记录每种声音中最突出的频率，并发现这些频率与半音音阶高度对应。",
            "skeleton": "they noted which frequency had the greatest emphasis and discovered that the frequencies corresponded to the chromatic scale.",
        },
    ],
    "p3-high-256": [
        {
            "text": "One of the most important of these assumptions was the belief that in primitive societies, before the invention of money and a banking system, people relied on barter: exchanging goods and services instead of buying or selling them.",
            "gist": "其中一个关键假设是：在货币和银行体系出现之前，原始社会依靠物物交换，以商品和服务互换代替买卖。",
            "skeleton": "One important assumption was the belief that people relied on barter.",
        },
        {
            "text": "The problem with this barter system is that, even if they each have a surplus of the goods they wish to sell, no trade will occur unless the potential buyer has something which the seller needs.",
            "gist": "物物交换的问题在于，即使双方都有想出售的剩余商品，只要潜在买家没有卖家需要的东西，交易就无法发生。",
            "skeleton": "The problem is that no trade will occur unless the buyer has something the seller needs.",
        },
    ],
}


def pick_points(analysis: list) -> list[dict]:
    seen = set()
    points = []
    for item in analysis:
        detail = item.get("analysis", {})
        tags = {tag for node in detail.get("nodes", []) for tag in node.get("tags", [])}
        for tag, (title, template) in TAG_POINTS.items():
            if tag not in tags or title in seen:
                continue
            seen.add(title)
            excerpt = detail.get("gist", "")
            text = template + (f" 例：{excerpt}" if excerpt else "")
            points.append({"id": None, "title": title, "text": text})
            if len(points) >= 2:
                return points
    return points


def explanation_items(payload: dict) -> list[dict]:
    result = []
    for section in payload.get("reviewExplanations", {}).get("questionExplanations", []):
        result.extend(x for x in section.get("items", []) if x.get("questionId") and x.get("text"))
    return result


def pick_question_points(payload: dict) -> list[dict]:
    if payload["examId"] == "p2-medium-258":
        return [
            {
                "id": "q3",
                "title": "段落主旨与例子",
                "text": "C 段同时提到古罗马诗歌和意大利戏剧。两者都是创作素材，标题应概括两种艺术来源的结合。",
            },
            {
                "id": "q13",
                "title": "区分人物和角色",
                "text": "E 段描述小丑惩罚警察，自己却从未被捕。题目问的是扮演小丑的演员，回看人物姓名 Joseph Grimaldi。",
            },
        ]
    points = []
    cues = [
        "对应",
        "同义",
        "替换",
        "范围",
        "限定",
        "转折",
        "相反",
        "排除",
        "未提及",
        "没有说明",
        "not given",
        "false",
        "true",
        "而非",
        "只有",
        "仅",
    ]
    for item in explanation_items(payload):
        raw = item["text"]
        rationale = raw.split("解析：", 1)[-1].strip()
        if rationale == raw.strip() or len(rationale) < 15:
            continue
        score = sum(rationale.lower().count(cue.lower()) for cue in cues)
        # Prefer explicit lexical mapping and limits over generic paragraph matches.
        score += 3 * len(
            re.findall(
                r"[A-Za-z][A-Za-z'-]*(?:\s+[A-Za-z][A-Za-z'-]*)?\s*对应\s*[A-Za-z][A-Za-z'-]*(?:\s+[A-Za-z][A-Za-z'-]*)?",
                rationale,
            )
        )
        if score == 0:
            continue
        if "对应" in rationale or "同义" in rationale or "替换" in rationale:
            title = "题干与原文表达对应"
        elif any(x in rationale for x in ("范围", "限定", "只有", "仅", "rather than", "instead")):
            title = "范围与限制"
        elif any(x in rationale.lower() for x in ("not given", "未提及", "没有说明")):
            title = "未提及与推断边界"
        elif any(x in rationale.lower() for x in ("false", "true", "相反")):
            title = "判断题证据核对"
        else:
            title = "定位与信息核对"
        # Preserve the explanation's actual rationale, trimming only excess length.
        rationale = re.sub(r"\s+", " ", rationale)
        if len(rationale) > 220:
            rationale = rationale[:217].rstrip("，,；;。 ") + "…"
        points.append({"id": item["questionId"], "title": title, "text": rationale, "_score": score})
    points.sort(key=lambda p: (-p["_score"], p["id"]))
    result = []
    seen = set()
    for item in points:
        key = (item["id"], item["title"])
        if key in seen:
            continue
        seen.add(key)
        result.append({k: v for k, v in item.items() if k != "_score"})
        if len(result) == 2:
            break
    return result


def reviewed_pairs(payload, passage, pairs):
    def normalized(text):
        return " " + re.sub(r"[^a-z]+", " ", text.lower()).strip() + " "

    for pair in pairs:
        group = next(g for g in payload["questionGroups"] if pair["id"] in g["questionIds"])
        text = text_from_html(group.get("bodyHtml") or group.get("leadHtml") or "")
        if normalized(pair["from"]) not in normalized(text) or normalized(pair["to"]) not in normalized(
            passage
        ):
            raise ValueError(f"Review outdated paraphrase: {payload['examId']} {pair}")
    return pairs


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=OUTPUT)
    args = parser.parse_args()
    manifest = load_json(MANIFEST)
    reviewed = load_json(Path(__file__).with_name("pairs.json"))
    dictionary = load_dictionary()
    core, dimensions = load_vocabulary_sources()
    result = {}
    stats = Counter()
    for entry in manifest.get("entries", []):
        exam_id = entry["examId"]
        payload = load_json(ROOT / "assets/resource-pack/reading" / entry["file"])
        analysis_path = ANALYSIS_DIR / f"{exam_id}.json"
        analysis = load_json(analysis_path) if analysis_path.exists() else []
        if not analysis:
            analysis = fallback_analysis(payload)
        passage = passage_text(payload)
        words = pick_words(passage, dictionary, core, dimensions)

        # A bundled sentence pack may refer to a different revision of the same title.
        def compact(text):
            return re.sub("[^a-z]", "", text.lower())

        original = compact(passage)
        analysis = [row for row in analysis if compact(row["text"]) in original]
        sentences = pick_sentences(analysis)
        if len(sentences) < 2:
            fallback = fallback_analysis(payload)
            fallback = [row for row in fallback if compact(row["text"]) in original]
            sentences = pick_sentences(fallback)
        if len(sentences) < 2:
            fallback = fallback_analysis(payload)
            fallback = [row for row in fallback if compact(row["text"]) in original]
            sentences = pick_sentences(fallback)
        glosses = {
            "p1-medium-63": {
                "tough": "坚韧的，难以分解的",
                "chemical": "化学物质",
                "sophisticated": "复杂精密的",
            },
            "p1-high-118": {"circumscribe": "界定，勾勒"},
            "p1-high-254": {"hook": "鱼钩", "replicate": "仿制，复制"},
            "p2-high-124": {"corporate": "企业的", "impact": "影响", "responsibility": "责任"},
            "p2-high-128": {"focus": "专注，注意力", "imaginative": "有想象力的"},
            "p3-high-159": {"literate": "识字的", "popularity": "受欢迎，流行"},
            "p3-low-166": {"presence": "存在", "hostile": "恶劣的"},
            "p3-low-76": {"maintain": "坚持认为"},
            "p2-medium-258": {"comic": "滑稽的，喜剧的", "character": "剧中角色", "form": "形式，类型"},
        }
        for word in words:
            word["meaning"] = glosses.get(exam_id, {}).get(word["term"], word["meaning"])
        points = pick_question_points(payload)
        if len(points) < 2:
            points.extend(pick_points(analysis)[: 2 - len(points)])
        if len(points) < 2:
            # No supported question rationale: add generic syntax notes without
            # pretending they belong to a specific question.
            for sentence in analysis:
                source = sentence.get("text", "")
                rules = [
                    (
                        r"\b(?:who|which|that)\b",
                        "定语从句",
                        "who、which 或 that 引导的从句补充说明前面的名词；定位时先确认关系词指代对象。",
                    ),
                    (
                        r"\b(?:is|are|was|were|been|be)\s+\w+(?:ed|en)\b",
                        "被动语态",
                        "be 加过去分词构成被动语态，主语承受动作；注意句中是否交代动作执行者。",
                    ),
                    (
                        r"\b(?:although|however|but|yet)\b",
                        "转折关系",
                        "转折词提示前后信息方向改变，需核对转折后的限定内容。",
                    ),
                    (
                        r"\b(?:than|more|less|as\s+\w+\s+as)\b",
                        "比较结构",
                        "比较成分限定程度或数量；确认比较对象与比较范围。",
                    ),
                ]
                for pattern, title, description in rules:
                    if len(points) >= 2:
                        break
                    if title not in {x["title"] for x in points} and re.search(pattern, source, re.I):
                        points.append({"id": None, "title": title, "text": description})
        pairs = reviewed_pairs(payload, passage, reviewed.get(exam_id, []))
        result[exam_id] = {
            "sha256": entry.get("sha256", ""),
            "words": words,
            "pairs": pairs,
            "points": points,
            "sentences": sentences,
        }
        stats["entries"] += 1
        stats["words"] += bool(words)
        stats["pairs"] += bool(pairs)
        stats["points"] += bool(points)
        stats["sentences"] += bool(sentences)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(
        json.dumps(result, ensure_ascii=False, separators=(",", ":")) + "\n", encoding="utf-8"
    )
    print(f"Wrote {len(result)} entries to {args.output}")
    for key in ("words", "pairs", "points", "sentences"):
        print(f"{key}: {stats[key]}/{stats['entries']} entries have content")
    print(f"size: {args.output.stat().st_size:,} bytes; dictionary terms: {len(dictionary):,}")


if __name__ == "__main__":
    main()
