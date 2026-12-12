(function registerReadingExamData(global) {
  'use strict';
  if (!global.__READING_EXAM_DATA__ || typeof global.__READING_EXAM_DATA__.register !== "function") {
    throw new Error("reading_exam_registry_missing");
  }
  global.__READING_EXAM_DATA__.register("p3-high-161", {
  "schemaVersion": "ReadingExamSourceV1",
  "examId": "p3-high-161",
  "meta": {
    "title": "Insect-inspired robots 昆虫机器人",
    "category": "P3",
    "frequency": "high",
    "pdfFilename": "70. P3 - Insect-inspired robots 昆虫机器人【高】.pdf",
    "legacyPath": "睡着过项目组/2. 所有文章(11.20)[192篇]/70. P3 - Insect-inspired robots 昆虫机器人【高】/",
    "legacyFilename": "70. P3 - Insect-inspired robots 昆虫机器人【高】.html",
    "questionIntroHtml": "<h3>Questions</h3>",
    "frequencyMonth": "2026-12"
  },
  "passage": {
    "blocks": [
      {
        "blockId": "passage-main",
        "kind": "html",
        "html": "<h2>READING PASSAGE 3</h2>\n            <p>You should spend about 20 minutes on Questions 27–40, which are based on Reading Passage 3 below.</p>\n            \n            <h3>Insect-inspired robots</h3>\n            <h4>A recent conference reports on developments in biorobotics</h4>\n            \n            <p><strong>A</strong> A tiny insect navigates its way across featureless salt-pans. A cockroach successfully works out how to scramble over an obstacle. The mantis shrimp scans its aquatic world through hyperspectral eyes. Using the most basic of equipment and brains tinier than a pin-head, insects constantly solve complex problems of movement, vision and navigation – processing data that would challenge a super-computer. How they do it is driving one of the most exciting new fields of technology – biomimetics and biorobotics, the imitation of insect systems to control man-made machines. Delegates at a recent conference presented some outcomes of their work in this area.</p>\n            <p><strong>B</strong> Dr Alex Zelinsky suggested that the method by which wasps use landmarks to find their way back to the nest may one day be part of a system for navigating cars that know where to go. A research team led by Dr Zelinsky has shown that a robot can navigate its way among 50 different landmarks by recognising them individually using a panoramic camera. \"The inspiration came from biology, where wasps use a practical method turn back and look to orient themselves as they emerge from their nest. By flying to and fro, they look at the wasp nest from different angles and perspectives so they can recognise it again,” he explained. The robot's panoramic camera logs the surrounding area and its key landmarks, which are then stored in its computer according to how reliable they are as navigational aids. The landmarks are then scaled, from small to large, so that the robot can recognise whether it is getting closer to or further away from them. Their location is built into a map in its mind, which operates at different scales and instructs the robot whether to turn left or right at a particular mark. The technology provides a general way for a machine to navigate an unknown landscape.</p>\n            <p><strong>C</strong> For three decades, Professor Ruediger Wehner has journeyed from Switzerland to the Sahara Desert where Cataglyphis, a tiny ant with a brain weighing just 0.1 mg, performs acts of navigational genius when it leaves its nest, forages for food and returns successfully. Cataglyphis uses polarised light, caused when air molecules scatter light, to orient and steer itself. Wehner's team found that the ant has a set of specialised photoreceptors along the upper rim of its eyes that detect polarised light, while other receptors perform different navigational tasks. As the sun moves, the ant notes its direction each time it leaves the nest and updates its internal compass. Using other eye receptors it stores a snapshot image of landmarks close to the nest entrance in its eyes and compares this with what it sees as it returns. The ant also has a way of measuring distance travelled, while a path integrator periodically informs the ant of its current position relative to its point of departure. Rather than integrate all the information it receives in its brain, the ant actually performs a number of complex calculations in different organs. Like a super-computer, the ant has many separate sub-routines going on simultaneously. Using the ant's ability to steer by polarised light and to store and reuse landscape images, Wehner and colleagues have built “Sahabot,” a small vehicle that uses polarisers and a CCD camera to store 360° images of its surroundings. It navigates by using polarised sunlight and comparing the current images of landmarks to the ones in its memory.</p>\n            <p><strong>D</strong> Professor Robert Michelson had a different desert challenge – to design a flying robot that can not only navigate but also stay aloft and hover in the thin atmosphere of Mars. Drawing inspiration from insect flight, he has gone beyond nature to devise a completely new concept for a flying machine. The “Entomopter” is a sort of double-ended dragonfly whose wings beat reciprocally. Michelson says that the flapping-wing design gives the craft unusually high lift compared with a fixed-wing flyer, enabling it to fly slowly or hover in the thin Martian air – whereas a fixed-wing craft would have to move at more than 400 km/h and could not stop to explore.</p>\n            <p><strong>E</strong> Engineer Roger Quinn and entomologist Professor Roy Ritzmann are taking their inspiration from cockroaches. According to Quinn and Ritzmann, the ability of cockroaches to run very fast over rough terrain may one day give rise to a completely new all-terrain vehicle with six legs, or maybe even wheel-like legs called “whegs.” The key to the cockroach's remarkable cross-country performance lies partly in the fact that its legs do a lot of the thinking without having to consult the brain. Quinn and Ritzmann are drawing on cockroach skills to create robotic walkers and control strategies that capture the remarkable capacity of these insects to traverse complex terrain and navigate safely toward goals while avoiding obstacles. The team has already designed a series of robots that run on six legs or on whegs, enabling them to handle surprisingly rugged terrain.</p>\n            <p><strong>F</strong> International experts believe there are tremendous opportunities in biorobotics. However, delegates at the conference had differing visions for the future of the science. While some were concerned that the initial applications of biorobotics may be military, others, such as Dr Barbara Webb, predicted swarms of tiny, cheap, insect-like robots as society's cleaners and collectors. Sonja Kleinlogel hoped the study of the hyperspectral eyes of the mantis shrimp might yield remote sensors that can watch over the environmental health of our oceans. Several delegates were concerned about the ethical implications of biorobotics and urged that close attention be paid to this as the science and technologies develop.</p>\n            \n            <div class=\"empty-space\"></div>\n        </section>\n        \n        <div id=\"divider\"></div>"
      }
    ]
  },
  "questionGroups": [
    {
      "groupId": "group-1",
      "kind": "table_completion",
      "questionIds": [
        "q1",
        "q2",
        "q3",
        "q4",
        "q5",
        "q6"
      ],
      "bodyHtml": "<div class=\"group\" id=\"q1-2-3-4-5-6-anchor\">\n                <h4>Questions 27–32</h4>\n                <p>Reading Passage 3 has six sections, <strong>A–F</strong>.</p>\n                <p>Which section contains the following information?</p>\n                <p><em>Write the correct letter, <strong>A–F</strong>, in the table below.</em></p>\n                <div style=\"overflow-x: auto;\">\n                    <table class=\"matching-table\">\n                        <thead>\n                            <tr>\n                                <th style=\"min-width: 250px;\">Information</th>\n                                <th>A</th><th>B</th><th>C</th><th>D</th><th>E</th><th>F</th>\n                            </tr>\n                        </thead>\n                        <tbody>\n                            <tr>\n                                <td><strong>27</strong> positive and negative possibilities for the use of insect-inspired robots</td>\n                                <td><input type=\"radio\" name=\"q1\" value=\"A\"></td><td><input type=\"radio\" name=\"q1\" value=\"B\"></td><td><input type=\"radio\" name=\"q1\" value=\"C\"></td><td><input type=\"radio\" name=\"q1\" value=\"D\"></td><td><input type=\"radio\" name=\"q1\" value=\"E\"></td><td><input type=\"radio\" name=\"q1\" value=\"F\"></td>\n                            </tr>\n                            <tr>\n                                <td><strong>28</strong> how perceived size is used as an aid to navigation</td>\n                                <td><input type=\"radio\" name=\"q2\" value=\"A\"></td><td><input type=\"radio\" name=\"q2\" value=\"B\"></td><td><input type=\"radio\" name=\"q2\" value=\"C\"></td><td><input type=\"radio\" name=\"q2\" value=\"D\"></td><td><input type=\"radio\" name=\"q2\" value=\"E\"></td><td><input type=\"radio\" name=\"q2\" value=\"F\"></td>\n                            </tr>\n                            <tr>\n                                <td><strong>29</strong> an example of decision-making taking place in the limbs</td>\n                                <td><input type=\"radio\" name=\"q3\" value=\"A\"></td><td><input type=\"radio\" name=\"q3\" value=\"B\"></td><td><input type=\"radio\" name=\"q3\" value=\"C\"></td><td><input type=\"radio\" name=\"q3\" value=\"D\"></td><td><input type=\"radio\" name=\"q3\" value=\"E\"></td><td><input type=\"radio\" name=\"q3\" value=\"F\"></td>\n                            </tr>\n                            <tr>\n                                <td><strong>30</strong> a description of a potential aid in space exploration</td>\n                                <td><input type=\"radio\" name=\"q4\" value=\"A\"></td><td><input type=\"radio\" name=\"q4\" value=\"B\"></td><td><input type=\"radio\" name=\"q4\" value=\"C\"></td><td><input type=\"radio\" name=\"q4\" value=\"D\"></td><td><input type=\"radio\" name=\"q4\" value=\"E\"></td><td><input type=\"radio\" name=\"q4\" value=\"F\"></td>\n                            </tr>\n                             <tr>\n                                <td><strong>31</strong> the range of skills that have inspired biorobotics</td>\n                                <td><input type=\"radio\" name=\"q5\" value=\"A\"></td><td><input type=\"radio\" name=\"q5\" value=\"B\"></td><td><input type=\"radio\" name=\"q5\" value=\"C\"></td><td><input type=\"radio\" name=\"q5\" value=\"D\"></td><td><input type=\"radio\" name=\"q5\" value=\"E\"></td><td><input type=\"radio\" name=\"q5\" value=\"F\"></td>\n                            </tr>\n                             <tr>\n                                <td><strong>32</strong> how a variety of navigational methods operate at the same time</td>\n                                <td><input type=\"radio\" name=\"q6\" value=\"A\"></td><td><input type=\"radio\" name=\"q6\" value=\"B\"></td><td><input type=\"radio\" name=\"q6\" value=\"C\"></td><td><input type=\"radio\" name=\"q6\" value=\"D\"></td><td><input type=\"radio\" name=\"q6\" value=\"E\"></td><td><input type=\"radio\" name=\"q6\" value=\"F\"></td>\n                            </tr>\n                        </tbody>\n                    </table>\n                </div>\n            </div>",
      "leadHtml": "<h3>Questions</h3>"
    },
    {
      "groupId": "group-2",
      "kind": "sentence_completion",
      "questionIds": [
        "q7",
        "q8",
        "q9",
        "q10"
      ],
      "bodyHtml": "<div class=\"group\" id=\"q7-8-9-10-anchor\">\n                <h4>Questions 33–36</h4>\n                <p>Answer the questions below.</p>\n                <p>Choose <strong>NO MORE THAN THREE WORDS</strong> from the passage for each answer.</p>\n                <div class=\"short-answer-q\">\n                    <p><strong>33</strong> Which creature sees particularly well under water?</p>\n                    <input type=\"text\" id=\"q33_input\" name=\"q7\">\n                </div>\n                <div class=\"short-answer-q\">\n                    <p><strong>34</strong> In addition to a computer, what technical equipment is fitted in Dr Zelinsky's robot?</p>\n                    <input type=\"text\" id=\"q34_input\" name=\"q8\">\n                </div>\n                <div class=\"short-answer-q\">\n                    <p><strong>35</strong> Where is the Cataglyphis ant found?</p>\n                    <input type=\"text\" id=\"q35_input\" name=\"q9\">\n                </div>\n                <div class=\"short-answer-q\">\n                    <p><strong>36</strong> What atmospheric effect helps the Cataglyphis ant to know its direction?</p>\n                    <input type=\"text\" id=\"q36_input\" name=\"q10\">\n                </div>\n            </div>"
    },
    {
      "groupId": "group-3",
      "kind": "table_completion",
      "questionIds": [
        "q11",
        "q12",
        "q13",
        "q14"
      ],
      "bodyHtml": "<div class=\"group\" id=\"q11-12-13-14-anchor\">\n                 <h4>Questions 37–40</h4>\n                <p>Look at the following people (Questions 37–40) and the list of robots below.</p>\n                <p>Match each person or people with the correct robot, <strong>A–G</strong>.</p>\n                \n                 <div class=\"group\" style=\"background:var(--bg); padding: 12px; font-size: 0.9em;\">\n                    <strong>List of Robots</strong><br>\n                    <strong>A</strong> a robot that makes use of light as well as stored images for navigational purposes<br>\n                    <strong>B</strong> a robot that can contribute to environmental health<br>\n                    <strong>C</strong> a robot that can move over difficult surfaces<br>\n                    <strong>D</strong> a robot that categorises information from the environment according to its usefulness<br>\n                    <strong>E</strong> a robot that can be used to clean surfaces and collect rubbish<br>\n                    <strong>F</strong> a robot that has improved on the ability of the insect on which it is based<br>\n                    <strong>G</strong> a robot that can replace soldiers in war\n                </div>\n                \n                <table class=\"matching-table\">\n                    <thead>\n                        <tr>\n                            <th>Person / People</th>\n                            <th>A</th><th>B</th><th>C</th><th>D</th><th>E</th><th>F</th><th>G</th>\n                        </tr>\n                    </thead>\n                    <tbody>\n                        <tr>\n                            <td><strong>37</strong> Dr Alex Zelinsky</td>\n                            <td><input type=\"radio\" name=\"q11\" value=\"A\"></td><td><input type=\"radio\" name=\"q11\" value=\"B\"></td><td><input type=\"radio\" name=\"q11\" value=\"C\"></td><td><input type=\"radio\" name=\"q11\" value=\"D\"></td><td><input type=\"radio\" name=\"q11\" value=\"E\"></td><td><input type=\"radio\" name=\"q11\" value=\"F\"></td><td><input type=\"radio\" name=\"q11\" value=\"G\"></td>\n                        </tr>\n                        <tr>\n                            <td><strong>38</strong> Professor Ruediger Wehner</td>\n                           <td><input type=\"radio\" name=\"q12\" value=\"A\"></td><td><input type=\"radio\" name=\"q12\" value=\"B\"></td><td><input type=\"radio\" name=\"q12\" value=\"C\"></td><td><input type=\"radio\" name=\"q12\" value=\"D\"></td><td><input type=\"radio\" name=\"q12\" value=\"E\"></td><td><input type=\"radio\" name=\"q12\" value=\"F\"></td><td><input type=\"radio\" name=\"q12\" value=\"G\"></td>\n                        </tr>\n                        <tr>\n                            <td><strong>39</strong> Professor Robert Michelson</td>\n                            <td><input type=\"radio\" name=\"q13\" value=\"A\"></td><td><input type=\"radio\" name=\"q13\" value=\"B\"></td><td><input type=\"radio\" name=\"q13\" value=\"C\"></td><td><input type=\"radio\" name=\"q13\" value=\"D\"></td><td><input type=\"radio\" name=\"q13\" value=\"E\"></td><td><input type=\"radio\" name=\"q13\" value=\"F\"></td><td><input type=\"radio\" name=\"q13\" value=\"G\"></td>\n                        </tr>\n                         <tr>\n                            <td><strong>40</strong> Roger Quinn and Professor Roy Ritzmann</td>\n                             <td><input type=\"radio\" name=\"q14\" value=\"A\"></td><td><input type=\"radio\" name=\"q14\" value=\"B\"></td><td><input type=\"radio\" name=\"q14\" value=\"C\"></td><td><input type=\"radio\" name=\"q14\" value=\"D\"></td><td><input type=\"radio\" name=\"q14\" value=\"E\"></td><td><input type=\"radio\" name=\"q14\" value=\"F\"></td><td><input type=\"radio\" name=\"q14\" value=\"G\"></td>\n                        </tr>\n                    </tbody>\n                </table>\n            </div>"
    }
  ],
  "answerKey": {
    "q1": "F",
    "q2": "B",
    "q3": "E",
    "q4": "D",
    "q5": "A",
    "q6": "C",
    "q7": [
      "mantis shrimp"
    ],
    "q8": [
      "a panoramic camera",
      "panoramic camera"
    ],
    "q9": [
      "the sahara desert",
      "sahara desert"
    ],
    "q10": [
      "polarised light"
    ],
    "q11": "D",
    "q12": "A",
    "q13": "F",
    "q14": "C"
  },
  "sourceRefs": {
    "shuiHtml": "睡着过项目组/2. 所有文章(11.20)[192篇]/70. P3 - Insect-inspired robots 昆虫机器人【高】/70. P3 - Insect-inspired robots 昆虫机器人【高】.html",
    "pdf": "睡着过项目组/2. 所有文章(11.20)[192篇]/70. P3 - Insect-inspired robots 昆虫机器人【高】/70. P3 - Insect-inspired robots 昆虫机器人【高】.pdf",
    "ieltsHtml": "IELTS/P3/Insect-inspired robots.html",
    "passageRelease": {
      "passageId": "passage.b006.p3-044.insect-inspired-robots",
      "month": "2026-12",
      "htmlSha256": "be8b3aa9f13c0a48d30f3ebdf5269010e5bbbdae20fc00adacb75b6f8b1ed899",
      "source": {
        "packageId": "package.b006.p3-044.insect-inspired-robots.v2.wave6",
        "contentVersion": "1.0.1-b006.wave6.v0215.review-v039.t48r1.t76r1.instructions-20261007-r1.ce295919133c94dbe90f000a008b51b782f77b85b0a0676bda7b1966db7c7e61.official-instructions-20261007-r2.11fd44cd9d685a3e1bea939192942b585c2195ca053973497474fc11e30e3dd5",
        "partId": "part.b006.p3-044",
        "sourcePackageSha256": "d4a4bc9cb2efbcf2d67890f6ee922b28c345637ea144073dfc29b39780916713"
      },
      "semanticSha256": "6e25c27e7e991805103441b937d339fb15fe677acc26f42c1b7d655226ff17c1"
    }
  },
  "audit": {
    "matchStatus": "matched",
    "matchConfidence": 1,
    "verifiedAt": "2026-03-08T16:24:30.785Z",
    "notes": "signature:radio,text,textarea,dragdrop,table"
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
    "q13",
    "q14"
  ],
  "questionDisplayMap": {
    "q1": "27",
    "q2": "28",
    "q3": "29",
    "q4": "30",
    "q5": "31",
    "q6": "32",
    "q7": "33",
    "q8": "34",
    "q9": "35",
    "q10": "36",
    "q11": "37",
    "q12": "38",
    "q13": "39",
    "q14": "40"
  }
});
})(typeof window !== "undefined" ? window : globalThis);
