(function registerReadingExplanationData(global) {
  'use strict';
  if (!global.__READING_EXPLANATION_DATA__ || typeof global.__READING_EXPLANATION_DATA__.register !== "function") {
    throw new Error("reading_explanation_registry_missing");
  }
  global.__READING_EXPLANATION_DATA__.register("p1-medium-20", {
  "schemaVersion": "ReadingExplanationV1",
  "examId": "p1-medium-20",
  "meta": {
    "examId": "p1-medium-20",
    "title": "The Development of Plastics 塑料的发展史",
    "category": "P1",
    "sourceDoc": "116. P1 - The Development of Plastics 塑料的发展史.pdf",
    "noteType": "翻译+解析",
    "matchedTitle": "The Development of Plastics 塑料的发展史",
    "passageReleaseSource": {
      "packageId": "package.b001.plastics.p1.v2.wave1",
      "contentVersion": "1.0.0-b001.wave1.t76r1.instructions-20261007-r1.63ee9ad3d0a1e55d712bef7d9f6c376768c32059c44a957c182a2246fe9bee22.official-instructions-20261007-r2.25582f4b2bf90464de132bb6a5ca3e86a3db86413e66760d3c77f9dd06b197bb",
      "partId": "part.b001.plastics.p1",
      "sourcePackageSha256": "def1cb8762073152b3852b342f7497bc8abdea79d3a1753285f43f9604b3bcd0"
    }
  },
  "passageNotes": [
    {
      "label": "Paragraph 1",
      "text": "新版 PDF 直接说第一批塑料是作为天然橡胶替代品开发的。橡胶本身是聚合物，许多小单元反复连接成大分子；同一种聚合原则也是化学工业制造大量塑料的基础。"
    },
    {
      "label": "Paragraph 2",
      "text": "第一种塑料源自美国一场替代象牙台球材料的竞赛。John Wesley Hyatt 用 celluloid 获胜。新版 PDF 说 celluloid 来自植物纤维素、樟脑和乙醇溶液，随后用于刀柄、可拆领口和袖口等日用品；最著名产品是 photographic film。"
    },
    {
      "label": "Paragraph 3",
      "text": "Celluloid 可被反复加热软化并重塑，是 thermoplastic。1907 年，Leo Baekeland 在美国发明 Bakelite；它属于 thermosets，可热铸模，但定型后不能再被热软化。新版 PDF 强调 Bakelite 是良好绝缘体，耐水耐酸，用于 electrical switches 和各种家用品。"
    },
    {
      "label": "Paragraph 4",
      "text": "随着塑料种类增加，英国化学家在 1930 年代发现乙烯可聚合成 polythene；1950 年代出现 polypropylene，两者都用于瓶子、管道和塑料袋。改变化学起始材料得到 rigid PVC，它是 fireproof，适合排水沟槽；soft PVC 可用于 waterproof clothing；Teflon/PTFE 摩擦很小，适合不粘锅。"
    },
    {
      "label": "Paragraph 5",
      "text": "Polystyrene 在 1930 年代于德国开发，是硬质、透明、像玻璃的材料，用于 food containers 和 toys。Expanded polystyrene 是 rigid，用于包装和保温。Polyurethane 同样在德国开发，通常制成 foam，用于 insulating materials。新版 PDF 随后介绍 nylon：Wallace Carothers 在杜邦工作，尼龙先用于二战降落伞，战后取代丝袜中的丝。"
    },
    {
      "label": "Paragraph 6",
      "text": "塑料有巨大用途，但最大缺点来自它的 indestructibility。全球海滩都有难以破坏的塑料瓶。回收也不容易，因为同一物品里常有不同种类塑料，处理方式不同。加入 starch 可让塑料被细菌攻击后分解；加入会在阳光中衰变的材料时，瓶子必须避光储存，避免使用前解体。"
    }
  ],
  "questionExplanations": [
    {
      "sectionTitle": "Questions 1–7",
      "questionRange": {
        "start": 1,
        "end": 7
      },
      "items": [
        {
          "questionId": "q1",
          "questionNumber": 1,
          "text": "第1题\n答案：photographic film\n对应内容：photographic film\n定位：第2段，末句\n原文：But perhaps the best-known celluloid product was photographic film, without which the film industry could never have taken off at the end of the 19th century.\n译文：不过，赛璐珞最著名的产品或许是摄影胶片；没有它，电影业就不可能在19世纪末兴起。\n解析：题干把空格放在 Celluloid 的“Common uses”栏。原文直接说其最著名的产品是 photographic film，因此标准答案为 photographic film。题干已明确用途语境时，省略修饰语 photographic 后的 film 仍语法完整并指向同一对象。"
        },
        {
          "questionId": "q2",
          "questionNumber": 2,
          "text": "第2题\n答案：Bakelite\n对应内容：Bakelite\n定位：第3段，第3句\n原文：Baekeland called it Bakelite, and it was the first of the thermosets—plastics that can be cast and moulded while hot, but cannot be softened by heat and reshaped once they have set.\n译文：贝克兰将其命名为胶木；它是第一种热固性塑料，这类塑料可在受热时浇铸成型，但定型后不能再次受热软化并重塑。\n解析：表格给出的年份、国家及“定型后不能再次受热软化”等性质都对应第3段。原文明示 Baekeland called it Bakelite，所以应填专有名称 Bakelite。"
        },
        {
          "questionId": "q3",
          "questionNumber": 3,
          "text": "第3题\n答案：electrical switches\n对应内容：electrical switches\n定位：第3段，末句\n原文：With these properties it was soon being used in the manufacture of electrical switches as well as a variety of domestic items.\n译文：凭借这些性质，它很快被用于制造电气开关以及各种家居用品。\n解析：空格位于 Bakelite 的“Common uses”栏。原文把 electrical switches 与 domestic items 并列为用途；表格已经给出 household objects，因此空格对应 electrical switches。题干已明确用途语境时，省略修饰语 electrical 后的 switches 仍语法完整并指向同一对象。"
        },
        {
          "questionId": "q4",
          "questionNumber": 4,
          "text": "第4题\n答案：Britain\n对应内容：Britain\n定位：第4段，第3句\n原文：In the 1930s, chemists in Britain discovered that the gas ethylene would polymerize under heat and pressure to form a thermoplastic they called polythene.\n译文：20世纪30年代，英国的化学家发现乙烯气体在加热加压下会聚合，形成一种被他们称为聚乙烯的热塑性塑料。\n解析：表格询问 Polythene 的起源国家。第4段明确写到“chemists in Britain”发现乙烯可聚合成 polythene，因此答案是 Britain。"
        },
        {
          "questionId": "q5",
          "questionNumber": 5,
          "text": "第5题\n答案：fireproof\n对应内容：fireproof\n定位：第4段，第6句\n原文：A small change in the starting material—replacing a hydrogen atom in ethylene with a chlorine atom—produced rigid PVC (polyvinyl chloride), a fireproof plastic suitable for drains and gutters.\n译文：只需稍微改变原料——用一个氯原子替代乙烯中的一个氢原子——就能制成硬质PVC（聚氯乙烯），这是一种适用于排水管和檐沟的防火塑料。\n解析：题干结构是“Rigid PVC is ________”，原文把 rigid PVC 描述为“a fireproof plastic”。最直接、语法最自然的答案是 fireproof；若保留原文中的冠词或中心名词，也可写 a fireproof plastic 或 fireproof plastic，这些形式均保留了题目所问的 fireproof 性质并符合三词上限。"
        },
        {
          "questionId": "q6",
          "questionNumber": 6,
          "text": "第6题\n答案：glass\n对应内容：glass\n定位：第5段，第1句\n原文：Polystyrene, a hard, clear material like glass, was developed during the 1930s in Germany, and its applications included food containers and toys.\n译文：聚苯乙烯是一种像玻璃一样坚硬、透明的材料，于20世纪30年代在德国研制出来，用途包括食品容器和玩具。\n解析：题干中的 resembles 与原文的 like 对应；原文说 Polystyrene 是“a hard, clear material like glass”，所以比较对象是 glass。"
        },
        {
          "questionId": "q7",
          "questionNumber": 7,
          "text": "第7题\n答案：foam\n对应内容：foam\n定位：第5段，末句\n原文：Polyurethane, developed in the same country, was commonly produced as a foam, which was very useful in the production of insulating materials.\n译文：同样在德国研制出的聚氨酯通常被制成泡沫，这对生产隔热材料很有用。\n解析：表格已经给出“usually manufactured as a”，原文对应“was commonly produced as a foam”。空格只需填中心词 foam；若再写 a foam 会与题干已有的 a 重复。"
        }
      ],
      "text": "第1题\n答案：photographic film\n对应内容：photographic film\n定位：第2段，末句\n原文：But perhaps the best-known celluloid product was photographic film, without which the film industry could never have taken off at the end of the 19th century.\n译文：不过，赛璐珞最著名的产品或许是摄影胶片；没有它，电影业就不可能在19世纪末兴起。\n解析：题干把空格放在 Celluloid 的“Common uses”栏。原文直接说其最著名的产品是 photographic film，因此标准答案为 photographic film。题干已明确用途语境时，省略修饰语 photographic 后的 film 仍语法完整并指向同一对象。\n\n第2题\n答案：Bakelite\n对应内容：Bakelite\n定位：第3段，第3句\n原文：Baekeland called it Bakelite, and it was the first of the thermosets—plastics that can be cast and moulded while hot, but cannot be softened by heat and reshaped once they have set.\n译文：贝克兰将其命名为胶木；它是第一种热固性塑料，这类塑料可在受热时浇铸成型，但定型后不能再次受热软化并重塑。\n解析：表格给出的年份、国家及“定型后不能再次受热软化”等性质都对应第3段。原文明示 Baekeland called it Bakelite，所以应填专有名称 Bakelite。\n\n第3题\n答案：electrical switches\n对应内容：electrical switches\n定位：第3段，末句\n原文：With these properties it was soon being used in the manufacture of electrical switches as well as a variety of domestic items.\n译文：凭借这些性质，它很快被用于制造电气开关以及各种家居用品。\n解析：空格位于 Bakelite 的“Common uses”栏。原文把 electrical switches 与 domestic items 并列为用途；表格已经给出 household objects，因此空格对应 electrical switches。题干已明确用途语境时，省略修饰语 electrical 后的 switches 仍语法完整并指向同一对象。\n\n第4题\n答案：Britain\n对应内容：Britain\n定位：第4段，第3句\n原文：In the 1930s, chemists in Britain discovered that the gas ethylene would polymerize under heat and pressure to form a thermoplastic they called polythene.\n译文：20世纪30年代，英国的化学家发现乙烯气体在加热加压下会聚合，形成一种被他们称为聚乙烯的热塑性塑料。\n解析：表格询问 Polythene 的起源国家。第4段明确写到“chemists in Britain”发现乙烯可聚合成 polythene，因此答案是 Britain。\n\n第5题\n答案：fireproof\n对应内容：fireproof\n定位：第4段，第6句\n原文：A small change in the starting material—replacing a hydrogen atom in ethylene with a chlorine atom—produced rigid PVC (polyvinyl chloride), a fireproof plastic suitable for drains and gutters.\n译文：只需稍微改变原料——用一个氯原子替代乙烯中的一个氢原子——就能制成硬质PVC（聚氯乙烯），这是一种适用于排水管和檐沟的防火塑料。\n解析：题干结构是“Rigid PVC is ________”，原文把 rigid PVC 描述为“a fireproof plastic”。最直接、语法最自然的答案是 fireproof；若保留原文中的冠词或中心名词，也可写 a fireproof plastic 或 fireproof plastic，这些形式均保留了题目所问的 fireproof 性质并符合三词上限。\n\n第6题\n答案：glass\n对应内容：glass\n定位：第5段，第1句\n原文：Polystyrene, a hard, clear material like glass, was developed during the 1930s in Germany, and its applications included food containers and toys.\n译文：聚苯乙烯是一种像玻璃一样坚硬、透明的材料，于20世纪30年代在德国研制出来，用途包括食品容器和玩具。\n解析：题干中的 resembles 与原文的 like 对应；原文说 Polystyrene 是“a hard, clear material like glass”，所以比较对象是 glass。\n\n第7题\n答案：foam\n对应内容：foam\n定位：第5段，末句\n原文：Polyurethane, developed in the same country, was commonly produced as a foam, which was very useful in the production of insulating materials.\n译文：同样在德国研制出的聚氨酯通常被制成泡沫，这对生产隔热材料很有用。\n解析：表格已经给出“usually manufactured as a”，原文对应“was commonly produced as a foam”。空格只需填中心词 foam；若再写 a foam 会与题干已有的 a 重复。"
    },
    {
      "sectionTitle": "Questions 8–13",
      "questionRange": {
        "start": 8,
        "end": 13
      },
      "items": [
        {
          "questionNumber": 8,
          "text": "题目：The chemical structure of rubber is very different from that of plastics.\n题目翻译：橡胶的化学结构与塑料非常不同。\n答案：FALSE\n解析：PDF 第一段说 rubber is a polymer，并说同一种 polymerization 原理是制造大量塑料的基础。因此“very different”与原文相反。",
          "questionId": "q8"
        },
        {
          "questionNumber": 9,
          "text": "题目：John Wesley Hyatt was an industrial chemist.\n题目翻译：John Wesley Hyatt 是一名工业化学家。\n答案：NOT GIVEN\n解析：PDF 只说明 John Wesley Hyatt 赢得竞赛并使用 celluloid，没有说明他是否是 industrial chemist。",
          "questionId": "q9"
        },
        {
          "questionNumber": 10,
          "text": "题目：Celluloid and Bakelite react in the same way to heat.\n题目翻译：Celluloid 和 Bakelite 对热的反应方式相同。\n答案：FALSE\n解析：PDF 第三段说 Celluloid 可反复受热软化和重塑；Bakelite 定型后不能被热软化。两者对热反应不同。",
          "questionId": "q10"
        },
        {
          "questionNumber": 11,
          "text": "题目：If an object is made of several plastics, these prove hard to break down and reuse.\n题目翻译：如果一个物品由多种塑料制成，它们会很难分解和再利用。\n答案：TRUE\n解析：PDF 最后一段说塑料不容易回收，因为同一物品里常有不同类型塑料，且需要不同处理方式。这与题干含义一致。",
          "questionId": "q11"
        },
        {
          "questionNumber": 12,
          "text": "题目：Adding starch to plastic makes it more durable.\n题目翻译：向塑料中加入淀粉会让它更耐用。\n答案：FALSE\n解析：PDF 说加入 starch 会让塑料被细菌攻击并 fall apart，目的是更易降解，不是更耐用。",
          "questionId": "q12"
        },
        {
          "questionNumber": 13,
          "text": "题目：Containers which are designed to decompose need particular storage conditions.\n题目翻译：设计为可分解的容器需要特殊储存条件。\n答案：TRUE\n解析：PDF 最后一句说这类瓶子必须 stored in the dark，避免使用前 disintegrate。",
          "questionId": "q13"
        }
      ],
      "text": "题目：The chemical structure of rubber is very different from that of plastics.\n题目翻译：橡胶的化学结构与塑料非常不同。\n答案：FALSE\n解析：PDF 第一段说 rubber is a polymer，并说同一种 polymerization 原理是制造大量塑料的基础。因此“very different”与原文相反。\n\n题目：John Wesley Hyatt was an industrial chemist.\n题目翻译：John Wesley Hyatt 是一名工业化学家。\n答案：NOT GIVEN\n解析：PDF 只说明 John Wesley Hyatt 赢得竞赛并使用 celluloid，没有说明他是否是 industrial chemist。\n\n题目：Celluloid and Bakelite react in the same way to heat.\n题目翻译：Celluloid 和 Bakelite 对热的反应方式相同。\n答案：FALSE\n解析：PDF 第三段说 Celluloid 可反复受热软化和重塑；Bakelite 定型后不能被热软化。两者对热反应不同。\n\n题目：If an object is made of several plastics, these prove hard to break down and reuse.\n题目翻译：如果一个物品由多种塑料制成，它们会很难分解和再利用。\n答案：TRUE\n解析：PDF 最后一段说塑料不容易回收，因为同一物品里常有不同类型塑料，且需要不同处理方式。这与题干含义一致。\n\n题目：Adding starch to plastic makes it more durable.\n题目翻译：向塑料中加入淀粉会让它更耐用。\n答案：FALSE\n解析：PDF 说加入 starch 会让塑料被细菌攻击并 fall apart，目的是更易降解，不是更耐用。\n\n题目：Containers which are designed to decompose need particular storage conditions.\n题目翻译：设计为可分解的容器需要特殊储存条件。\n答案：TRUE\n解析：PDF 最后一句说这类瓶子必须 stored in the dark，避免使用前 disintegrate。"
    }
  ]
});
})(typeof window !== "undefined" ? window : globalThis);
