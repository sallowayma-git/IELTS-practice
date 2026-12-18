(function registerReadingData(global) {
  'use strict';
  if (!global.__READING_EXPLANATION_DATA__ || typeof global.__READING_EXPLANATION_DATA__.register !== "function") {
    throw new Error("reading_registry_missing");
  }
  global.__READING_EXPLANATION_DATA__.register("p3-low-240", {
  "schemaVersion": "ReadingExplanationV1",
  "examId": "p3-low-240",
  "meta": {
    "examId": "p3-low-240",
    "title": "How a prehistoric predator took to the skies 翼龙飞行",
    "category": "P3",
    "sourceDoc": "developer/data/reading-explanation-corrections/p3-low-240.json",
    "noteType": "详解",
    "matchedTitle": "How a prehistoric predator took to the skies 翼龙飞行",
    "provenance": {
      "kind": "newly-authored",
      "author": "Codex (OpenAI)",
      "authoredOn": "2026-12-14",
      "sourcePath": "assets/generated/reading-exams/p3-low-240.js",
      "reviewedAgainstCommit": "28d6895e55801d78466b919de39c1a6ab11c40bf",
      "sourceContractSha256": "50f40e994995dfafe1d557c23d6c2afe1c1b6b19f9246022d3271ae7217c1a88",
      "sourceSearch": "The committed December import audit lists this exam under unmatchedExisting. No matching explanation source was recovered from the checked-in assets; the legacy data directory is absent. These explanations are newly authored from the committed exam, not recovered publisher explanations.",
      "reviewMethod": "Codex checked all 14 answers against the committed passage and question wording, including the NO/NOT GIVEN distinction and all four multiple-choice distractor sets. No independent human review is claimed. No answer-key conflict was identified.",
      "paragraphConvention": "Body paragraphs 1-6 exclude the italic introductory blurb and the amphibians glossary note."
    }
  },
  "passageNotes": [],
  "questionExplanations": [
    {
      "sectionTitle": "Questions 27–32",
      "questionRange": {
        "start": 27,
        "end": 32
      },
      "items": [
        {
          "questionId": "q1",
          "questionNumber": 27,
          "text": "第27题\n答案：D（reptiles）\n定位：正文第1段（Pterosaurs existed...），第2句\n原文：They are among the least understood of all the extinct reptiles that once spent their lives in the skies while the dinosaurs dominated the land.\n译文：在那些曾生活于天空的已灭绝爬行动物中，翼龙是人们了解最少的类群之一；当时恐龙则统治着陆地。\n解析：题干的 are classed as 问所属类别。原文直接把翼龙归入 extinct reptiles，因此填 D（reptiles，爬行动物）。dinosaurs 指同期统治陆地的动物；birds 只是后文比较对象；amphibians 是巴西遗址发现的其他动物，均不是此处对翼龙的分类。"
        },
        {
          "questionId": "q2",
          "questionNumber": 28,
          "text": "第28题\n答案：L（hair）\n定位：正文第1段，第3至4句\n原文：Pterosaurs had no feathers, but at least part of their bodies was covered in hair, not unlike bats. Some believe this is an indication they were warm-blooded.\n译文：翼龙没有羽毛，但至少部分身体覆盖着毛发，与蝙蝠有些相似。有些人认为，这是它们属于温血动物的迹象。\n解析：空格后的 evidence of their having had warm blood 对应原文 an indication they were warm-blooded；this 回指身体覆盖毛发这一特征，所以选 L（hair）。原文明确说没有 feathers，不能把羽毛当作证据，也不能将该句理解为所有研究者已确认翼龙是温血动物。"
        },
        {
          "questionId": "q3",
          "questionNumber": 29,
          "text": "第29题\n答案：F（hind legs）\n定位：正文第1段，末句\n原文：Researchers also debate whether pterosaurs travelled on the ground by walking on their hind legs, like birds, or by using all fours, relying on their three-toed front feet as well as their four-toed rear feet.\n译文：研究者也在争论：翼龙在地面上是像鸟一样用后腿行走，还是四肢并用，同时依靠三趾的前足和四趾的后足移动。\n解析：摘要保留了两种地面移动理论：using all their feet 对应 using all fours，另一种就是只用 hind legs，选 F。front feet 只是四肢行走方案的一部分，原文没有提出只用前足行走这一理论。"
        },
        {
          "questionId": "q4",
          "questionNumber": 30,
          "text": "第30题\n答案：J（weight）\n定位：正文第2段（Pterosaurs were vertebrates...），第2句\n原文：How, they wondered, did such a heavy creature ever manage to take off?\n译文：他们疑惑的是：如此沉重的动物究竟怎样才能起飞？\n解析：题干 despite its immense 后需要名词，原文 heavy 与 immense weight 构成词性转换和同义表达。科学家困惑的是翼龙体重很大却仍能起飞，因此选 J（weight）。flexibility 是后文讨论翅膀特性时出现的信息，不是本空所说的起飞障碍。"
        },
        {
          "questionId": "q5",
          "questionNumber": 31,
          "text": "第31题\n答案：I（strength）\n定位：正文第2段，第3句\n原文：How could a wing that appears to have been supported by fine, hollow bones have carried one into the sky?\n译文：看起来由纤细、中空的骨骼支撑的翅膀，怎么能够把这样一只动物带上天空？\n解析：本空承接上一题的体重问题，问翼骨缺少哪种支撑能力。fine, hollow bones 描述骨骼纤细且中空，作者据此提出承重疑问，对应 did not have great strength，选 I。这里是摘要对文中疑问的概括，并非断言所有中空骨骼在生物学上都很脆弱；flexibility 也不等于承重所需的强度。"
        },
        {
          "questionId": "q6",
          "questionNumber": 32,
          "text": "第32题\n答案：B（fish）\n定位：正文第2段，介绍巴西出土的 anhanguera 的句子\n原文：The anhanguera - a fish-eating subspecies of pterosaur that ruled the skies in the Cretaceous period - was among them.\n译文：其中包括古魔翼龙（anhanguera），这是白垩纪时期统治天空的一种以鱼为食的翼龙亚种。\n解析：题干 mainly survived on 问食物来源，对应复合形容词 fish-eating，因此选 B（fish）。遗址也发现了两栖动物和其他爬行动物的化石，但这些发现并不能说明它们就是古魔翼龙的主要食物。"
        }
      ]
    },
    {
      "sectionTitle": "Questions 33–36",
      "questionRange": {
        "start": 33,
        "end": 36
      },
      "items": [
        {
          "questionId": "q7",
          "questionNumber": 33,
          "text": "第33题\n答案：YES\n定位：正文第2段，Wilkinson 重建骨架之后的化石保存状况说明\n原文：The probability of finding three-dimensional pterosaur fossils anywhere is slim.\n译文：在任何地方找到立体翼龙化石的可能性都很小。\n原文：Their bones are usually crushed to dust.\n译文：它们的骨骼通常已经被压碎成粉末。\n解析：题干 rare to find 对应 probability ... is slim。立体化石能较清楚地保留骨架结构，而通常骨骼已被压碎，因此能清楚显示骨架的化石很罕见。巴西这次保存完好的发现是难得的例外，不与“罕见”矛盾，判断为 YES。"
        },
        {
          "questionId": "q8",
          "questionNumber": 34,
          "text": "第34题\n答案：NO\n定位：正文第2段，末尾关于建造并试飞模型的引语\n原文：I've always been interested in how they managed to launch themselves, so I thought the real test would be to actually build one and fly it.\n译文：我一直对它们究竟如何起飞感兴趣，因此我认为，真正的检验办法是实际造出一个模型，让它飞起来。\n解析：题干把建模目的说成证明翼龙能长距离飞行；原文却用 so 明确把建模试飞与研究如何起飞相联系。launch themselves 是离地起飞，不是飞行距离。题干替换了原文明示的研究目的，所以判断为 NO，而不是因为没有给出距离数值就选 NOT GIVEN。"
        },
        {
          "questionId": "q9",
          "questionNumber": 35,
          "text": "第35题\n答案：YES\n定位：正文第4段（It emerged that the anhanguera...），风洞试验结果及末尾引语\n原文：models of pterosaurs with forward-facing pteroids were not only adept at gliding, but were agile flyers in spite of their size.\n译文：具有向前指向的翼骨的翼龙模型不仅擅长滑翔，而且尽管体型庞大，飞行仍然灵活。\n原文：This high-lift capability would have significantly reduced the minimum flight speed, allowing even the largest forms to take off without difficulty,\n译文：这种高升力能力会大幅降低最低飞行速度，使体型最大的种类也能轻松起飞。\n原文：It would have enabled them to glide very slowly and may have been instrumental in the evolution of large size by the pterosaurs.\n译文：这会使它们能够以很慢的速度滑翔，并且可能对翼龙演化出巨大体型起到了重要作用。\n解析：题干强调 It is possible，与原文 may have been 相吻合。向前的 pteroid 形成更大的前翼，带来高升力，作者认为这可能促成翼龙体型的大型化，包括题干所概括的巨大翼部尺度。因此该可能性得到支持，选 YES；不能把原文的推测改读为已经证实的唯一成因。"
        },
        {
          "questionId": "q10",
          "questionNumber": 36,
          "text": "第36题\n答案：NOT GIVEN\n定位：正文第5段（Resting in the grass...），头部造成稳定性问题的引语\n原文：the model is stabilised by its head, which means it can start spinning around.\n译文：模型依靠头部来保持稳定，这意味着它可能开始打转。\n原文：We've had to take it flying without the head so far.\n译文：到目前为止，我们只能让它在不装头部的情况下试飞。\n解析：原文说装上头部会带来打转问题，目前只能拆掉头部试飞；但没有说明做过多少个头部复制品，也没有记载多个复制品制作失败。模型试飞遇到问题不能推出“已制作过数个失败的头部复制品”，同时文中也没有否认做过多个，所以选 NOT GIVEN，而不是 NO。"
        }
      ]
    },
    {
      "sectionTitle": "Questions 37–40",
      "questionRange": {
        "start": 37,
        "end": 40
      },
      "items": [
        {
          "questionId": "q11",
          "questionNumber": 37,
          "text": "第37题\n答案：D\n定位：正文第3段（Wilkinson hasn't been alone...），小型翼龙起飞方式与末尾的核心问题\n原文：Smaller subspecies flapped their wings during takeoff. That may have explained the creatures' flexibility, but it did not answer the most pressing question: how did such heavy animals manage to launch themselves into the sky?\n译文：较小的亚种在起飞时拍动翅膀。这或许能解释这些动物的灵活性，却没有回答最迫切的问题：这么沉重的动物究竟如何飞上天空？\n解析：本段的核心困难是大型翼龙如何起飞：已知小型亚种会振翅，却不能据此解释庞大个体的离地方式。D 最贴近这一问题，应按本段语境理解为普通起飞方式不足以解释大型翼龙，而不是翼龙完全不能飞。A 的“早期两栖动物结构更复杂”没有依据；B 的“在地面容易损坏”未被提出，原文反而说纤维防止翼膜撕裂；C 把翼的构造差异变成飞行适应性优劣比较，文中没有这种评价。"
        },
        {
          "questionId": "q12",
          "questionNumber": 38,
          "text": "第38题\n答案：A\n定位：正文第4段，关于 pteroid 朝向的新旧观点\n原文：It had previously been thought the pteroid pointed towards the shoulder of the creature and supported a soft forewing in front of the arm.\n译文：人们以前认为，翼骨指向动物的肩部，支撑着臂部前方柔软的前翼。\n原文：However, to the surprise of many scientists, fossils from the Araripe basin showed the pteroid possibly faced the opposite way, creating a much greater forewing that would have caught the air, working in the same way as the flaps on the wings of an aeroplane.\n译文：然而，令许多科学家惊讶的是，阿拉里佩盆地的化石显示，翼骨可能朝向相反方向，从而形成更大的前翼来承接气流，其作用类似飞机机翼上的襟翼。\n解析：新发现的重点是骨骼朝向与过去预想相反，所以 A 的 unexpected position 正确。B 中的 only 没有原文依据；C 的 rather than fly 与后文“既善于滑翔又能灵活飞行”相矛盾；D 说提高飞行速度，而文中强调高升力降低最低飞行速度、允许慢速滑翔，并未声称提高最大速度。"
        },
        {
          "questionId": "q13",
          "questionNumber": 39,
          "text": "第39题\n答案：B\n定位：正文第5段，模型试飞表现与 Wilkinson 说明的主要机械问题\n原文：In flight, the flexible membrane, while much stiffer than the real thing, allows for a smooth takeoff and landing.\n译文：飞行中，虽然这层柔性翼膜比真实翼膜硬得多，却仍能让模型平稳起飞和降落。\n原文：the model is stabilised by its head, which means it can start spinning around. That's the most problematic bit as far as we're concerned,\n译文：模型依靠头部保持稳定，这会使它可能开始打转。对我们来说，这是最棘手的问题。\n原文：We've had to take it flying without the head so far.\n译文：到目前为止，我们只能让模型在不装头部的情况下试飞。\n解析：最主要的问题由 most problematic 明确标出：头部造成旋转和稳定性失控，因此 B 正确。A 与模型已经能起飞、降落的事实冲突；C 虽抓住了翼膜较硬这一细节，但原文说翼膜仍能支持平稳起降，并未将其认定为主要问题；D 把风吹翼膜的场景描写推成测试结果受干扰，缺少依据。"
        },
        {
          "questionId": "q14",
          "questionNumber": 40,
          "text": "第40题\n答案：C\n定位：正文第6段（So what's next for the zoologist...），建模计划及最后两句\n原文：We're desperate to build really big pterosaurs - creatures with even greater wingspans, weighing a quarter of a ton.\n译文：我们非常想建造真正巨大的翼龙模型——翼展更大、重达四分之一吨的家伙。\n原文：it's more likely we'll start off with one of the smaller, flapping pterosaurs.\n译文：不过，我们更有可能先从某种体型较小、会拍动翅膀的翼龙模型开始。\n原文：This is certainly more reassuring. Let's hope he is content to leave it at that.\n译文：这当然更令人放心。希望他愿意就此止步。\n解析：leave it at that 表示“做到这里就停下”。作者先担心巨大模型对附近机场的影响，听到先做较小翼龙的计划才放心，希望 Wilkinson 的建模愿望止于这个规模。it 指向前文谈论的造模型这件事及其愿望，因此选 C。A 的试验信息、B 的成就感、D 的模型类型比较，都不是作者希望他停止继续扩展的事情。"
        }
      ]
    }
  ]
}
);
})(typeof window !== "undefined" ? window : globalThis);
