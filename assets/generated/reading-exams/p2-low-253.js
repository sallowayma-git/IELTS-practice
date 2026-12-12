(function registerReadingData(global) {
  'use strict';
  if (!global.__READING_EXAM_DATA__ || typeof global.__READING_EXAM_DATA__.register !== "function") {
    throw new Error("reading_registry_missing");
  }
  global.__READING_EXAM_DATA__.register("p2-low-253", {
  "schemaVersion": "ReadingExamSourceV1",
  "examId": "p2-low-253",
  "meta": {
    "title": "IQ Scores 智商分数",
    "titleZh": "智商分数",
    "category": "P2",
    "frequency": "low",
    "frequencyMonth": "2026-12",
    "difficultyScore": 4,
    "pdfFilename": "",
    "questionIntroHtml": "<h3>Questions</h3>"
  },
  "passage": {
    "blocks": [
      {
        "blockId": "passage-main",
        "kind": "html",
        "html": "<h2>READING PASSAGE 2</h2><h3>IQ Scores</h3><p class=\"passage-lead\"><em>How they are changing and what the changes signify</em></p><p><strong>A</strong> Studies from numerous countries suggest that IQ scores have been rising fast since at least the 1950s - enough to mean that someone with an IQ classed as average at that time could be labelled as having low intelligence today. However psychologists disagree about what the upward trend in scores really means. Some researchers argue that people are not getting more intelligent overall, but just getting better at a particular sort of problem solving. Others say they have found echoes of rising IQ scores in ‘real world’ measures of intelligence. To confuse things still more, there are hints that the trend may be about to grind to a halt.</p><p><strong>B</strong> James Flynn, a professor of political science, first showed that IQ scores were rising in the mid-1980s, and became famous after others dubbed the pattern he had observed the &#x27;Flynn effect’. In a landmark paper he made detailed comparisons across fourteen countries of trends in the results of tests that measure reasoning power. Overall, these showed a real growth in scores of up to 25 points in a generation. To find out more, Flynn went on to look at scores for each type of reasoning that IQ tests set out to measure, such as verbal, numerical and visuo-spatial. This last test category usually includes &#x27;Raven&#x27;s matrices&#x27; - sequential patterns with one piece missing. The candidate has to choose, from a set of alternatives, which shape to put in the empty space. When Flynn took a closer look at the scores, the pattern was clear. The strongest gains in almost every case were on Raven’s matrices and similar tests, while verbal and arithmetical scores showed more modest rises. Since presenting his original paper, Flynn has looked at data from further countries and found the same upward trend, with the same skills responsible for most of the increase.</p><p><strong>C</strong> Flynn feels that his eponymous effect is meaningful, but does not interpret it as evidence that people are becoming cleverer. ‘Our grandparents were not retarded and we are not geniuses,’ he says. ‘More likely we have simply developed the skills and habits of mind that make us better at solving abstract problems, and - just as importantly - we take such problems seriously.’ Flynn believes that demands on visuo-spatial abilities have grown because of TV, computers and cars, and also that in societies where intelligence has become something people focus on excessively, abstract problem-solving skills develop faster than other skills.</p><p><strong>D</strong> Others have different views about what might account for the increase in IQ scores. John Rust of the University of London suggests that it is not just an increase in visuo-spatial activities that is pushing up IQ scores. He believes that there are several factors, including the fact that, in more complex societies, people have to think harder to find solutions to problems they face. He also points out that if just one mind grasps a new concept, such as Einstein and the theory of relativity, it may then be easier for society in general to think in a more complex way. Others, such as experimental psychologist Robert Howard, argue that overall intelligence really has risen, helped by better nutrition, smaller families, wider access to education and other environmental changes.</p><p><strong>E</strong> Howard’s latest research has sent him on a different line of enquiry. Controversially, he now believes that the rise in IQ scores might have peaked in industrialised countries. To support this view, he cites data from Denmark. The Danish military still summons virtually all young men before a draft board to identify who is suitable to do military service. Since 1957, all 17-year-olds there have taken exactly the same qualifying IQ tests - including ones similar to Raven&#x27;s matrices. Candidates must also be able to answer verbal questions such as &#x27;Sun is to day as Moon is to ?&#x27; and number-series questions such as &#x27;2,3,5,8,?&#x27;. Results in these tests have been carefully analysed by Thomas Teasdale, a neuropsychologist. He found that during the 1960s and &#x27;70s, scores showed gains on a scale similar to those of other countries, but by the 1990s the rate of improvement had slowed right down to about one IQ point over the decade. Furthermore, the scores were improving only on the visuo-spatial questions; verbal and numerical performance was flattening out. Most intriguingly, however, scores from 1999 onwards show an overall downturn. One explanation might be that there is some absolute ceiling to people’s abilities to perform these tasks, no matter how much the prevailing culture encourages them. However, as Teasdale points out, if such a ceiling had been reached, the test results should show scores pushing against it rather than actually falling.</p><p><strong>F</strong> Flynn is keeping a close eye on the findings, but is not jumping to conclusions until data from other countries is available. However, he does wonder whether the conditions leading to dramatic improvements in mental ability disappear as societies become more prosperous. He points out that in human history, prosperity often led to decadence, and argues that the case of ancient Rome can be viewed as an illustration of this.</p><p>IQ score: a measure of human intelligence</p>"
      }
    ]
  },
  "questionGroups": [
    {
      "groupId": "group-1",
      "kind": "matching",
      "questionType": "matching_features",
      "interactionVariant": "option_mapping",
      "layoutVariant": "matching_grid",
      "questionIds": [
        "q1",
        "q2",
        "q3",
        "q4",
        "q5"
      ],
      "sourceTaskId": "task.owner.20261005.overnight.n094-n122.g01",
      "rules": {
        "optionReuse": "allowed",
        "occupiedOptionBehavior": "reuse",
        "responseOrder": "target-bound",
        "maxSelections": 1,
        "wordLimit": null
      },
      "bodyHtml": "<div class=\"group\"><h4>Questions 1–5</h4><p>Look at the following statements and the list of people. Match each statement with the correct person, A, B, C or D. You may use any letter more than once.</p><h5>Options</h5><p>Modern technology has influenced some aspects of human intelligence. <strong>1</strong> <select name=\"q1\" id=\"q1\" aria-label=\"Question 1\"><option value=\"\"></option><option value=\"A\">A</option><option value=\"B\">B</option><option value=\"C\">C</option><option value=\"D\">D</option></select></p><p>IQ scores may not have attained their natural limit. <strong>2</strong> <select name=\"q2\" id=\"q2\" aria-label=\"Question 2\"><option value=\"\"></option><option value=\"A\">A</option><option value=\"B\">B</option><option value=\"C\">C</option><option value=\"D\">D</option></select></p><p>Improved diet has a positive effect on mental powers. <strong>3</strong> <select name=\"q3\" id=\"q3\" aria-label=\"Question 3\"><option value=\"\"></option><option value=\"A\">A</option><option value=\"B\">B</option><option value=\"C\">C</option><option value=\"D\">D</option></select></p><p>Exceptional individuals can have an impact on collective intelligence. <strong>4</strong> <select name=\"q4\" id=\"q4\" aria-label=\"Question 4\"><option value=\"\"></option><option value=\"A\">A</option><option value=\"B\">B</option><option value=\"C\">C</option><option value=\"D\">D</option></select></p><p>As societies become more sophisticated the need for problem-solving skills increases. <strong>5</strong> <select name=\"q5\" id=\"q5\" aria-label=\"Question 5\"><option value=\"\"></option><option value=\"A\">A</option><option value=\"B\">B</option><option value=\"C\">C</option><option value=\"D\">D</option></select></p><div class=\"options-pool\"><p>A. James Flynn</p><p>B. John Rust</p><p>C. Robert Howard</p><p>D. Thomas Teasdale</p></div></div>",
      "allowOptionReuse": true
    },
    {
      "groupId": "group-2",
      "kind": "matching",
      "questionType": "matching_information",
      "interactionVariant": "option_mapping",
      "layoutVariant": "matching_grid",
      "questionIds": [
        "q6",
        "q7",
        "q8",
        "q9"
      ],
      "sourceTaskId": "task.owner.20261005.overnight.n094-n122.g02",
      "rules": {
        "optionReuse": "allowed",
        "occupiedOptionBehavior": "reuse",
        "responseOrder": "target-bound",
        "maxSelections": 1,
        "wordLimit": null
      },
      "bodyHtml": "<div class=\"group\"><h4>Questions 6–9</h4><p>The text has six paragraphs, A–F. Which paragraph contains the following information?</p><h5>Paragraphs</h5><p>an account of a selection procedure involving a particular group of people <strong>6</strong> <select name=\"q6\" id=\"q6\" aria-label=\"Question 6\"><option value=\"\"></option><option value=\"A\">A</option><option value=\"B\">B</option><option value=\"C\">C</option><option value=\"D\">D</option><option value=\"E\">E</option><option value=\"F\">F</option></select></p><p>a description of one component of a visuo-spatial test <strong>7</strong> <select name=\"q7\" id=\"q7\" aria-label=\"Question 7\"><option value=\"\"></option><option value=\"A\">A</option><option value=\"B\">B</option><option value=\"C\">C</option><option value=\"D\">D</option><option value=\"E\">E</option><option value=\"F\">F</option></select></p><p>an overview of the different interpretations of IQ score trends <strong>8</strong> <select name=\"q8\" id=\"q8\" aria-label=\"Question 8\"><option value=\"\"></option><option value=\"A\">A</option><option value=\"B\">B</option><option value=\"C\">C</option><option value=\"D\">D</option><option value=\"E\">E</option><option value=\"F\">F</option></select></p><p>an example of the negative effect affluence may have on IQ trends <strong>9</strong> <select name=\"q9\" id=\"q9\" aria-label=\"Question 9\"><option value=\"\"></option><option value=\"A\">A</option><option value=\"B\">B</option><option value=\"C\">C</option><option value=\"D\">D</option><option value=\"E\">E</option><option value=\"F\">F</option></select></p><div class=\"options-pool\"><p>A. Paragraph A</p><p>B. Paragraph B</p><p>C. Paragraph C</p><p>D. Paragraph D</p><p>E. Paragraph E</p><p>F. Paragraph F</p></div></div>",
      "allowOptionReuse": true
    },
    {
      "groupId": "group-3",
      "kind": "summary_completion",
      "questionType": "summary_completion",
      "interactionVariant": "text_entry",
      "layoutVariant": "prose",
      "questionIds": [
        "q10",
        "q11",
        "q12",
        "q13"
      ],
      "sourceTaskId": "task.owner.20261005.overnight.n094-n122.g03",
      "rules": {
        "optionReuse": "not-applicable",
        "occupiedOptionBehavior": "not-applicable",
        "responseOrder": "not-applicable",
        "maxSelections": null,
        "wordLimit": {
          "maxWords": 2,
          "allowNumber": true,
          "sourceText": "Complete the summary below. Choose NO MORE THAN TWO WORDS AND/OR A NUMBER from the passage for each answer."
        },
        "normalization": {
          "unicode": "NFKC",
          "caseSensitive": false,
          "trim": true,
          "collapseWhitespace": true,
          "hyphenPolicy": "equivalent",
          "apostrophePolicy": "equivalent"
        }
      },
      "bodyHtml": "<div class=\"group\"><h4>Questions 10–13</h4><p>Complete the summary. Write NO MORE THAN TWO WORDS AND/OR A NUMBER from the text for each answer.</p><h5>James Flynn</h5><p>During the<strong>10</strong> <input type=\"text\" name=\"q10\" id=\"q10\" aria-label=\"Question 10\" autocomplete=\"off\">, James Flynn conducted research showing that IQ scores were increasing. Flynn then analysed specific kinds of reasoning ability separately. He found that tests called<strong>11</strong> <input type=\"text\" name=\"q11\" id=\"q11\" aria-label=\"Question 11\" autocomplete=\"off\">, which measured visuo-spatial skills, accounted for the biggest score increases, whereas scores in numerical and<strong>12</strong> <input type=\"text\" name=\"q12\" id=\"q12\" aria-label=\"Question 12\" autocomplete=\"off\"> components rose less steeply. Results from research in other<strong>13</strong> <input type=\"text\" name=\"q13\" id=\"q13\" aria-label=\"Question 13\" autocomplete=\"off\">, which Flynn has examined more recently, are consistent with his earlier findings.</p></div>",
      "allowOptionReuse": false
    }
  ],
  "answerKey": {
    "q1": "A",
    "q2": "D",
    "q3": "C",
    "q4": "B",
    "q5": "B",
    "q6": "E",
    "q7": "B",
    "q8": "A",
    "q9": "F",
    "q10": [
      "mid-1980s",
      "mid 1980s"
    ],
    "q11": [
      "Raven's matrices",
      "Raven’s matrices"
    ],
    "q12": "verbal",
    "q13": "countries"
  },
  "questionOrder": [
    "q1",
    "q2",
    "q3",
    "q4",
    "q5",
    "q6",
    "q7",
    "q8",
    "q9",
    "q10",
    "q11",
    "q12",
    "q13"
  ],
  "questionDisplayMap": {
    "q1": "1",
    "q2": "2",
    "q3": "3",
    "q4": "4",
    "q5": "5",
    "q6": "6",
    "q7": "7",
    "q8": "8",
    "q9": "9",
    "q10": "10",
    "q11": "11",
    "q12": "12",
    "q13": "13"
  },
  "sourceRefs": {
    "passageRelease": {
      "passageId": "passage.owner.20261005.overnight.n094-n122",
      "month": "2026-12",
      "htmlSha256": "be8b3aa9f13c0a48d30f3ebdf5269010e5bbbdae20fc00adacb75b6f8b1ed899",
      "source": {
        "packageId": "package.owner.20261005.overnight.n094-n122",
        "contentVersion": "1.0.0-owner-overnight-e3eeade4df0d.instructions-20261007-r1.a0511bf5e4565f63bc848bd0e96eafc198d55522a1b000ea7326494e23c3fce0.official-instructions-20261007-r2.6f538f71b7a3bc748a681d635429604215a05fa208386b878247c9e00f3f806f",
        "partId": "part.owner.20261005.overnight.n094-n122",
        "sourcePackageSha256": "e3eeade4df0d6a1eca229ae47329d2040f5d574210c640216058fcd82db32352"
      },
      "semanticSha256": "92da3a4d40311d127249c2f30cb39f6f924af5abc5ac5d999d0876c322254082"
    }
  },
  "audit": {
    "matchStatus": "source-import",
    "notes": "Imported from the supplied December release, including its bound full Chinese translation and per-question reviews."
  }
}
);
})(typeof window !== "undefined" ? window : globalThis);
