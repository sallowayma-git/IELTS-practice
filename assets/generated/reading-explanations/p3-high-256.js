(function registerReadingData(global) {
  'use strict';
  if (!global.__READING_EXPLANATION_DATA__ || typeof global.__READING_EXPLANATION_DATA__.register !== "function") {
    throw new Error("reading_registry_missing");
  }
  global.__READING_EXPLANATION_DATA__.register("p3-high-256", {
  "schemaVersion": "ReadingExplanationV1",
  "examId": "p3-high-256",
  "meta": {
    "examId": "p3-high-256",
    "title": "The controversy about the origins of money – did it really originate from bartering? 关于货币起源的争论：货币真的源于物物交换吗？",
    "category": "P3",
    "sourceDoc": "PASSAGE-by-ZYZ-IELTS-Reading-2026-12-01-r2.html",
    "matchedTitle": "The controversy about the origins of money – did it really originate from bartering?",
    "translationSource": "embedded full-translation sidecar",
    "passageReleaseSource": {
      "packageId": "package.owner.20261004.intake2.f16",
      "contentVersion": "1.0.0-owner-intake2-f16-r1.instructions-20261007-r1.2ed9f31f4d98d2a6a97372c80df7f95dfcddc4206471c22cc805c2c9eedfd206.official-instructions-20261007-r2.7cf65d64a4bd9d5a0c82d55930869f86ce1457a1d2fc3da539b5612409825f2c",
      "partId": "part.owner.20261004.intake2.f16",
      "sourcePackageSha256": "fac230e91ab0863e1fddc10ccd330d018e842e9d198b411497ea8358f4282e07"
    }
  },
  "passageNotes": [
    {
      "label": "第1段",
      "text": "Alfred Mitchell-Innes 在1913年发表于《The Banking Law Journal》的论文《What is Money?》中提出了一些论点，这些论点直到近些年才得到应有的关注。Mitchell-Innes 当时是一位居住在美国的英国外交官；在这篇论文中，他回顾了货币的历史和使用情况。从历史和逻辑两方面出发，他断言，现代政治经济学建立在一系列关于货币和信用的错误假设之上。其中一个最重要的假设是，原始社会的人们在货币和银行体系出现以前依靠物物交换，直接互换商品和服务，而不是买卖。著名苏格兰经济学家 Adam Smith 于1776年在《国富论》（The Wealth of Nations）中推广了这一理论。自那以后，人们普遍认为物物交换经济曾经存在。",
      "sourceText": "The arguments put forward by Alfred Mitchell-Innes in a paper entitled What is Money?, published in the 1913 edition of The Banking Law Journal, have only relatively recently attracted the attention they deserve. In this paper, Mitchell-Innes, a British diplomat then living in the US, reviewed the history and usage of money. On both historical and logical grounds, he asserted that the modern science of political economy rested on a series of assumptions regarding money and credit that were false. One of the most important of these assumptions was the belief that in primitive societies, before the invention of money and a banking system, people relied on barter: exchanging goods and services instead of buying or selling them. This theory about the existence of a barter economy had been the commonly held view ever since it was promoted by the renowned Scottish economist Adam Smith in his 1776 work The Wealth of Nations.",
      "sourceUnitId": "block:block.owner.20261004.intake2.f16.p01",
      "sourceTextSha256": "cc37f91f850df41ed7f70089227a03a1741a8b8c1136d25bec9185db53480f2a"
    },
    {
      "label": "第2段",
      "text": "Adam Smith 的解释出现在无数经济学教材中，部分原因在于，这个说法便于讲述，而且在学生看来似乎合情合理。这使物物交换制度这一未经证实的说法逐渐被当作历史事实。这个说法大致如下。很久以前，在货币发明之前，人们直接用一种商品换取另一种商品。没有货币，只有双方都恰好需要对方手里的东西，交易才有可能。如果一个人种植并出售土豆，另一个人制鞋，只有卖鞋的人需要土豆、而卖土豆的人需要一双新鞋时，两人才会交换。",
      "sourceText": "Adam Smith’s explanation appears in countless textbooks on economics, partly because it is a convenient story that seems to make sense to students. This has helped to transform the myth of the barter system into historical fact. It goes something like this. Long ago, before the invention of money, goods were simply traded for other goods. Without money, trade was only possible if there is a double coincidence of needs. If one person grows and sells potatoes and the other makes shoes, they will only engage in exchange if the one selling shoes needs potatoes and the one selling potatoes needs a new pair of shoes.",
      "sourceUnitId": "block:block.owner.20261004.intake2.f16.p02",
      "sourceTextSha256": "2eca084f15e1a63da74c17e57caf10d2c8fe233aac33370edb6d9c3d06b9c48e"
    },
    {
      "label": "第3段",
      "text": "这种物物交换制度的问题在于：即便双方都有多余的商品想要出售，只要潜在买家没有卖家需要的东西，交易就不会发生。Smith 认为，要解决这个问题，人们就得选定某种商品充当货币，也许是黄金或白银，再用它来购买其他商品和服务。在他看来，这个推论似乎合乎逻辑。经济学家把货币的这一功能称为“交换媒介”。处理面包或肉类等易腐商品时，货币的必要性就更加明显。例如，肉贩店里的肉可能超过他自己能吃掉的量。如果找不到买家，这些肉就会腐坏。在 Smith 及其追随者看来，这说明人们需要货币，既用它充当交换媒介，也用它储存财富。例如，如果肉贩能把多余的肉换成钱，他就可以等到一个月或一年后终于需要添置鞋子时，再花这笔钱。更重要的是，一旦肉贩能把多余的肉换成钱，他就更有动力把活干得更卖力、更高效，也愿意干更长时间。这样，他就能生产出越来越多自己吃不完的肉，换取更多的钱，把这些额外产出的价值妥善保存下来。按这一说法，没有货币时，生产超过自身所需的东西效率很低，甚至也不明智，因为多生产出来的东西大多只会浪费掉。许多经济学家因此认为，货币能鼓励人们勤奋劳动、生产出超过自身所需的产品，也有助于创造利润、促进社会繁荣，甚至是实现这一切的必要条件。他们觉得这套推理合乎逻辑，其实并没有充分依据。",
      "sourceText": "The problem with this barter system is that, even if they each have a surplus of the goods they wish to sell, no trade will occur unless the potential buyer has something which the seller needs. For Smith, it seemed logical that people had to deal with this problem by using a specific commodity—perhaps gold or silver—to serve as money that could be used to purchase other goods and services. Economists refer to this monetary function as a “medium of exchange”. The need for money becomes even more apparent when dealing with perishable goods such as bread or meat. For example, a butcher may have more meat in his shop than he can consume. If he doesn’t find someone to buy his meat, his meat will spoil. For Smith and his followers, this illustrates the need for money as a means of storing wealth, as well as a medium of exchange. For example, if the butcher could exchange his excess meat for money, he could spend that money one month or one year later when he finally needed more shoes. Even more importantly, once a butcher can exchange his excess meat for money, he is encouraged to work harder, longer, and more efficiently so as to produce more and more excess meat that he can exchange for more money that will store the value of his excess production safely. The implication of this argument is that without money, it would be inefficient and even unwise to over-produce, since most over-production would simply go to waste. It has seemed unjustifiably logical to many economists that money is therefore conducive and even necessary to foster hard work, over-production, profits and a prosperous society.",
      "sourceUnitId": "block:block.owner.20261004.intake2.f16.p03",
      "sourceTextSha256": "8e5d26d411420a2806e532e23e1f59f9bd211802ad06bf412f8d2e4091f05923"
    },
    {
      "label": "第4段",
      "text": "一个多世纪前，Mitchell-Innes 挑战的正是这一传统说法。他断言，源自 Smith 的物物交换理论既违背逻辑，也不符合历史事实。Smith 的理论根本不符合现实中的交易情况。例如，如果你在20世纪70年代的美国小镇长大，你也许还记得，当时去杂货店买东西，只要在纸条上签个字，确认收到了货，就能把东西拿走。在 Smith 设想的情境中，也可以采用同样的办法。如果买鞋的人值得信任，卖鞋的人只须记下对方赊购的鞋，并用双方约定的记账单位记录其价值。这显然既不是物物交换，也没有用任何交换媒介来买东西。卖家交出了商品，买家则欠了他一笔账。",
      "sourceText": "It was this traditional story that Mitchell-Innes challenged over one hundred years ago. He asserted that the barter theory that emerged from Smith contradicts both logic and historical fact. Smith’s theory simply does not describe what happens in the real world. For example, if you grew up in a small town in the US in the 1970s, you might remember that you could go to the grocery store, pick up groceries, and simply sign a slip of paper acknowledging your receipt of the groceries. The same could be done in Smith’s imagined scenario. If the shoe buyer was trustworthy, the shoe seller could simply create a record of the shoes purchased on credit by the shoe buyer, and of their value in some agreed unit of account. This is certainly not barter, and it is not a purchase using a medium of exchange. Instead it is the exchange of a commodity for a credit.",
      "sourceUnitId": "block:block.owner.20261004.intake2.f16.p04",
      "sourceTextSha256": "19f798f7835232b6058920ce461cabe12cff2210775a9513b34643d527bf6bd6"
    },
    {
      "label": "第5段",
      "text": "尽管 Mitchell-Innes 的研究当时得到了一些好评，尤其受到颇具影响力的英国经济学家 John Maynard Keynes 的肯定，但他的思想仍被忽视了近75年，直到20世纪90年代才重新受到关注。此后，经济学和人类学的学术研究表明，人们的思路已经发生转变。如今甚至有些经济学家说，Smith 的说法从一开始就只是个粗略的模型，用来简化说明现代经济体系的背景，并非真正用来解释以往的经济体系。尽管如此，这个传说到了21世纪还在流传，经济学教材仍在讲，公众也仍然相信，实在令人难以理解。",
      "sourceText": "Although Mitchell-Innes’s work received some favourable reviews at the time, most notably from John Maynard Keynes, the influential British economist, his ideas were neglected for almost 75 years until the 1990s. Since then, academic studies in economics and anthropology demonstrate that there has been a shift in thinking. Some economists now even claim that Smith’s idea was only ever a crude model used to simplify the context of modern economic systems, not a real theory about past ones. Despite all this, incomprehensibly, the myth continues into the 21st century, and still features in economics textbooks and the public’s consciousness.",
      "sourceUnitId": "block:block.owner.20261004.intake2.f16.p05",
      "sourceTextSha256": "c8aeb53dfec1e278999297a9735adbf80fe44fc671be2dae1962e2493d74c79e"
    },
    {
      "label": "第6段",
      "text": "人类学家 David Graeber 在《Debt, the first 5000 years》一书中断言，历史上确实有过物物交换，但这些交换并不属于纯粹的物物交换经济。货币并非由此产生，反倒是货币的使用催生了这些以物易物的做法。例如，大约1500年前罗马帝国灭亡后，欧洲人用物物交换来代替此前已习惯使用的罗马货币。Graeber 解释说：“在我们知道的大多数例子中，以物易物的人原本都熟悉货币，只是因为这样或那样的原因，身边没有多少货币可用。”过去，经济学家举出种种例子来说明货币源于物物交换。他和其他人类学家提出有力论据，指出其中许多例子都没有任何事实依据。Caroline Humphrey 关于物物交换的论文，被视为这一领域的权威人类学研究。她的表述既清楚又坚决。“从来没人描述过纯粹靠物物交换运行的经济实例，更不用说描述货币如何从中产生了。现有的一切证据都表明，这样的经济从未存在过。”Mitchell-Innes 在一个多世纪前就已认识到这一点，然而这种未经证实的说法依然存在。",
      "sourceText": "In his book Debt, the first 5000 years, anthropologist David Graeber asserts that where instances of barter have occurred, it wasn’t as part of a purely barter economy, and money didn’t emerge from it—rather, barter emerged from money. After the fall of the Roman Empire around fifteen hundred years ago, for example, Europeans used barter as a substitute for the Roman currency people had become used to. “In most of the cases we know about, [barter] takes place between people who are familiar with the use of money, but for one reason or another, don’t have a lot of it around,” explains Graeber. He and other anthropologists provide strong arguments which state that many of the examples used by economists in the past to support the view that money originated from bartering were not based on any real evidence. Caroline Humphrey’s paper on barter is regarded as the definitive anthropological work on barter. Her statement is as clear as it is emphatic. “No example of a barter economy, pure and simple, has ever been described, let alone the emergence from it of money; all available evidence suggests there has never been such a thing.” Mitchell-Innes knew this over a century ago, yet the myth persists.",
      "sourceUnitId": "block:block.owner.20261004.intake2.f16.p06",
      "sourceTextSha256": "61c3c1dfc63f23afc167db19e91972fb32692c1415d940b29e728ce9fcc6f654"
    }
  ],
  "questionExplanations": [
    {
      "sectionTitle": "Questions 1–4",
      "questionRange": {
        "start": 1,
        "end": 4
      },
      "items": [
        {
          "questionId": "q1",
          "questionNumber": 1,
          "text": "第1题\n答案：B\n对应内容：B — They contradicted the established view of the time.\n定位：第1段，第3句\n原文：On both historical and logical grounds, he asserted that the modern science of political economy rested on a series of assumptions regarding money and credit that were false.\n译文：从历史和逻辑两方面出发，他断言，现代政治经济学建立在一系列关于货币和信用的错误假设之上。\n定位：第1段，第5句\n原文：This theory about the existence of a barter economy had been the commonly held view ever since it was promoted by the renowned Scottish economist Adam Smith in his 1776 work The Wealth of Nations.\n译文：自著名苏格兰经济学家 Adam Smith 在1776年的著作《The Wealth of Nations》（《国富论》）中提出这一理论以来，认为曾存在物物交换经济的观点便广为接受。\n解析：他把现代政治经济学若干普遍接受的前提判定为错误，因而与当时的既定观点相冲突。"
        },
        {
          "questionId": "q2",
          "questionNumber": 2,
          "text": "第2题\n答案：B\n对应内容：B — demonstrate why Smith’s hypothetical example is incorrect.\n定位：第4段，第3句\n原文：Smith’s theory simply does not describe what happens in the real world.\n译文：Smith 的理论根本没有描述现实世界中实际发生的情况。\n定位：第4段，第4句\n原文：For example, if you grew up in a small town in the US in the 1970s, you might remember that you could go to the grocery store, pick up groceries, and simply sign a slip of paper acknowledging your receipt of the groceries.\n译文：例如，如果你在20世纪70年代的美国小镇长大，你可能还记得：人们可以去杂货店取走商品，只须在一张纸条上签字，确认收到了这些东西。\n定位：第4段，第5句\n原文：The same could be done in Smith’s imagined scenario.\n译文：在 Smith 设想的情境中，也可以采用同样的办法。\n定位：第4段，第7句\n原文：This is certainly not barter, and it is not a purchase using a medium of exchange.\n译文：这显然既不是物物交换，也不是使用交换媒介进行购买。\n解析：签字赊购说明没有即时物物互换或货币支付，交易也能完成；这一现实反例用来反驳Smith假想情境中的必要条件。"
        },
        {
          "questionId": "q3",
          "questionNumber": 3,
          "text": "第3题\n答案：C\n对应内容：C — Smith’s barter theory should not be treated as fact in textbooks.\n定位：第5段，第3句\n原文：Some economists now even claim that Smith’s idea was only ever a crude model used to simplify the context of modern economic systems, not a real theory about past ones.\n译文：一些经济学家如今甚至声称，Smith 的观点从来就只是一个粗略模型，用来简化现代经济体系的背景，而不是真正解释过去经济体系的理论。\n定位：第5段，第4句\n原文：Despite all this, incomprehensibly, the myth continues into the 21st century, and still features in economics textbooks and the public’s consciousness.\n译文：尽管如此，令人难以理解的是，这一未经证实的说法延续到了21世纪，仍出现在经济学教材中，也仍存在于公众的观念中。\n解析：incomprehensibly和myth显示作者不赞同教材仍延续这一说法；他不是把部分经济学家对Smith意图的解释直接当作自己的立场。"
        },
        {
          "questionId": "q4",
          "questionNumber": 4,
          "text": "第4题\n答案：D\n对应内容：D — Anthropologists now reject claims concerning the existence of barter economies.\n定位：第6段，第1句\n原文：In his book Debt, the first 5000 years, anthropologist David Graeber asserts that where instances of barter have occurred, it wasn’t as part of a purely barter economy, and money didn’t emerge from it—rather, barter emerged from money.\n译文：人类学家 David Graeber 在其著作《Debt, the first 5000 years》中指出：即使确实出现过物物交换，也不是发生在纯粹的物物交换经济中；并非货币起源于物物交换，恰恰相反，是物物交换产生于货币使用之后。\n定位：第6段，第4句\n原文：He and other anthropologists provide strong arguments which state that many of the examples used by economists in the past to support the view that money originated from bartering were not based on any real evidence.\n译文：他和其他人类学家提出了有力论据，指出经济学家过去用来支持“货币源于物物交换”观点的许多例子，并没有任何真实证据作为基础。\n定位：第6段，第7句\n原文：“No example of a barter economy, pure and simple, has ever been described, let alone the emergence from it of money; all available evidence suggests there has never been such a thing.”\n译文：“从来没有人描述过一个纯粹物物交换经济的实例，更不用说货币从中产生的过程；所有现有证据都表明，这种经济从未存在过。”\n解析：末段区分真实存在的零星物物交换与被设想为货币前身的纯粹物物交换经济。D在全文货币起源的语境中概括后者遭人类学家否定；不能把它扩大成“人类学家否认发生过任何物物交换”。"
        }
      ],
      "text": "第1题\n答案：B\n对应内容：B — They contradicted the established view of the time.\n定位：第1段，第3句\n原文：On both historical and logical grounds, he asserted that the modern science of political economy rested on a series of assumptions regarding money and credit that were false.\n译文：从历史和逻辑两方面出发，他断言，现代政治经济学建立在一系列关于货币和信用的错误假设之上。\n定位：第1段，第5句\n原文：This theory about the existence of a barter economy had been the commonly held view ever since it was promoted by the renowned Scottish economist Adam Smith in his 1776 work The Wealth of Nations.\n译文：自著名苏格兰经济学家 Adam Smith 在1776年的著作《The Wealth of Nations》（《国富论》）中提出这一理论以来，认为曾存在物物交换经济的观点便广为接受。\n解析：他把现代政治经济学若干普遍接受的前提判定为错误，因而与当时的既定观点相冲突。\n\n第2题\n答案：B\n对应内容：B — demonstrate why Smith’s hypothetical example is incorrect.\n定位：第4段，第3句\n原文：Smith’s theory simply does not describe what happens in the real world.\n译文：Smith 的理论根本没有描述现实世界中实际发生的情况。\n定位：第4段，第4句\n原文：For example, if you grew up in a small town in the US in the 1970s, you might remember that you could go to the grocery store, pick up groceries, and simply sign a slip of paper acknowledging your receipt of the groceries.\n译文：例如，如果你在20世纪70年代的美国小镇长大，你可能还记得：人们可以去杂货店取走商品，只须在一张纸条上签字，确认收到了这些东西。\n定位：第4段，第5句\n原文：The same could be done in Smith’s imagined scenario.\n译文：在 Smith 设想的情境中，也可以采用同样的办法。\n定位：第4段，第7句\n原文：This is certainly not barter, and it is not a purchase using a medium of exchange.\n译文：这显然既不是物物交换，也不是使用交换媒介进行购买。\n解析：签字赊购说明没有即时物物互换或货币支付，交易也能完成；这一现实反例用来反驳Smith假想情境中的必要条件。\n\n第3题\n答案：C\n对应内容：C — Smith’s barter theory should not be treated as fact in textbooks.\n定位：第5段，第3句\n原文：Some economists now even claim that Smith’s idea was only ever a crude model used to simplify the context of modern economic systems, not a real theory about past ones.\n译文：一些经济学家如今甚至声称，Smith 的观点从来就只是一个粗略模型，用来简化现代经济体系的背景，而不是真正解释过去经济体系的理论。\n定位：第5段，第4句\n原文：Despite all this, incomprehensibly, the myth continues into the 21st century, and still features in economics textbooks and the public’s consciousness.\n译文：尽管如此，令人难以理解的是，这一未经证实的说法延续到了21世纪，仍出现在经济学教材中，也仍存在于公众的观念中。\n解析：incomprehensibly和myth显示作者不赞同教材仍延续这一说法；他不是把部分经济学家对Smith意图的解释直接当作自己的立场。\n\n第4题\n答案：D\n对应内容：D — Anthropologists now reject claims concerning the existence of barter economies.\n定位：第6段，第1句\n原文：In his book Debt, the first 5000 years, anthropologist David Graeber asserts that where instances of barter have occurred, it wasn’t as part of a purely barter economy, and money didn’t emerge from it—rather, barter emerged from money.\n译文：人类学家 David Graeber 在其著作《Debt, the first 5000 years》中指出：即使确实出现过物物交换，也不是发生在纯粹的物物交换经济中；并非货币起源于物物交换，恰恰相反，是物物交换产生于货币使用之后。\n定位：第6段，第4句\n原文：He and other anthropologists provide strong arguments which state that many of the examples used by economists in the past to support the view that money originated from bartering were not based on any real evidence.\n译文：他和其他人类学家提出了有力论据，指出经济学家过去用来支持“货币源于物物交换”观点的许多例子，并没有任何真实证据作为基础。\n定位：第6段，第7句\n原文：“No example of a barter economy, pure and simple, has ever been described, let alone the emergence from it of money; all available evidence suggests there has never been such a thing.”\n译文：“从来没有人描述过一个纯粹物物交换经济的实例，更不用说货币从中产生的过程；所有现有证据都表明，这种经济从未存在过。”\n解析：末段区分真实存在的零星物物交换与被设想为货币前身的纯粹物物交换经济。D在全文货币起源的语境中概括后者遭人类学家否定；不能把它扩大成“人类学家否认发生过任何物物交换”。"
    },
    {
      "sectionTitle": "Questions 5–8",
      "questionRange": {
        "start": 5,
        "end": 8
      },
      "items": [
        {
          "questionId": "q5",
          "questionNumber": 5,
          "text": "第5题\n答案：A\n对应内容：A — need\n定位：第2段，第5句\n原文：Without money, trade was only possible if there is a double coincidence of needs.\n译文：没有货币，只有双方的需求恰好相互吻合，交易才有可能发生。\n定位：第2段，第6句\n原文：If one person grows and sells potatoes and the other makes shoes, they will only engage in exchange if the one selling shoes needs potatoes and the one selling potatoes needs a new pair of shoes.\n译文：如果一个人种植并出售土豆，另一个人制鞋，只有卖鞋的人需要土豆、而卖土豆的人需要一双新鞋时，两人才会交换。\n解析：double coincidence of needs对应mutual need，必须双方都需要对方的商品。"
        },
        {
          "questionId": "q6",
          "questionNumber": 6,
          "text": "第6题\n答案：F\n对应内容：F — commodity\n定位：第3段，第2句\n原文：For Smith, it seemed logical that people had to deal with this problem by using a specific commodity—perhaps gold or silver—to serve as money that could be used to purchase other goods and services.\n译文：在 Smith 看来，人们必然要使用某种特定商品——或许是黄金或白银——作为货币来购买其他商品和服务，以解决这一问题；这似乎合乎逻辑。\n解析：specific commodity直接指充当货币的黄金或白银等特定商品。"
        },
        {
          "questionId": "q7",
          "questionNumber": 7,
          "text": "第7题\n答案：E\n对应内容：E — surplus\n定位：第3段，第5句\n原文：For example, a butcher may have more meat in his shop than he can consume.\n译文：例如，肉贩店里的肉可能超过他自己能吃掉的量。\n定位：第3段，第6句\n原文：If he doesn’t find someone to buy his meat, his meat will spoil.\n译文：如果找不到买家，这些肉就会腐坏。\n定位：第3段，第8句\n原文：For example, if the butcher could exchange his excess meat for money, he could spend that money one month or one year later when he finally needed more shoes.\n译文：例如，如果肉贩能把多余的肉换成钱，他就可以等到一个月或一年后终于需要添置鞋子时，再花这笔钱。\n解析：肉贩生产超过自身需要的易腐商品，surplus of goods对应excess meat；强调多余部分而非单纯有供应。"
        },
        {
          "questionId": "q8",
          "questionNumber": 8,
          "text": "第8题\n答案：B\n对应内容：B — wealth\n定位：第3段，第7句\n原文：For Smith and his followers, this illustrates the need for money as a means of storing wealth, as well as a medium of exchange.\n译文：在 Smith 及其追随者看来，这说明货币不仅要充当交换媒介，还需要作为储存财富的手段。\n定位：第3段，第9句\n原文：Even more importantly, once a butcher can exchange his excess meat for money, he is encouraged to work harder, longer, and more efficiently so as to produce more and more excess meat that he can exchange for more money that will store the value of his excess production safely.\n译文：更重要的是，一旦肉贩能够把多余的肉换成钱，他就会受到激励，更努力、更长时间、更高效地工作，生产出更多超出自身需要的肉，换取更多货币，从而安全地保存这些额外产出的价值。\n解析：storing wealth明确说明货币储存财富的功能；额外产出换成钱后，积累的财富可被保存。"
        }
      ],
      "text": "第5题\n答案：A\n对应内容：A — need\n定位：第2段，第5句\n原文：Without money, trade was only possible if there is a double coincidence of needs.\n译文：没有货币，只有双方的需求恰好相互吻合，交易才有可能发生。\n定位：第2段，第6句\n原文：If one person grows and sells potatoes and the other makes shoes, they will only engage in exchange if the one selling shoes needs potatoes and the one selling potatoes needs a new pair of shoes.\n译文：如果一个人种植并出售土豆，另一个人制鞋，只有卖鞋的人需要土豆、而卖土豆的人需要一双新鞋时，两人才会交换。\n解析：double coincidence of needs对应mutual need，必须双方都需要对方的商品。\n\n第6题\n答案：F\n对应内容：F — commodity\n定位：第3段，第2句\n原文：For Smith, it seemed logical that people had to deal with this problem by using a specific commodity—perhaps gold or silver—to serve as money that could be used to purchase other goods and services.\n译文：在 Smith 看来，人们必然要使用某种特定商品——或许是黄金或白银——作为货币来购买其他商品和服务，以解决这一问题；这似乎合乎逻辑。\n解析：specific commodity直接指充当货币的黄金或白银等特定商品。\n\n第7题\n答案：E\n对应内容：E — surplus\n定位：第3段，第5句\n原文：For example, a butcher may have more meat in his shop than he can consume.\n译文：例如，肉贩店里的肉可能超过他自己能吃掉的量。\n定位：第3段，第6句\n原文：If he doesn’t find someone to buy his meat, his meat will spoil.\n译文：如果找不到买家，这些肉就会腐坏。\n定位：第3段，第8句\n原文：For example, if the butcher could exchange his excess meat for money, he could spend that money one month or one year later when he finally needed more shoes.\n译文：例如，如果肉贩能把多余的肉换成钱，他就可以等到一个月或一年后终于需要添置鞋子时，再花这笔钱。\n解析：肉贩生产超过自身需要的易腐商品，surplus of goods对应excess meat；强调多余部分而非单纯有供应。\n\n第8题\n答案：B\n对应内容：B — wealth\n定位：第3段，第7句\n原文：For Smith and his followers, this illustrates the need for money as a means of storing wealth, as well as a medium of exchange.\n译文：在 Smith 及其追随者看来，这说明货币不仅要充当交换媒介，还需要作为储存财富的手段。\n定位：第3段，第9句\n原文：Even more importantly, once a butcher can exchange his excess meat for money, he is encouraged to work harder, longer, and more efficiently so as to produce more and more excess meat that he can exchange for more money that will store the value of his excess production safely.\n译文：更重要的是，一旦肉贩能够把多余的肉换成钱，他就会受到激励，更努力、更长时间、更高效地工作，生产出更多超出自身需要的肉，换取更多货币，从而安全地保存这些额外产出的价值。\n解析：storing wealth明确说明货币储存财富的功能；额外产出换成钱后，积累的财富可被保存。"
    },
    {
      "sectionTitle": "Questions 9–14",
      "questionRange": {
        "start": 9,
        "end": 14
      },
      "items": [
        {
          "questionId": "q9",
          "questionNumber": 9,
          "text": "第9题\n答案：YES\n对应内容：YES — YES\n定位：第1段，第1句\n原文：The arguments put forward by Alfred Mitchell-Innes in a paper entitled What is Money?, published in the 1913 edition of The Banking Law Journal, have only relatively recently attracted the attention they deserve.\n译文：Alfred Mitchell-Innes 在1913年《The Banking Law Journal》发表的论文《What is Money?》中提出的论点，直到较近时期才得到应有的关注。\n定位：第5段，第1句\n原文：Although Mitchell-Innes’s work received some favourable reviews at the time, most notably from John Maynard Keynes, the influential British economist, his ideas were neglected for almost 75 years until the 1990s.\n译文：尽管 Mitchell-Innes 的研究当时得到了一些好评，尤其受到颇具影响力的英国经济学家 John Maynard Keynes 的肯定，但他的思想仍被忽视了近75年，直到20世纪90年代才重新受到关注。\n解析：第一句说其观点直到较近时期才得到应有的关注，deserve表达作者肯定，后文长期被忽视呼应，因此作者认为过去应更重视。"
        },
        {
          "questionId": "q10",
          "questionNumber": 10,
          "text": "第10题\n答案：NOT GIVEN\n对应内容：NOT GIVEN — NOT GIVEN\n定位：第4段，第6句（相关范围，不是缺失信息的直接证据）\n原文：If the shoe buyer was trustworthy, the shoe seller could simply create a record of the shoes purchased on credit by the shoe buyer, and of their value in some agreed unit of account.\n译文：如果买鞋的人值得信任，卖鞋的人只须记下对方赊购的鞋，并用双方约定的记账单位记录其价值。\n解析：文中可用双方约定的记账单位记录赊购价值，却没有比较货币发明前后定价的难易程度。交易需求匹配困难不等于确定价值困难；也不能反推前后一样容易。"
        },
        {
          "questionId": "q11",
          "questionNumber": 11,
          "text": "第11题\n答案：YES\n对应内容：YES — YES\n定位：第5段，第4句\n原文：Despite all this, incomprehensibly, the myth continues into the 21st century, and still features in economics textbooks and the public’s consciousness.\n译文：尽管如此，令人难以理解的是，这一未经证实的说法延续到了21世纪，仍出现在经济学教材中，也仍存在于公众的观念中。\n解析：incomprehensibly直接表达难以理解，continues into the 21st century以及public’s consciousness与题干对应。"
        },
        {
          "questionId": "q12",
          "questionNumber": 12,
          "text": "第12题\n答案：NOT GIVEN\n对应内容：NOT GIVEN — NOT GIVEN\n定位：第6段，第2句（相关范围，不是缺失信息的直接证据）\n原文：After the fall of the Roman Empire around fifteen hundred years ago, for example, Europeans used barter as a substitute for the Roman currency people had become used to.\n译文：例如，大约1500年前罗马帝国灭亡后，欧洲人用物物交换来代替此前已习惯使用的罗马货币。\n定位：第6段，第3句（相关范围，不是缺失信息的直接证据）\n原文：“In most of the cases we know about, [barter] takes place between people who are familiar with the use of money, but for one reason or another, don’t have a lot of it around,” explains Graeber.\n译文：Graeber 解释说：“在我们所了解的大多数案例中，[物物交换]发生在熟悉货币使用、但出于某种原因手头没有多少货币的人之间。”\n解析：例子说明人们在货币短缺时用物物交换替代旧货币，没有比较它与此前制度的成功程度。发生在较晚时期不等于更成功。"
        },
        {
          "questionId": "q13",
          "questionNumber": 13,
          "text": "第13题\n答案：NO\n对应内容：NO — NO\n定位：第6段，第4句\n原文：He and other anthropologists provide strong arguments which state that many of the examples used by economists in the past to support the view that money originated from bartering were not based on any real evidence.\n译文：他和其他人类学家提出了有力论据，指出经济学家过去用来支持“货币源于物物交换”观点的许多例子，并没有任何真实证据作为基础。\n定位：第6段，第5句\n原文：Caroline Humphrey’s paper on barter is regarded as the definitive anthropological work on barter.\n译文：Caroline Humphrey 关于物物交换的论文，被视为这一领域的权威人类学研究。\n定位：第6段，第6句\n原文：Her statement is as clear as it is emphatic.\n译文：她的表述既清楚又坚决。\n定位：第6段，第7句\n原文：“No example of a barter economy, pure and simple, has ever been described, let alone the emergence from it of money; all available evidence suggests there has never been such a thing.”\n译文：“从来没有人描述过一个纯粹物物交换经济的实例，更不用说货币从中产生的过程；所有现有证据都表明，这种经济从未存在过。”\n解析：作者用strong arguments、definitive以及clear...emphatic肯定本段呈现的人类学研究，立场与“很容易驳倒”相反。本题在全文所讨论的这些论断范围内作判断，不把some抽离语境扩大到未提及的其他人类学主张。"
        },
        {
          "questionId": "q14",
          "questionNumber": 14,
          "text": "第14题\n答案：NO\n对应内容：NO — NO\n定位：第6段，第1句\n原文：In his book Debt, the first 5000 years, anthropologist David Graeber asserts that where instances of barter have occurred, it wasn’t as part of a purely barter economy, and money didn’t emerge from it—rather, barter emerged from money.\n译文：人类学家 David Graeber 在其著作《Debt, the first 5000 years》中指出：即使确实出现过物物交换，也不是发生在纯粹的物物交换经济中；并非货币起源于物物交换，恰恰相反，是物物交换产生于货币使用之后。\n定位：第6段，第7句\n原文：“No example of a barter economy, pure and simple, has ever been described, let alone the emergence from it of money; all available evidence suggests there has never been such a thing.”\n译文：“从来没有人描述过一个纯粹物物交换经济的实例，更不用说货币从中产生的过程；所有现有证据都表明，这种经济从未存在过。”\n解析：Graeber否定纯粹物物交换经济产生货币的说法，Humphrey同样指出没有这种经济及其产生货币的实例；两者相互支持，不能把Graeber承认货币之后的个别交换读成承认纯粹的前货币经济。"
        }
      ],
      "text": "第9题\n答案：YES\n对应内容：YES — YES\n定位：第1段，第1句\n原文：The arguments put forward by Alfred Mitchell-Innes in a paper entitled What is Money?, published in the 1913 edition of The Banking Law Journal, have only relatively recently attracted the attention they deserve.\n译文：Alfred Mitchell-Innes 在1913年《The Banking Law Journal》发表的论文《What is Money?》中提出的论点，直到较近时期才得到应有的关注。\n定位：第5段，第1句\n原文：Although Mitchell-Innes’s work received some favourable reviews at the time, most notably from John Maynard Keynes, the influential British economist, his ideas were neglected for almost 75 years until the 1990s.\n译文：尽管 Mitchell-Innes 的研究当时得到了一些好评，尤其受到颇具影响力的英国经济学家 John Maynard Keynes 的肯定，但他的思想仍被忽视了近75年，直到20世纪90年代才重新受到关注。\n解析：第一句说其观点直到较近时期才得到应有的关注，deserve表达作者肯定，后文长期被忽视呼应，因此作者认为过去应更重视。\n\n第10题\n答案：NOT GIVEN\n对应内容：NOT GIVEN — NOT GIVEN\n定位：第4段，第6句（相关范围，不是缺失信息的直接证据）\n原文：If the shoe buyer was trustworthy, the shoe seller could simply create a record of the shoes purchased on credit by the shoe buyer, and of their value in some agreed unit of account.\n译文：如果买鞋的人值得信任，卖鞋的人只须记下对方赊购的鞋，并用双方约定的记账单位记录其价值。\n解析：文中可用双方约定的记账单位记录赊购价值，却没有比较货币发明前后定价的难易程度。交易需求匹配困难不等于确定价值困难；也不能反推前后一样容易。\n\n第11题\n答案：YES\n对应内容：YES — YES\n定位：第5段，第4句\n原文：Despite all this, incomprehensibly, the myth continues into the 21st century, and still features in economics textbooks and the public’s consciousness.\n译文：尽管如此，令人难以理解的是，这一未经证实的说法延续到了21世纪，仍出现在经济学教材中，也仍存在于公众的观念中。\n解析：incomprehensibly直接表达难以理解，continues into the 21st century以及public’s consciousness与题干对应。\n\n第12题\n答案：NOT GIVEN\n对应内容：NOT GIVEN — NOT GIVEN\n定位：第6段，第2句（相关范围，不是缺失信息的直接证据）\n原文：After the fall of the Roman Empire around fifteen hundred years ago, for example, Europeans used barter as a substitute for the Roman currency people had become used to.\n译文：例如，大约1500年前罗马帝国灭亡后，欧洲人用物物交换来代替此前已习惯使用的罗马货币。\n定位：第6段，第3句（相关范围，不是缺失信息的直接证据）\n原文：“In most of the cases we know about, [barter] takes place between people who are familiar with the use of money, but for one reason or another, don’t have a lot of it around,” explains Graeber.\n译文：Graeber 解释说：“在我们所了解的大多数案例中，[物物交换]发生在熟悉货币使用、但出于某种原因手头没有多少货币的人之间。”\n解析：例子说明人们在货币短缺时用物物交换替代旧货币，没有比较它与此前制度的成功程度。发生在较晚时期不等于更成功。\n\n第13题\n答案：NO\n对应内容：NO — NO\n定位：第6段，第4句\n原文：He and other anthropologists provide strong arguments which state that many of the examples used by economists in the past to support the view that money originated from bartering were not based on any real evidence.\n译文：他和其他人类学家提出了有力论据，指出经济学家过去用来支持“货币源于物物交换”观点的许多例子，并没有任何真实证据作为基础。\n定位：第6段，第5句\n原文：Caroline Humphrey’s paper on barter is regarded as the definitive anthropological work on barter.\n译文：Caroline Humphrey 关于物物交换的论文，被视为这一领域的权威人类学研究。\n定位：第6段，第6句\n原文：Her statement is as clear as it is emphatic.\n译文：她的表述既清楚又坚决。\n定位：第6段，第7句\n原文：“No example of a barter economy, pure and simple, has ever been described, let alone the emergence from it of money; all available evidence suggests there has never been such a thing.”\n译文：“从来没有人描述过一个纯粹物物交换经济的实例，更不用说货币从中产生的过程；所有现有证据都表明，这种经济从未存在过。”\n解析：作者用strong arguments、definitive以及clear...emphatic肯定本段呈现的人类学研究，立场与“很容易驳倒”相反。本题在全文所讨论的这些论断范围内作判断，不把some抽离语境扩大到未提及的其他人类学主张。\n\n第14题\n答案：NO\n对应内容：NO — NO\n定位：第6段，第1句\n原文：In his book Debt, the first 5000 years, anthropologist David Graeber asserts that where instances of barter have occurred, it wasn’t as part of a purely barter economy, and money didn’t emerge from it—rather, barter emerged from money.\n译文：人类学家 David Graeber 在其著作《Debt, the first 5000 years》中指出：即使确实出现过物物交换，也不是发生在纯粹的物物交换经济中；并非货币起源于物物交换，恰恰相反，是物物交换产生于货币使用之后。\n定位：第6段，第7句\n原文：“No example of a barter economy, pure and simple, has ever been described, let alone the emergence from it of money; all available evidence suggests there has never been such a thing.”\n译文：“从来没有人描述过一个纯粹物物交换经济的实例，更不用说货币从中产生的过程；所有现有证据都表明，这种经济从未存在过。”\n解析：Graeber否定纯粹物物交换经济产生货币的说法，Humphrey同样指出没有这种经济及其产生货币的实例；两者相互支持，不能把Graeber承认货币之后的个别交换读成承认纯粹的前货币经济。"
    }
  ]
}
);
})(typeof window !== "undefined" ? window : globalThis);
