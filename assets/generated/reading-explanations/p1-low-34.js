(function registerReadingExplanationData(global) {
  'use strict';
  if (!global.__READING_EXPLANATION_DATA__ || typeof global.__READING_EXPLANATION_DATA__.register !== "function") {
    throw new Error("reading_explanation_registry_missing");
  }
  global.__READING_EXPLANATION_DATA__.register("p1-low-34", {
  "schemaVersion": "ReadingExplanationV1",
  "examId": "p1-low-34",
  "meta": {
    "examId": "p1-low-34",
    "title": "The Slow Food Organization 慢食运动组织",
    "category": "P1",
    "sourceDoc": "129. P1 - The Slow Food Organization 慢食运动组织.pdf",
    "noteType": "翻译+解析",
    "matchedTitle": "The Slow Food Organization 慢食运动组织",
    "passageReleaseSource": {
      "packageId": "package.b003.p1-040.slow-food-organization.v2.wave1",
      "contentVersion": "1.0.0-b003.wave1.t76r1.instructions-20261007-r1.267fb562f2a6bedd345dfb2bb590571777d6a1791e7380a31fb58d285160e671.official-instructions-20261007-r2.3b4ba33528952004ac32c7f8fd2374cc5d0984f0f023798d038bb75f110726f6",
      "partId": "part.b003.p1-040",
      "sourcePackageSha256": "25e72bd9e61ee00cc1e0688754385ce80716d687202dc8ca7a6894fe23260cd8"
    }
  },
  "passageNotes": [
    {
      "label": "Paragraph 1",
      "text": "慢食运动由意大利记者 Carlo Petrini 发起，起因是他反感罗马西班牙广场出现快餐店。他主张恢复“慢生产、慢烹饪、慢享用”的饮食价值，强调本地食材、传统做法和与亲友从容共餐。慢食与快餐理念对立，但已发展为覆盖 45 国的国际组织，并推出出版、双年展、味觉方舟（Ark of Taste）与“良性全球化”理念。"
    },
    {
      "label": "Paragraph 2",
      "text": "Ark of Taste 收录并保护濒危的食用动植物物种，以对抗全球快餐化造成的同质化。文中用 Iroquois 白玉米和 Narragansett 火鸡举例，强调“驯化物种”生物多样性同样关键。若现代杂交品种抗病失败，育种者往往要回到传统品种寻找抗病基因；一旦传统品种消失，关键基因也会不可逆丢失。"
    },
    {
      "label": "Paragraph 3",
      "text": "慢食比一般植物保种运动更进一步：它保护的不只是遗传信息，还包括与食物绑定的社会实践与生活方式。文章指出，一个品种消失，常连带一种地方性的生活模式消失。以 Iroquois 白玉米为例，慢食通过拓展市场，既增加原住民收入，也维持了该玉米在烹饪与宗教中的长期文化用途。"
    },
    {
      "label": "Paragraph 4",
      "text": "慢食反对把稀有物种仅放在动物园或植物园中“静态保存”，而主张在有鉴赏力消费者的餐桌上实现“活态保存”。其“良性全球化”并非标准化扩张，而是为地方特色产品寻找全球市场，使地方生产者持续生产文化身份型食物。与快餐相比，慢食具有口味独特、供给有限、价格较高、消费者更看重新奇性等特征。"
    },
    {
      "label": "Paragraph 5",
      "text": "美国一项慢食项目组织农民从四类濒危火鸡受精蛋起步，目标饲养 5,000 只用于感恩节市场。项目提供保底收购价。虽然部分餐厅主厨抱怨慢食火鸡个头偏小，但消费者对其独特风味反应积极，结果次年这些火鸡全球数量接近翻倍。"
    },
    {
      "label": "Paragraph 6",
      "text": "结尾强调：把“饮食愉悦”纳入生态策略并不矛盾。慢食认为在食物政治中，往往“更令人享受的选择”也可能是更好的保护性选择。"
    }
  ],
  "questionExplanations": [
    {
      "sectionTitle": "Questions 1–6",
      "questionRange": {
        "start": 1,
        "end": 6
      },
      "items": [
        {
          "questionNumber": 1,
          "text": "题目：The Ark of Taste lists food plant and animal species in danger of extinction.\n题目翻译：味觉方舟列出了濒危的食用植物与动物物种。\n答案：TRUE\n解析：第二段首句直接定义 Ark of Taste 是“濒危食用动植物目录”，与题干一致。",
          "questionId": "q1"
        },
        {
          "questionNumber": 2,
          "text": "题目：Slow Food considers that the term ‘biodiversity’ should be restricted to wild species.\n题目翻译：慢食组织认为“生物多样性”应仅用于野生物种。\n答案：FALSE\n解析：文中明确反驳该限制，指出人类长期依赖的驯化物种生物多样性同样重要。",
          "questionId": "q2"
        },
        {
          "questionNumber": 3,
          "text": "题目：The genes of heritage plants may be of vital importance to modern plant breeders.\n题目翻译：传统作物品种的基因可能对现代育种者至关重要。\n答案：TRUE\n解析：第二段举例说明现代杂交品种抗病失败时，需要回到传统品种提取抗病基因。",
          "questionId": "q3"
        },
        {
          "questionNumber": 4,
          "text": "题目：Countries can sell the genes of their heritage plant varieties internationally.\n题目翻译：各国可以把本国传统作物基因拿到国际市场出售。\n答案：NOT GIVEN\n解析：文章谈的是传统食物与地方生产的市场化，不涉及“国家层面的基因交易机制”。",
          "questionId": "q4"
        },
        {
          "questionNumber": 5,
          "text": "题目：Slow Food maintains that food and culture exist independently of each other.\n题目翻译：慢食组织认为食物和文化彼此独立。\n答案：FALSE\n解析：第三段核心观点恰好相反，食物品种承载社会实践与生活方式，二者高度绑定。",
          "questionId": "q5"
        },
        {
          "questionNumber": 6,
          "text": "题目：Some Native Americans are now giving cookery classes featuring Iroquois white corn.\n题目翻译：一些美洲原住民现在正在开设以易洛魁白玉米为主题的烹饪课程。\n答案：NOT GIVEN\n解析：文中提到原住民种植、烘烤和研磨该玉米，也提到保留其烹饪用途，但没出现“开设课程”。",
          "questionId": "q6"
        }
      ],
      "text": "题目：The Ark of Taste lists food plant and animal species in danger of extinction.\n题目翻译：味觉方舟列出了濒危的食用植物与动物物种。\n答案：TRUE\n解析：第二段首句直接定义 Ark of Taste 是“濒危食用动植物目录”，与题干一致。\n\n题目：Slow Food considers that the term ‘biodiversity’ should be restricted to wild species.\n题目翻译：慢食组织认为“生物多样性”应仅用于野生物种。\n答案：FALSE\n解析：文中明确反驳该限制，指出人类长期依赖的驯化物种生物多样性同样重要。\n\n题目：The genes of heritage plants may be of vital importance to modern plant breeders.\n题目翻译：传统作物品种的基因可能对现代育种者至关重要。\n答案：TRUE\n解析：第二段举例说明现代杂交品种抗病失败时，需要回到传统品种提取抗病基因。\n\n题目：Countries can sell the genes of their heritage plant varieties internationally.\n题目翻译：各国可以把本国传统作物基因拿到国际市场出售。\n答案：NOT GIVEN\n解析：文章谈的是传统食物与地方生产的市场化，不涉及“国家层面的基因交易机制”。\n\n题目：Slow Food maintains that food and culture exist independently of each other.\n题目翻译：慢食组织认为食物和文化彼此独立。\n答案：FALSE\n解析：第三段核心观点恰好相反，食物品种承载社会实践与生活方式，二者高度绑定。\n\n题目：Some Native Americans are now giving cookery classes featuring Iroquois white corn.\n题目翻译：一些美洲原住民现在正在开设以易洛魁白玉米为主题的烹饪课程。\n答案：NOT GIVEN\n解析：文中提到原住民种植、烘烤和研磨该玉米，也提到保留其烹饪用途，但没出现“开设课程”。"
    },
    {
      "sectionTitle": "Questions 7–9",
      "questionRange": {
        "start": 7,
        "end": 9
      },
      "items": [
        {
          "questionNumber": 7,
          "text": "题目：In the table, the taste of Slow Food is ______.\n题目翻译：表格中慢食在“口味”这一项应填 ______。\n答案：unique\n解析：第四段写慢食口味“对该食物而言是独一无二的”，与 fast food 的标准化口味形成对比。",
          "questionId": "q7"
        },
        {
          "questionNumber": 8,
          "text": "题目：In the table, quantities sold of Slow Food are ______.\n题目翻译：表格中慢食在“销量”这一项应填 ______。\n答案：limited\n解析：文中指出慢食可销售数量受稀有动植物限制，因此是 limited。",
          "questionId": "q8"
        },
        {
          "questionNumber": 9,
          "text": "题目：In the table, the taste of Fast Food is ______.\n题目翻译：表格中快餐在“口味”这一项应填 ______。\n答案：unchanging\n解析：第四段明确说快餐企业追求全球任何地点吃到的味道都不变（unchanging）。",
          "questionId": "q9"
        }
      ],
      "text": "题目：In the table, the taste of Slow Food is ______.\n题目翻译：表格中慢食在“口味”这一项应填 ______。\n答案：unique\n解析：第四段写慢食口味“对该食物而言是独一无二的”，与 fast food 的标准化口味形成对比。\n\n题目：In the table, quantities sold of Slow Food are ______.\n题目翻译：表格中慢食在“销量”这一项应填 ______。\n答案：limited\n解析：文中指出慢食可销售数量受稀有动植物限制，因此是 limited。\n\n题目：In the table, the taste of Fast Food is ______.\n题目翻译：表格中快餐在“口味”这一项应填 ______。\n答案：unchanging\n解析：第四段明确说快餐企业追求全球任何地点吃到的味道都不变（unchanging）。"
    },
    {
      "sectionTitle": "Questions 10–13",
      "questionRange": {
        "start": 10,
        "end": 13
      },
      "items": [
        {
          "questionId": "q10",
          "questionNumber": 10,
          "text": "第10题\n答案：eggs\n对应内容：eggs\n定位：正文第5段，第3句\n原文：The farmers had to begin by hatching the eggs they had been supplied with\n译文：农民必须先孵化发给他们的蛋。\n解析：given 对应 supplied with；农民收到并开始孵化的是 eggs，因此填 eggs。"
        },
        {
          "questionId": "q11",
          "questionNumber": 11,
          "text": "第11题\n答案：four\n对应内容：four\n定位：正文第5段，第2句\n原文：eggs which had been selected from four varieties of endangered turkey\n译文：这些蛋来自四个濒危火鸡品种。\n解析：题干问品种数量，原文明确是 four。本题可写 four 或 4；5,000 是计划饲养的火鸡总数，不是品种数量。"
        },
        {
          "questionId": "q12",
          "questionNumber": 12,
          "text": "第12题\n答案：chefs\n对应内容：chefs\n定位：正文第5段，第6句\n原文：Although chefs in some restaurants where the turkeys were on the menu complained that the Slow Food turkeys were smaller\n译文：尽管一些餐厅的厨师抱怨慢食火鸡个头更小。\n解析：not happy 对应 complained；抱怨的人是 chefs，因此填 chefs。restaurant chefs 超出一词限制，而且原文连续表达是 chefs in some restaurants，不能重组。"
        },
        {
          "questionId": "q13",
          "questionNumber": 13,
          "text": "第13题\n答案：consumers\n对应内容：consumers\n定位：正文第5段，第6句\n原文：the distinctive flavors were very well received by consumers\n译文：消费者非常喜欢这些独特的风味。\n解析：liked the taste 对应 flavors were very well received；接受这些风味的人是 consumers，因此填 consumers。"
        }
      ],
      "text": "第10题\n答案：eggs\n对应内容：eggs\n定位：正文第5段，第3句\n原文：The farmers had to begin by hatching the eggs they had been supplied with\n译文：农民必须先孵化发给他们的蛋。\n解析：given 对应 supplied with；农民收到并开始孵化的是 eggs，因此填 eggs。\n\n第11题\n答案：four\n对应内容：four\n定位：正文第5段，第2句\n原文：eggs which had been selected from four varieties of endangered turkey\n译文：这些蛋来自四个濒危火鸡品种。\n解析：题干问品种数量，原文明确是 four。本题可写 four 或 4；5,000 是计划饲养的火鸡总数，不是品种数量。\n\n第12题\n答案：chefs\n对应内容：chefs\n定位：正文第5段，第6句\n原文：Although chefs in some restaurants where the turkeys were on the menu complained that the Slow Food turkeys were smaller\n译文：尽管一些餐厅的厨师抱怨慢食火鸡个头更小。\n解析：not happy 对应 complained；抱怨的人是 chefs，因此填 chefs。restaurant chefs 超出一词限制，而且原文连续表达是 chefs in some restaurants，不能重组。\n\n第13题\n答案：consumers\n对应内容：consumers\n定位：正文第5段，第6句\n原文：the distinctive flavors were very well received by consumers\n译文：消费者非常喜欢这些独特的风味。\n解析：liked the taste 对应 flavors were very well received；接受这些风味的人是 consumers，因此填 consumers。"
    }
  ]
});
})(typeof window !== "undefined" ? window : globalThis);
