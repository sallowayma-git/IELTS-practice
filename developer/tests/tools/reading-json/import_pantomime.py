from pathlib import Path
import json
import re
import html
import sys
import fitz

# Emit both registration wrappers from the verified local PDF.
if len(sys.argv) != 3:
    raise SystemExit("usage: import_pantomime.py INPUT.pdf OUTPUT_DIRECTORY")
pdf = fitz.open(sys.argv[1])
output = Path(sys.argv[2])
output.mkdir(parents=True, exist_ok=True)
raw = "\n".join(pdf[i].get_text() for i in (1, 2))
raw = re.sub(r"(?<=\w)-\s*\n\s*(?=\w)", "", raw)
raw = re.sub(r"\s+", " ", raw).strip()
parts = re.split(r"\s+([A-G])\s+(?=[A-Z])", raw)
assert parts[0] == "Pantomime" and parts[1::2] == list("ABCDEFG"), "unexpected PDF passage layout"
passage = "<h2>READING PASSAGE 2</h2><h3>Pantomime</h3>" + "".join(
    "<p><strong>" + letter + "</strong> " + html.escape(body.strip()) + "</p>"
    for letter, body in zip(parts[1::2], parts[2::2])
)
headings = [
    "A character who provoked sympathy and amusement",
    "Outdoor performances with a standard set of characters",
    "Pantomime as a means of focusing on political issues",
    "Discovering pantomime at a young age",
    "A way of dealing with a negative attitude toward pantomime",
    "An explanation of how a pantomime character appeals to modern audiences",
    "Debate about the origins of pantomime",
    "A successful merging of artistic sources",
]
romans = ["i", "ii", "iii", "iv", "v", "vi", "vii", "viii"]
options = "".join(
    '<option value="' + v + '">' + v + ". " + html.escape(title) + "</option>"
    for v, title in zip(romans, headings)
)
body1 = (
    '<div class="group"><h4>Questions 14–20</h4><p>Reading Passage 2 has seven paragraphs, A–G. Choose the correct heading for each paragraph from the list of headings below. Write the correct number, i–viii, in boxes 14–20.</p>'
    + "".join(
        "<p>Paragraph "
        + c
        + " <strong>"
        + str(i + 14)
        + '</strong> <select name="q'
        + str(i + 1)
        + '"><option value=""></option>'
        + options
        + "</select></p>"
        for i, c in enumerate("ABCDEFG")
    )
    + '<div class="options-pool">'
    + "".join("<p>" + v + ". " + html.escape(t) + "</p>" for v, t in zip(romans, headings))
    + "</div></div>"
)
stems = [
    "Commedia dell’arte actors used _____ to disguise their real identities.",
    "Harlequinades combined elements of a 16th-century art form with a _____ written many centuries earlier.",
    "In early 19th-century pantomimes, _____ were often victims of the Clown’s activities.",
]
body2 = (
    '<div class="group"><h4>Questions 21–23</h4><p>Complete the sentences below. Choose ONE WORD ONLY from the passage for each answer.</p>'
    + "".join(
        "<p><strong>"
        + str(i + 21)
        + "</strong> "
        + html.escape(stem).replace("_____", '<input type="text" name="q' + str(i + 8) + '">')
        + "</p>"
        for i, stem in enumerate(stems)
    )
    + "</div>"
)
people = ["John Rich", "David Garrick", "Joseph Grimaldi", "Dan Leno"]
qs = [
    "His performances focused on the situation of the less wealthy sections of society.",
    "He introduced elements of the supernatural to the pantomime genre.",
    "His pantomime character was never seen to be punished for his on-stage crimes.",
]
opts = "".join(
    '<option value="' + c + '">' + c + ". " + name + "</option>" for c, name in zip("ABCD", people)
)
body3 = (
    '<div class="group"><h4>Questions 24–26</h4><p>Match each statement with the correct person, A, B, C or D.</p>'
    + "".join(
        "<p>"
        + html.escape(q)
        + " <strong>"
        + str(i + 24)
        + '</strong> <select name="q'
        + str(i + 11)
        + '"><option value=""></option>'
        + opts
        + "</select></p>"
        for i, q in enumerate(qs)
    )
    + '<div class="options-pool">'
    + "".join("<p>" + c + ". " + name + "</p>" for c, name in zip("ABCD", people))
    + "</div></div>"
)
id = "p2-medium-258"
answers = ["iv", "ii", "viii", "v", "iii", "i", "vi", "masks", "poem", "policemen", "D", "A", "C"]
explanations = [
    "A段：许多英国儿童在圣诞节随家人第一次看哑剧，由此接触剧场。",
    "B段：即兴表演在街道和集市举行，并有固定类型的人物。",
    "C段：harlequinade 将奥维德的诗与意大利即兴喜剧结合。",
    "D段：Garrick 将表演限定于圣诞季，以改变哑剧受到批评的文化形象。",
    "E段：小丑的表演讽刺统治阶层，并以喜剧形式反抗压制性的政府。",
    "F段：Dame 的舞台感染力来自同情与笑声的结合。",
    "G段：Dame 与观众互动，并体现家庭、邻里和社会的联系。",
    "B段：演员利用面具避免被认出。",
    "C段：表演融合了奥维德公元一世纪的拉丁长诗。",
    "E段：小丑追逐并关押警察。",
    "F段：Dan Leno 塑造了面对贫困的工人阶级女性。",
    "C段：John Rich 创作的早期哑剧用魔杖、变形和飞行器展现奇幻场景。",
    "E段：Joseph Grimaldi 的小丑从未被抓住或送进监狱。",
]
meta = {"title": "Pantomime 英式圣诞童话剧", "category": "P2", "frequency": "medium"}
groups = [
    {
        "groupId": "group-1",
        "kind": "matching",
        "questionIds": ["q" + str(i) for i in range(1, 8)],
        "bodyHtml": body1,
        "allowOptionReuse": False,
    },
    {
        "groupId": "group-2",
        "kind": "sentence_completion",
        "questionIds": ["q" + str(i) for i in range(8, 11)],
        "bodyHtml": body2,
        "allowOptionReuse": False,
    },
    {
        "groupId": "group-3",
        "kind": "matching",
        "questionIds": ["q" + str(i) for i in range(11, 14)],
        "bodyHtml": body3,
        "allowOptionReuse": True,
    },
]
dataset = {
    "schemaVersion": "ReadingExamSourceV1",
    "examId": id,
    "meta": meta,
    "passage": {"blocks": [{"blockId": "passage-main", "kind": "html", "html": passage}]},
    "questionGroups": groups,
    "answerKey": {"q" + str(i + 1): v for i, v in enumerate(answers)},
    "questionOrder": ["q" + str(i) for i in range(1, 14)],
    "questionDisplayMap": {"q" + str(i): str(i + 13) for i in range(1, 14)},
    "sourceRefs": {"sourcePdf": Path(sys.argv[1]).name},
    "audit": {
        "matchStatus": "pdf-manual-verified",
        "notes": "Question text and answer table checked against the local PDF; Chinese explanations written from the passage.",
    },
}
review = {
    "schemaVersion": "ReadingExplanationV1",
    "examId": id,
    "meta": {"examId": id, **meta},
    "passageNotes": [],
    "questionExplanations": [
        {
            "mode": "per_question",
            "sectionTitle": "Questions 14–26",
            "questionRange": {"start": 14, "end": 26},
            "items": [
                {"questionId": "q" + str(i + 1), "questionNumber": i + 14, "text": explanation}
                for i, explanation in enumerate(explanations)
            ],
        }
    ],
}


def wrap(name, data):
    return (
        "(function (global) {\n  global."
        + name
        + ".register("
        + json.dumps(id)
        + ", "
        + json.dumps(data, ensure_ascii=False, indent=2)
        + '\n);\n})(typeof window !== "undefined" ? window : globalThis);\n'
    )


(output / (id + ".js")).write_text(wrap("__READING_EXAM_DATA__", dataset), encoding="utf-8")
(output / (id + "-explanation.js")).write_text(wrap("__READING_EXPLANATION_DATA__", review), encoding="utf-8")
