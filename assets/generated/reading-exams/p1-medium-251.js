(function registerReadingExamData(global) {
  'use strict';
  if (!global.__READING_EXAM_DATA__ || typeof global.__READING_EXAM_DATA__.register !== "function") {
    throw new Error("reading_exam_registry_missing");
  }
  global.__READING_EXAM_DATA__.register("p1-medium-251", {
  "schemaVersion": "ReadingExamSourceV1",
  "examId": "p1-medium-251",
  "meta": {
    "title": "Learning by example 动物学习",
    "category": "P1",
    "frequency": "low",
    "frequencyMonth": "2026-12",
    "questionIntroHtml": "<h3>Questions</h3>"
  },
  "passage": {
    "blocks": [
      {
        "blockId": "passage-main",
        "kind": "html",
        "html": "<h2>READING PASSAGE 1</h2><h3>Learning by example</h3><p class=\"passage-lead\"><em>evidence from studies of rats and birds</em></p><p><strong>A</strong> The best known model of animal learning behaviour is probably the so-called classical model associated with the Russian scientist Pavlov. The key features of this model are stimulus, outcome and repetition. Pavlov demonstrated that animals could be trained to associate a sensory stimulus with a particular outcome, even where no natural association exists. In one famous experiment, dogs learned to associate the sound of a bell with the expectation of food. Subsequent models, such as the ‘operant conditioning’ model, also involved observing animals in isolation. Recently, however, behavioural research has focused on how animals are equipped to learn in social settings. And interest in the concept of role modelling, already a popular notion for guiding child development, has spread to other species.</p><p><strong>B</strong> Heyes and Galef (1996) have compiled some very interesting and accessible papers on social learning in mammals. One of these papers starts with an account of a school field trip to Israel. In a pine forest there, many pine cones were discovered which had been stripped to the central core. So an investigation was started which had no weighty theoretical intent, but was directed initially at finding out what were eating the nutritious pine seeds, and how they managed to get them out of the cones. The culprit proved to be the versatile and athletic black rat. The forest-dwelling rat used a standard technique, biting off each cone scale in sequence, from base to tip, following the spiral growth pattern of the cone.</p><p><strong>C</strong> The investigation was then broadened, with the aim of determining how the rat acquires such a skill. Urban black rats were found to lack the skill, and were unable to learn it even when they were housed with experienced cone strippers, such as those found in Israel. However, infants of urban mothers who were fostered to forest mothers acquired the skill, whereas infants of forest mothers fostered by urban mothers did not. Clearly, the skill is not inherited, but has to be taught.</p><p><strong>D</strong> Further elegant experiments showed that naive adult urban rats can develop the skill if they are provided with cones from which the first complete spiral of scales has been removed, rather as people can deduce how to use a new photocopier once they have been shown how to switch it on. In the case of forest rats, mothers supply their infants with cones which they have partially stripped, thereby providing the key for acquiring the complete stripping skill.</p><p><strong>E</strong> We might conclude that this is a good example of adaptive learning, but how economical is it? The researchers went on to determine this by measuring the oxygen uptake of a rat stripping a cone. The rat was placed in a metabolic chamber so that the amount of energy used in the cone-stripping operation could be calculated. This was then compared with the energy benefit of the pine seeds, as measured by a machine known as a calorimeter. The rat&#x27;s energy expenditure proved to be less than 10% of the energetic value of the cone – an acceptable profit margin.</p><p><strong>F</strong> A paper by Bednekoff and Balda (1996) provides another example of the adaptiveness of social learning, this time in birds. It concerns the seed caching behaviour of two birds: Clark&#x27;s Nutcracker (Nucifraga columbiana) and the Mexican Jay (Aphelocoma ultramarina). The former is a specialist, caching 30,000 or so seeds in scattered locations, from where it recovers them over the winter months. The Mexican Jay also caches food, but is not nearly as dependent on this as the Nutcracker. The two species also differ in their social structure, the Nutcracker being rather solitary, while the Jay forages in social groups.</p><p><strong>G</strong> An experiment was conducted to discover not just whether a bird can remember where it hid a seed itself, but also if it can remember where it saw another bird hide a seed. The design of the experiment is slightly comical, with a cacher bird wandering about a room with lots of holes in the floor and hiding food in some of them, while watched by an observer bird perched in a cage. Two days later, cachers and observers are tested for their discovery rate against an estimated random performance. In the role of cacher, not only the Nutcracker but also the less specialised Jay performed above the rate of chance. More surprisingly, however, Jay observers were as successful as Jay cachers, whereas Nutcracker observers did no better than chance. So it seems that, whereas the Nutcracker is highly adapted for remembering where it hid its own seed, the gregarious Mexican Jay is more adept than the Nutcracker at remembering, and so exploiting, the caches of other birds.</p><p>caching: storing</p>"
      }
    ]
  },
  "questionGroups": [
    {
      "groupId": "group-1",
      "kind": "matching",
      "questionIds": [
        "q1",
        "q2",
        "q3",
        "q4"
      ],
      "bodyHtml": "<div class=\"group\"><h4>Questions 1–4</h4><p>The text has seven paragraphs, A–G. Which paragraph contains the following information?</p><h5>Paragraphs</h5><div class=\"question-item\" id=\"q1-anchor\"><p><strong>1</strong> a comparison between learning in rats and learning in humans <span class=\"match-dropzone dropzone\" data-question=\"q1\" aria-label=\"Question 1\"></span></p></div><div class=\"question-item\" id=\"q2-anchor\"><p><strong>2</strong> an explanation of what initially prompted a research project <span class=\"match-dropzone dropzone\" data-question=\"q2\" aria-label=\"Question 2\"></span></p></div><div class=\"question-item\" id=\"q3-anchor\"><p><strong>3</strong> an overview of research into learning behaviour in animals <span class=\"match-dropzone dropzone\" data-question=\"q3\" aria-label=\"Question 3\"></span></p></div><div class=\"question-item\" id=\"q4-anchor\"><p><strong>4</strong> an analysis of cost-effectiveness <span class=\"match-dropzone dropzone\" data-question=\"q4\" aria-label=\"Question 4\"></span></p></div><div class=\"options-pool\"><div class=\"pool-items\"><div class=\"drag-item\" draggable=\"true\" data-option=\"A\">A. Paragraph A</div><div class=\"drag-item\" draggable=\"true\" data-option=\"B\">B. Paragraph B</div><div class=\"drag-item\" draggable=\"true\" data-option=\"C\">C. Paragraph C</div><div class=\"drag-item\" draggable=\"true\" data-option=\"D\">D. Paragraph D</div><div class=\"drag-item\" draggable=\"true\" data-option=\"E\">E. Paragraph E</div><div class=\"drag-item\" draggable=\"true\" data-option=\"F\">F. Paragraph F</div><div class=\"drag-item\" draggable=\"true\" data-option=\"G\">G. Paragraph G</div></div></div></div>",
      "sourceTaskId": "task.b009.p1-069.matching-info.q01-04",
      "allowOptionReuse": false
    },
    {
      "groupId": "group-2",
      "kind": "true_false_not_given",
      "questionIds": [
        "q5",
        "q6",
        "q7",
        "q8",
        "q9"
      ],
      "bodyHtml": "<div class=\"group\"><h4>Questions 5–9</h4><p>Choose TRUE if the statement agrees with the information given in the text, choose FALSE if the statement contradicts the information, or choose NOT GIVEN if there is no information on this.</p><div class=\"question-item\" id=\"q5-anchor\"><p><strong>5</strong> The purpose of the field trip to Israel was to investigate the feeding habits of the black rat.</p><div class=\"options\"><label class=\"mc-option\"><input type=\"radio\" name=\"q5\" value=\"TRUE\"> <span>TRUE</span></label><label class=\"mc-option\"><input type=\"radio\" name=\"q5\" value=\"FALSE\"> <span>FALSE</span></label><label class=\"mc-option\"><input type=\"radio\" name=\"q5\" value=\"NOT GIVEN\"> <span>NOT GIVEN</span></label></div></div><div class=\"question-item\" id=\"q6-anchor\"><p><strong>6</strong> Pine cones are the main source of food for forest rats in Israel.</p><div class=\"options\"><label class=\"mc-option\"><input type=\"radio\" name=\"q6\" value=\"TRUE\"> <span>TRUE</span></label><label class=\"mc-option\"><input type=\"radio\" name=\"q6\" value=\"FALSE\"> <span>FALSE</span></label><label class=\"mc-option\"><input type=\"radio\" name=\"q6\" value=\"NOT GIVEN\"> <span>NOT GIVEN</span></label></div></div><div class=\"question-item\" id=\"q7-anchor\"><p><strong>7</strong> The forest rats in Israel had a fixed method of peeling pine cones.</p><div class=\"options\"><label class=\"mc-option\"><input type=\"radio\" name=\"q7\" value=\"TRUE\"> <span>TRUE</span></label><label class=\"mc-option\"><input type=\"radio\" name=\"q7\" value=\"FALSE\"> <span>FALSE</span></label><label class=\"mc-option\"><input type=\"radio\" name=\"q7\" value=\"NOT GIVEN\"> <span>NOT GIVEN</span></label></div></div><div class=\"question-item\" id=\"q8-anchor\"><p><strong>8</strong> Forest rats know instinctively how to peel pine cones.</p><div class=\"options\"><label class=\"mc-option\"><input type=\"radio\" name=\"q8\" value=\"TRUE\"> <span>TRUE</span></label><label class=\"mc-option\"><input type=\"radio\" name=\"q8\" value=\"FALSE\"> <span>FALSE</span></label><label class=\"mc-option\"><input type=\"radio\" name=\"q8\" value=\"NOT GIVEN\"> <span>NOT GIVEN</span></label></div></div><div class=\"question-item\" id=\"q9-anchor\"><p><strong>9</strong> In extracting pine seeds from the cones, rats use only a small proportion of the energy they gain from eating them.</p><div class=\"options\"><label class=\"mc-option\"><input type=\"radio\" name=\"q9\" value=\"TRUE\"> <span>TRUE</span></label><label class=\"mc-option\"><input type=\"radio\" name=\"q9\" value=\"FALSE\"> <span>FALSE</span></label><label class=\"mc-option\"><input type=\"radio\" name=\"q9\" value=\"NOT GIVEN\"> <span>NOT GIVEN</span></label></div></div></div>",
      "sourceTaskId": "task.b009.p1-069.tfng.q05-09"
    },
    {
      "groupId": "group-3",
      "kind": "matching",
      "questionIds": [
        "q10",
        "q11",
        "q12",
        "q13"
      ],
      "bodyHtml": "<div class=\"group\"><h4>Questions 10–13</h4><p>Complete the summary using the list of words. Choose the correct answer and move it into the gap.</p><h5>Clark’s Nutcracker and the Mexican Jay</h5><div class=\"question-item\" id=\"q10-anchor\"><p><strong>10</strong> Clark’s Nutcracker and the Mexican Jay are two species of bird which store seeds in various places for use in winter. The Jay relies <span class=\"match-dropzone dropzone\" data-question=\"q10\" aria-label=\"Question 10\"></span> on this habit, and is more <span class=\"match-dropzone dropzone\" data-question=\"q11\" aria-label=\"Question 11\"></span> in its feeding habits. During an experiment, one bird stored seeds while another <span class=\"match-dropzone dropzone\" data-question=\"q12\" aria-label=\"Question 12\"></span>. Of the two species, the <span class=\"match-dropzone dropzone\" data-question=\"q13\" aria-label=\"Question 13\"></span> was consistently more able to find seeds which had been stored by other birds.</p></div><div class=\"options-pool\"><div class=\"pool-items\"><div class=\"drag-item\" draggable=\"true\" data-option=\"A\">A. equally</div><div class=\"drag-item\" draggable=\"true\" data-option=\"B\">B. Nutcracker</div><div class=\"drag-item\" draggable=\"true\" data-option=\"C\">C. dependent</div><div class=\"drag-item\" draggable=\"true\" data-option=\"D\">D. watched</div><div class=\"drag-item\" draggable=\"true\" data-option=\"E\">E. solitary</div><div class=\"drag-item\" draggable=\"true\" data-option=\"F\">F. observer</div><div class=\"drag-item\" draggable=\"true\" data-option=\"G\">G. less</div><div class=\"drag-item\" draggable=\"true\" data-option=\"H\">H. social</div><div class=\"drag-item\" draggable=\"true\" data-option=\"I\">I. Jay</div><div class=\"drag-item\" draggable=\"true\" data-option=\"J\">J. more</div></div></div></div>",
      "sourceTaskId": "task.b009.p1-069.summary-options.q10-13",
      "allowOptionReuse": false
    }
  ],
  "answerKey": {
    "q1": "D",
    "q2": "B",
    "q3": "A",
    "q4": "E",
    "q5": "FALSE",
    "q6": "NOT GIVEN",
    "q7": "TRUE",
    "q8": "FALSE",
    "q9": "TRUE",
    "q10": "G",
    "q11": "H",
    "q12": "D",
    "q13": "I"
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
    "html": "PASSAGE-by-ZYZ-IELTS-Reading-2026-10-01-r1.html",
    "passageId": "passage.b009.p1-069.learning-by-example-evidence-from-studies-of-rats-and-birds",
    "month": "2026-10",
    "decodedPayloadSha256": "b5bf152d0bca9528ad9ccbfa5199858de9bd32064bc0aa0f1bfb9bf0b8818469",
    "package": {
      "packageId": "package.b009.p1-069.learning-by-example-rats-birds.v2",
      "contentVersion": "1.0.1-two-article-docx-20260922-r1",
      "partId": "part.b009.p1-069",
      "sourcePackageSha256": "241c812224790b2e7a87ac0504583ea0e6db761da902e016693c18f97edb63e6"
    },
    "sourceFiles": [
      {
        "filename": "P1 - Learning by example.docx",
        "sha256": "711a0475d97852ed38c7a1c6d260b3010b5b1171acb0ec0b42d9ecc4ea27930a",
        "role": "combined",
        "authority": "user-designated"
      },
      {
        "filename": "P1 - Learning by example.pdf",
        "sha256": "e7775de5bdea6acc392852994a23ebf6aa35a4e8fe93fc74508f394a8c6a5f59",
        "role": "crosscheck",
        "authority": "user-designated"
      }
    ],
    "passageRelease": {
      "passageId": "passage.b009.p1-069.learning-by-example-evidence-from-studies-of-rats-and-birds",
      "month": "2026-12",
      "htmlSha256": "be8b3aa9f13c0a48d30f3ebdf5269010e5bbbdae20fc00adacb75b6f8b1ed899",
      "source": {
        "packageId": "package.b009.p1-069.learning-by-example-rats-birds.v2",
        "contentVersion": "1.0.1-two-article-docx-20260922-r1.instructions-20261007-r1.447b0d254645bd647f207e137cde91ba04c4b418ae983d8f92ae6234938324c5.official-instructions-20261007-r2.b3f8a8648637cf2bdbb285fbb8ef35250d1021003cf9203e8bb0ca55e52bc728",
        "partId": "part.b009.p1-069",
        "sourcePackageSha256": "241c812224790b2e7a87ac0504583ea0e6db761da902e016693c18f97edb63e6"
      },
      "semanticSha256": "a1e6649bb83ef47fb54138e899a8ee8aef5b279f1f6c197a95b7937aaa783493"
    }
  },
  "audit": {
    "matchStatus": "imported",
    "notes": "Adapted from user-designated inline ZYZ source; original display numbering retained."
  }
}
  );
})(typeof window !== "undefined" ? window : globalThis);
