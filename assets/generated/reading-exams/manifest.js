(function registerReadingExamManifest(global) {
  'use strict';
  const PATH_ROOT = {
    "reading": "三月/",
    "listening": "ListeningPractice/"
  };
  const manifest = {
  "p1-high-01": {
    "examId": "p1-high-01",
    "dataKey": "p1-high-01",
    "script": "./p1-high-01.js",
    "title": "A Brief History of Tea 茶叶简史",
    "category": "P1",
    "frequency": "高频",
    "difficultyScore": 2.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/1. P1 - A Brief History of Tea 茶叶简史【高】/",
    "filename": "1. P1 - A Brief History of Tea 茶叶简史【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/1. P1 - A Brief History of Tea 茶叶简史.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b011.new-005.a-brief-history-of-tea",
    "questionTypes": [
      "heading-matching",
      "matching-features"
    ],
    "questionTypeDetails": {
      "heading-matching": [
        "option_mapping"
      ],
      "matching-features": [
        "option_mapping"
      ]
    }
  },
  "p1-low-02": {
    "examId": "p1-low-02",
    "dataKey": "p1-low-02",
    "script": "./p1-low-02.js",
    "title": "Maori Fish Hooks 毛利鱼钩",
    "category": "P1",
    "frequency": "高频",
    "difficultyScore": 2.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/10. P1 - Maori Fish Hooks 毛利鱼钩/",
    "filename": "10. P1 - Maori Fish Hooks 毛利鱼钩.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/10. P1 - Maori Fish Hooks 毛利鱼钩.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "table-completion",
      "true-false-not-given"
    ],
    "questionTypeDetails": {
      "table-completion": [
        "single_choice"
      ],
      "true-false-not-given": [
        "single_choice"
      ]
    }
  },
  "p3-high-03": {
    "examId": "p3-high-03",
    "dataKey": "p3-high-03",
    "script": "./p3-high-03.js",
    "title": "What makes a musical expert_ 音乐天赋",
    "category": "P3",
    "frequency": "高频",
    "difficultyScore": 4,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/100. P3 - What makes a musical expert_ 音乐天赋【高】/",
    "filename": "100. P3 - What makes a musical expert_ 音乐天赋【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/100. P3 - What makes a musical expert_ 音乐天赋.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b006.p3-015.musical-expert",
    "questionTypes": [
      "multiple-choice",
      "yes-no-not-given",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "multiple-choice": [
        "single_choice"
      ],
      "yes-no-not-given": [
        "single_choice"
      ],
      "summary-completion": [
        "option_mapping"
      ]
    }
  },
  "p3-high-04": {
    "examId": "p3-high-04",
    "dataKey": "p3-high-04",
    "script": "./p3-high-04.js",
    "title": "Yawning 打呵欠",
    "category": "P3",
    "frequency": "低频",
    "difficultyScore": 5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/101. P3 - Yawning 打呵欠【高】/",
    "filename": "101. P3 - Yawning 打呵欠【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/101. P3 - Yawning 打哈欠.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b008.p3-068.yawning",
    "questionTypes": [
      "summary-completion",
      "multiple-choice",
      "yes-no-not-given"
    ],
    "questionTypeDetails": {
      "summary-completion": [
        "option_mapping"
      ],
      "multiple-choice": [
        "single_choice"
      ],
      "yes-no-not-given": [
        "single_choice"
      ]
    }
  },
  "p1-high-05": {
    "examId": "p1-high-05",
    "dataKey": "p1-high-05",
    "script": "./p1-high-05.js",
    "title": "Katherine Mansfield 新西兰作家",
    "category": "P1",
    "frequency": "高频",
    "difficultyScore": 2,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/102. P1 - Katherine Mansfield 新西兰作家【高】/",
    "filename": "102. P1 - Katherine Mansfield 新西兰作家【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/102. P1 - Katherine Mansfield 新西兰作家.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b002.p1-006.katherine-mansfield",
    "questionTypes": [
      "true-false-not-given",
      "note-completion"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "note-completion": [
        "text_entry"
      ]
    }
  },
  "p2-low-06": {
    "examId": "p2-low-06",
    "dataKey": "p2-low-06",
    "script": "./p2-low-06.js",
    "title": "Biomimicry 仿生学",
    "category": "P2",
    "frequency": "中频",
    "difficultyScore": 3.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/103. P2 - Biomimicry 仿生学/",
    "filename": "103. P2 - Biomimicry 仿生学.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/103. P2 - Biomimicry 仿生学.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b005.p2-052.biomimicry",
    "questionTypes": [
      "matching-information",
      "matching-features",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "matching-features": [
        "option_mapping"
      ],
      "summary-completion": [
        "text_entry"
      ]
    }
  },
  "p3-low-07": {
    "examId": "p3-low-07",
    "dataKey": "p3-low-07",
    "script": "./p3-low-07.js",
    "title": "Star Performers 明星员工",
    "category": "P3",
    "frequency": "中频",
    "difficultyScore": 4,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/104. P3 - Star Performers 明星员工/",
    "filename": "104. P3 - Star Performers 明星员工.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/104. P3 - Star Performers 明星员工.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b006.p3-038.star-performers",
    "questionTypes": [
      "matching-information",
      "short-answer",
      "true-false-not-given"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "short-answer": [
        "text_entry"
      ],
      "true-false-not-given": [
        "single_choice"
      ]
    }
  },
  "p2-low-08": {
    "examId": "p2-low-08",
    "dataKey": "p2-low-08",
    "script": "./p2-low-08.js",
    "title": "How the Petri dish supports scientific advances 培养皿",
    "category": "P2",
    "frequency": "low",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/105. P2 - How the Petri dish supports scientific advances 培养皿/",
    "filename": "105. P2 - How the Petri dish supports scientific advances 培养皿.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/105. P2 - How the Petri dish supports scientific advances 培养皿.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "table-completion",
      "matching-features",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "table-completion": [
        "single_choice"
      ],
      "matching-features": [
        "option_mapping"
      ],
      "summary-completion": [
        "text_entry"
      ]
    }
  },
  "p2-high-09": {
    "examId": "p2-high-09",
    "dataKey": "p2-high-09",
    "script": "./p2-high-09.js",
    "title": "Early Approaches to Organisational Design 组织设计",
    "category": "P2",
    "frequency": "高频",
    "difficultyScore": 4,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/106. P2 - Early Approaches to Organisational Design 组织设计【高】/",
    "filename": "106. P2 - Early Approaches to Organisational Design 组织设计【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/106. P2 - Early Approaches to Organisational Design 组织设计.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b004.p2-029.organisational-design",
    "questionTypes": [
      "multiple-choice",
      "matching-features"
    ],
    "questionTypeDetails": {
      "multiple-choice": [
        "choice_set"
      ],
      "matching-features": [
        "option_mapping"
      ]
    }
  },
  "p2-medium-10": {
    "examId": "p2-medium-10",
    "dataKey": "p2-medium-10",
    "script": "./p2-medium-10.js",
    "title": "A study of western celebrity 西方名人",
    "category": "P2",
    "frequency": "高频",
    "difficultyScore": 3.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/107. P2 - A study of western celebrity 西方名人【次】/",
    "filename": "107. P2 - A study of western celebrity 西方名人【次】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/107. P2 - A study of western celebrity 西方名人.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b004.p2-017.western-celebrity",
    "questionTypes": [
      "heading-matching",
      "matching-features",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "heading-matching": [
        "option_mapping"
      ],
      "matching-features": [
        "option_mapping"
      ],
      "summary-completion": [
        "text_entry"
      ]
    }
  },
  "p1-low-11": {
    "examId": "p1-low-11",
    "dataKey": "p1-low-11",
    "script": "./p1-low-11.js",
    "title": "Bovids 牛科动物",
    "category": "P1",
    "frequency": "low",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/108. P1 - Bovids 牛科动物/",
    "filename": "108. P1 - Bovids 牛科动物.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/108. P1 - Bovids 牛科动物.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "multiple-choice",
      "matching-features",
      "sentence-completion"
    ],
    "questionTypeDetails": {
      "multiple-choice": [
        "single_choice"
      ],
      "matching-features": [
        "option_mapping"
      ],
      "sentence-completion": [
        "text_entry"
      ]
    }
  },
  "p3-low-12": {
    "examId": "p3-low-12",
    "dataKey": "p3-low-12",
    "script": "./p3-low-12.js",
    "title": "Humanities and the health professional 人文医学",
    "category": "P3",
    "frequency": "low",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/109. P3 - Humanities and the health professional 人文医学/",
    "filename": "109. P3 - Humanities and the health professional 人文医学.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/109. P3 - Humanities and the health professional 人文医学.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "yes-no-not-given",
      "multiple-choice",
      "matching-sentence-endings"
    ],
    "questionTypeDetails": {
      "yes-no-not-given": [
        "single_choice"
      ],
      "multiple-choice": [
        "single_choice"
      ],
      "matching-sentence-endings": [
        "option_mapping"
      ]
    }
  },
  "p1-low-13": {
    "examId": "p1-low-13",
    "dataKey": "p1-low-13",
    "script": "./p1-low-13.js",
    "title": "Report on a university drama project 大学戏剧项目报告",
    "category": "P1",
    "frequency": "低频",
    "frequencyMonth": "2026-11",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/11. P1 - Report on a university drama project 大学戏剧项目报告/",
    "filename": "11. P1 - Report on a university drama project 大学戏剧项目报告.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/11. P1 - Report on a university drama project 大学戏剧项目报告.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "diagram-labelling",
      "true-false-not-given"
    ],
    "questionTypeDetails": {
      "diagram-labelling": [
        "text_entry"
      ],
      "true-false-not-given": [
        "single_choice"
      ]
    }
  },
  "p2-high-14": {
    "examId": "p2-high-14",
    "dataKey": "p2-high-14",
    "script": "./p2-high-14.js",
    "title": "Should space be explored by robots or by humans 人机太空探索",
    "category": "P2",
    "frequency": "低频",
    "frequencyMonth": "2026-11",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/110. P2 - Should space be explored by robots or by humans 人机太空探索【高】/",
    "filename": "110. P2 - Should space be explored by robots or by humans 人机太空探索【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/110. P2 - Should space be explored by robots or by humans 人机太空探索.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "heading-matching",
      "multiple-choice",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "heading-matching": [
        "option_mapping"
      ],
      "multiple-choice": [
        "choice_set"
      ],
      "summary-completion": [
        "text_entry"
      ]
    }
  },
  "p3-high-15": {
    "examId": "p3-high-15",
    "dataKey": "p3-high-15",
    "script": "./p3-high-15.js",
    "title": "Whale Culture 鲸鱼文化",
    "category": "P3",
    "frequency": "中频",
    "difficultyScore": 5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/111. P3 - Whale Culture 鲸鱼文化【高】/",
    "filename": "111. P3 - Whale Culture 鲸鱼文化【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/111. P3 - Whale Culture 鲸鱼文化.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b006.p3-033.whale-culture",
    "questionTypes": [
      "yes-no-not-given",
      "summary-completion",
      "multiple-choice",
      "matching-information"
    ],
    "questionTypeDetails": {
      "yes-no-not-given": [
        "single_choice"
      ],
      "summary-completion": [
        "text_entry"
      ],
      "multiple-choice": [
        "choice_set"
      ],
      "matching-information": [
        "option_mapping"
      ]
    }
  },
  "p2-high-16": {
    "examId": "p2-high-16",
    "dataKey": "p2-high-16",
    "script": "./p2-high-16.js",
    "title": "The Importance of Law 法律的意义",
    "category": "P2",
    "frequency": "高频",
    "difficultyScore": 3,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/112. P2 - The Importance of Law 法律的意义【高】/",
    "filename": "112. P2 - The Importance of Law 法律的意义【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/112. P2 - The Importance of Law 法律的意义.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b004.p2-015.the-importance-of-law",
    "questionTypes": [
      "heading-matching",
      "multiple-choice",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "heading-matching": [
        "option_mapping"
      ],
      "multiple-choice": [
        "choice_set"
      ],
      "summary-completion": [
        "text_entry"
      ]
    }
  },
  "p2-high-17": {
    "examId": "p2-high-17",
    "dataKey": "p2-high-17",
    "script": "./p2-high-17.js",
    "title": "Herbal Medicines 新西兰草药",
    "category": "P2",
    "frequency": "中频",
    "difficultyScore": 3.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/113. P2 - Herbal Medicines 新西兰草药【高】/",
    "filename": "113. P2 - Herbal Medicines 新西兰草药【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/113. P2 - Herbal Medicines 新西兰草药.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b005.p2-039.herbal-medicines",
    "questionTypes": [
      "matching-information",
      "summary-completion",
      "matching-features"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "summary-completion": [
        "text_entry"
      ],
      "matching-features": [
        "option_mapping"
      ]
    }
  },
  "p3-medium-18": {
    "examId": "p3-medium-18",
    "dataKey": "p3-medium-18",
    "script": "./p3-medium-18.js",
    "title": "Unlocking the mystery of dreams 梦的解析",
    "category": "P3",
    "frequency": "low",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/114. P3 - Unlocking the mystery of dreams 梦的解析【次】/",
    "filename": "114. P3 - Unlocking the mystery of dreams 梦的解析【次】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/114. P3 - Unlocking the mystery of dreams 梦的解析.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "table-completion",
      "multiple-choice",
      "matching-features"
    ],
    "questionTypeDetails": {
      "table-completion": [
        "single_choice"
      ],
      "multiple-choice": [
        "single_choice"
      ],
      "matching-features": [
        "option_mapping"
      ]
    }
  },
  "p2-high-19": {
    "examId": "p2-high-19",
    "dataKey": "p2-high-19",
    "script": "./p2-high-19.js",
    "title": "Mind Music 脑海中的音乐(心灵音乐)",
    "category": "P2",
    "frequency": "高频",
    "difficultyScore": 4,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/115. P2 - Mind Music 脑海中的音乐(心灵音乐)【高】/",
    "filename": "115. P2 - Mind Music 脑海中的音乐(心灵音乐)【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/115. P2 - Mind Music 脑海中的音乐(心灵音乐).pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b004.p2-021.mind-music",
    "questionTypes": [
      "matching-information",
      "summary-completion",
      "matching-features"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "summary-completion": [
        "text_entry"
      ],
      "matching-features": [
        "option_mapping"
      ]
    }
  },
  "p1-medium-20": {
    "examId": "p1-medium-20",
    "dataKey": "p1-medium-20",
    "script": "./p1-medium-20.js",
    "title": "The Development of Plastics 塑料的发展史",
    "category": "P1",
    "frequency": "高频",
    "difficultyScore": 2.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/116. P1 - The Development of Plastics 塑料的发展史【次】/",
    "filename": "116. P1 - The Development of Plastics 塑料的发展史【次】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/116. P1 - The Development of Plastics 塑料的发展史.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.plastics",
    "questionTypes": [
      "table-completion",
      "true-false-not-given"
    ],
    "questionTypeDetails": {
      "table-completion": [
        "text_entry"
      ],
      "true-false-not-given": [
        "single_choice"
      ]
    }
  },
  "p2-high-21": {
    "examId": "p2-high-21",
    "dataKey": "p2-high-21",
    "script": "./p2-high-21.js",
    "title": "Stress Less 工作压力",
    "category": "P2",
    "frequency": "中频",
    "difficultyScore": 3,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/117. P2 - Stress Less 工作压力【高】/",
    "filename": "117. P2 - Stress Less 工作压力【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/117. P2 - Stress Less 工作压力.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b007.p2-061.stress-less",
    "questionTypes": [
      "matching-features",
      "multiple-choice",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "matching-features": [
        "option_mapping"
      ],
      "multiple-choice": [
        "single_choice"
      ],
      "summary-completion": [
        "text_entry"
      ]
    }
  },
  "p3-medium-22": {
    "examId": "p3-medium-22",
    "dataKey": "p3-medium-22",
    "script": "./p3-medium-22.js",
    "title": "Neanderthal Technology 尼安德特人的生存技艺",
    "category": "P3",
    "frequency": "高频",
    "difficultyScore": 4,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/118. P3 - Neanderthal Technology 尼安德特人的生存技艺【次】/",
    "filename": "118. P3 - Neanderthal Technology 尼安德特人的生存技艺【次】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/118. P3 - Neanderthal Technology 尼安德特人的生存技艺.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b006.p3-034.neanderthal-technology",
    "questionTypes": [
      "heading-matching",
      "matching-features",
      "summary-completion",
      "multiple-choice"
    ],
    "questionTypeDetails": {
      "heading-matching": [
        "option_mapping"
      ],
      "matching-features": [
        "option_mapping"
      ],
      "summary-completion": [
        "text_entry"
      ],
      "multiple-choice": [
        "single_choice"
      ]
    }
  },
  "p2-high-23": {
    "examId": "p2-high-23",
    "dataKey": "p2-high-23",
    "script": "./p2-high-23.js",
    "title": "The Constant Evolution of the Humble Tomato 番茄的演化",
    "category": "P2",
    "frequency": "高频",
    "difficultyScore": 3.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/119. P2 - The Constant Evolution of the Humble Tomato 番茄的演化【高】/",
    "filename": "119. P2 - The Constant Evolution of the Humble Tomato 番茄的演化【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/119. P2 - The Constant Evolution of the Humble Tomato 番茄的演化.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b007.p2-030.the-constant-evolution-of-the-humble-tomato",
    "questionTypes": [
      "matching-information",
      "matching-features",
      "sentence-completion"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "matching-features": [
        "option_mapping"
      ],
      "sentence-completion": [
        "text_entry"
      ]
    }
  },
  "p1-high-24": {
    "examId": "p1-high-24",
    "dataKey": "p1-high-24",
    "script": "./p1-high-24.js",
    "title": "Rubber 橡胶",
    "category": "P1",
    "frequency": "高频",
    "difficultyScore": 3,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/12. P1 - Rubber 橡胶【高】/",
    "filename": "12. P1 - Rubber 橡胶【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/12. P1 - Rubber 橡胶.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b011.new-006.rubber",
    "questionTypes": [
      "true-false-not-given",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "summary-completion": [
        "text_entry"
      ]
    }
  },
  "p2-high-25": {
    "examId": "p2-high-25",
    "dataKey": "p2-high-25",
    "script": "./p2-high-25.js",
    "title": "Will Eating Less Make You Live Longer 节食与长寿",
    "category": "P2",
    "frequency": "低频",
    "difficultyScore": 3.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/120. P2 - Will Eating Less Make You Live Longer 节食与长寿【高】/",
    "filename": "120. P2 - Will Eating Less Make You Live Longer 节食与长寿【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/120. P2 - Will Eating Less Make You Live Longer 节食与长寿.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b004.p2-004.eating-less",
    "questionTypes": [
      "matching-information",
      "matching-features",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "matching-features": [
        "option_mapping"
      ],
      "summary-completion": [
        "text_entry"
      ]
    }
  },
  "p1-high-27": {
    "examId": "p1-high-27",
    "dataKey": "p1-high-27",
    "script": "./p1-high-27.js",
    "title": "Footprints in the Mud 恐龙脚印",
    "category": "P1",
    "frequency": "高频",
    "difficultyScore": 2.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/122. P1 - Footprints in the Mud 恐龙脚印【高】/",
    "filename": "122. P1 - Footprints in the Mud 恐龙脚印【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/122. P1 - Footprints in the Mud 恐龙脚印.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b007.p1-033.footprints-in-the-mud",
    "questionTypes": [
      "true-false-not-given",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "summary-completion": [
        "text_entry"
      ]
    }
  },
  "p3-low-28": {
    "examId": "p3-low-28",
    "dataKey": "p3-low-28",
    "script": "./p3-low-28.js",
    "title": "Images and Places 风景与印记",
    "category": "P3",
    "frequency": "中频",
    "difficultyScore": 4,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/123. P3 - Images and Places 风景与印记/",
    "filename": "123. P3 - Images and Places 风景与印记.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/123. P3 - Images and Places 风景与印记.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b006.p3-051.images-and-places",
    "questionTypes": [
      "heading-matching",
      "matching-features",
      "multiple-choice"
    ],
    "questionTypeDetails": {
      "heading-matching": [
        "option_mapping"
      ],
      "matching-features": [
        "option_mapping"
      ],
      "multiple-choice": [
        "single_choice"
      ]
    }
  },
  "p1-medium-29": {
    "examId": "p1-medium-29",
    "dataKey": "p1-medium-29",
    "script": "./p1-medium-29.js",
    "title": "The extinction of the cave bear 洞熊的灭绝",
    "category": "P1",
    "frequency": "中频",
    "difficultyScore": 2.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/124. P1 - The extinction of the cave bear 洞熊的灭绝【次】/",
    "filename": "124. P1 - The extinction of the cave bear 洞熊的灭绝【次】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/124. P1 - The extinction of the cave bear 洞熊的灭绝.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b008.p1-037.extinction-cave-bear",
    "questionTypes": [
      "true-false-not-given",
      "note-completion"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "note-completion": [
        "text_entry"
      ]
    }
  },
  "p1-low-30": {
    "examId": "p1-low-30",
    "dataKey": "p1-low-30",
    "script": "./p1-low-30.js",
    "title": "Investing in the Future 投资未来",
    "category": "P1",
    "frequency": "中频",
    "difficultyScore": 2.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/125. P1 - Investing in the Future 投资未来/",
    "filename": "125. P1 - Investing in the Future 投资未来.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/125. P1 - Investing in the Future 投资未来.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b002.p1-034.investing-in-the-future",
    "questionTypes": [
      "true-false-not-given",
      "note-completion"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "note-completion": [
        "text_entry"
      ]
    }
  },
  "p1-high-31": {
    "examId": "p1-high-31",
    "dataKey": "p1-high-31",
    "script": "./p1-high-31.js",
    "title": "Dolls through the ages 玩偶的变迁史",
    "category": "P1",
    "frequency": "低频",
    "frequencyMonth": "2026-11",
    "difficultyScore": 2,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/126. P1 - Dolls through the ages 玩偶的变迁史【高】/",
    "filename": "126. P1 - Dolls through the ages 玩偶的变迁史【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/126. P1 - Dolls through the ages 玩偶的变迁史.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "short-answer",
      "true-false-not-given"
    ],
    "questionTypeDetails": {
      "short-answer": [
        "text_entry"
      ],
      "true-false-not-given": [
        "single_choice"
      ]
    }
  },
  "p3-high-32": {
    "examId": "p3-high-32",
    "dataKey": "p3-high-32",
    "script": "./p3-high-32.js",
    "title": "Science and Filmmaking 电影科学(CGI)",
    "category": "P3",
    "frequency": "高频",
    "difficultyScore": 4.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/127. P3 - Science and Filmmaking 电影科学(CGI)【高】/",
    "filename": "127. P3 - Science and Filmmaking 电影科学(CGI)【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/127. P3 - Science and Filmmaking 电影科学(CGI).pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "multiple-choice",
      "yes-no-not-given",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "multiple-choice": [
        "single_choice"
      ],
      "yes-no-not-given": [
        "single_choice"
      ],
      "summary-completion": [
        "option_mapping"
      ]
    }
  },
  "p1-medium-33": {
    "examId": "p1-medium-33",
    "dataKey": "p1-medium-33",
    "script": "./p1-medium-33.js",
    "title": "The Pyramid of Cestius 罗马金字塔",
    "category": "P1",
    "frequency": "高频",
    "difficultyScore": 2.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/128. P1 - The Pyramid of Cestius 罗马金字塔【次】/",
    "filename": "128. P1 - The Pyramid of Cestius 罗马金字塔【次】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/128. P1 - The Pyramid of Cestius 罗马金字塔.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b007.p1-028.the-pyramid-of-cestius",
    "questionTypes": [
      "true-false-not-given",
      "note-completion"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "note-completion": [
        "text_entry"
      ]
    }
  },
  "p1-low-34": {
    "examId": "p1-low-34",
    "dataKey": "p1-low-34",
    "script": "./p1-low-34.js",
    "title": "The Slow Food Organization 慢食运动组织",
    "category": "P1",
    "frequency": "中频",
    "difficultyScore": 2.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/129. P1 - The Slow Food Organization 慢食运动组织/",
    "filename": "129. P1 - The Slow Food Organization 慢食运动组织.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/129. P1 - The Slow Food Organization 慢食运动组织.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b003.p1-040.slow-food-organization",
    "questionTypes": [
      "true-false-not-given",
      "table-completion",
      "short-answer"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "table-completion": [
        "text_entry"
      ],
      "short-answer": [
        "text_entry"
      ]
    }
  },
  "p1-low-35": {
    "examId": "p1-low-35",
    "dataKey": "p1-low-35",
    "script": "./p1-low-35.js",
    "title": "Sweet Trouble 澳洲制糖产业",
    "category": "P1",
    "frequency": "low",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/13. P1 - Sweet Trouble 澳洲制糖产业/",
    "filename": "13. P1 - Sweet Trouble 澳洲制糖产业.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/13. P1 - Sweet Trouble 澳洲制糖产业.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "matching-features",
      "multiple-choice",
      "true-false-not-given"
    ],
    "questionTypeDetails": {
      "matching-features": [
        "option_mapping"
      ],
      "multiple-choice": [
        "single_choice"
      ],
      "true-false-not-given": [
        "single_choice"
      ]
    }
  },
  "p3-low-36": {
    "examId": "p3-low-36",
    "dataKey": "p3-low-36",
    "script": "./p3-low-36.js",
    "title": "Tasmania’s Museum of Old and New Art 塔斯马尼亚古今艺术博物馆 MONA",
    "category": "P3",
    "frequency": "低频",
    "difficultyScore": 4.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/130. P3 - Tasmania’s Museum of Old and New Art 塔斯马尼亚古今艺术博物馆 MONA/",
    "filename": "130. P3 - Tasmania’s Museum of Old and New Art 塔斯马尼亚古今艺术博物馆 MONA.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/130. P3 - Tasmania’s Museum of Old and New Art 塔斯马尼亚古今艺术博物馆 MONA.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b006.p3-007.mona",
    "questionTypes": [
      "yes-no-not-given",
      "multiple-choice",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "yes-no-not-given": [
        "single_choice"
      ],
      "multiple-choice": [
        "single_choice"
      ],
      "summary-completion": [
        "option_mapping"
      ]
    }
  },
  "p2-low-37": {
    "examId": "p2-low-37",
    "dataKey": "p2-low-37",
    "script": "./p2-low-37.js",
    "title": "Keeping the water away 洪水防控",
    "category": "P2",
    "frequency": "低频",
    "difficultyScore": 4,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/131. P2 - Keeping the water away 洪水防控/",
    "filename": "131. P2 - Keeping the water away 洪水防控.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/131. P2 - Keeping the water away 洪水防控.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b007.p2-012.keeping-the-water-away",
    "questionTypes": [
      "matching-information",
      "multiple-choice",
      "sentence-completion"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "multiple-choice": [
        "choice_set"
      ],
      "sentence-completion": [
        "text_entry"
      ]
    }
  },
  "p3-low-38": {
    "examId": "p3-low-38",
    "dataKey": "p3-low-38",
    "script": "./p3-low-38.js",
    "title": "Research into the effects of different teaching styles 教学风格研究",
    "category": "P3",
    "frequency": "高频",
    "difficultyScore": 4,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/132. P3 - Research into the effects of different teaching styles 教学风格研究/",
    "filename": "132. P3 - Research into the effects of different teaching styles 教学风格研究.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/132. P3 - Research into the effects of different teaching styles 教学风格研究.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b006.p3-027.research-teaching-styles",
    "questionTypes": [
      "summary-completion",
      "matching-features",
      "matching-information"
    ],
    "questionTypeDetails": {
      "summary-completion": [
        "option_mapping"
      ],
      "matching-features": [
        "option_mapping"
      ],
      "matching-information": [
        "option_mapping"
      ]
    }
  },
  "p2-low-39": {
    "examId": "p2-low-39",
    "dataKey": "p2-low-39",
    "script": "./p2-low-39.js",
    "title": "How to be Happy 如何获得幸福",
    "category": "P2",
    "frequency": "中频",
    "difficultyScore": 3.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/133. P2 - How to be Happy 如何获得幸福/",
    "filename": "133. P2 - How to be Happy 如何获得幸福.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/133. P2 - How to be Happy 如何获得幸福.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b005.p2-042.how-to-be-happy",
    "questionTypes": [
      "matching-information",
      "matching-features",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "matching-features": [
        "option_mapping"
      ],
      "summary-completion": [
        "text_entry"
      ]
    }
  },
  "p1-low-40": {
    "examId": "p1-low-40",
    "dataKey": "p1-low-40",
    "script": "./p1-low-40.js",
    "title": "Dyes and fabric dyeing 染料的历史",
    "category": "P1",
    "frequency": "低频",
    "difficultyScore": 2.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/134. P1 - Dyes and fabric dyeing 染料的历史/",
    "filename": "134. P1 - Dyes and fabric dyeing 染料的历史.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/134. P1 - Dyes and fabric dyeing 染料的历史.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b003.p1-054.dyes-fabric-dyeing",
    "questionTypes": [
      "true-false-not-given",
      "note-completion"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "note-completion": [
        "text_entry"
      ]
    }
  },
  "p2-low-41": {
    "examId": "p2-low-41",
    "dataKey": "p2-low-41",
    "script": "./p2-low-41.js",
    "title": "The Myth of the Eight-hour Sleep 八小时睡眠",
    "category": "P2",
    "frequency": "低频",
    "difficultyScore": 3.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/135. P2 - The Myth of the Eight-hour Sleep 八小时睡眠/",
    "filename": "135. P2 - The Myth of the Eight-hour Sleep 八小时睡眠.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/135. P2 - The Myth of the Eight-hour Sleep 八小时睡眠.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b005.p2-043.myth-eight-hour-sleep",
    "questionTypes": [
      "heading-matching",
      "matching-features",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "heading-matching": [
        "option_mapping"
      ],
      "matching-features": [
        "option_mapping"
      ],
      "summary-completion": [
        "text_entry"
      ]
    }
  },
  "p3-low-42": {
    "examId": "p3-low-42",
    "dataKey": "p3-low-42",
    "script": "./p3-low-42.js",
    "title": "The peopling of Patagonia 巴塔哥尼亚的人类迁徙",
    "category": "P3",
    "frequency": "低频",
    "difficultyScore": 4.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/136. P3 - The peopling of Patagonia 巴塔哥尼亚的人类迁徙/",
    "filename": "136. P3 - The peopling of Patagonia 巴塔哥尼亚的人类迁徙.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/136. P3 - The peopling of Patagonia 巴塔哥尼亚的人类迁徙.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b006.p3-047.peopling-patagonia",
    "questionTypes": [
      "multiple-choice",
      "yes-no-not-given",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "multiple-choice": [
        "single_choice"
      ],
      "yes-no-not-given": [
        "single_choice"
      ],
      "summary-completion": [
        "option_mapping"
      ]
    }
  },
  "p3-low-43": {
    "examId": "p3-low-43",
    "dataKey": "p3-low-43",
    "script": "./p3-low-43.js",
    "title": "What is social history 社会史",
    "category": "P3",
    "frequency": "中频",
    "difficultyScore": 5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/137. P3 - What is social history 社会史/",
    "filename": "137. P3 - What is social history 社会史.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/137. P3 - What is social history 社会史.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b006.p3-039.social-history",
    "questionTypes": [
      "summary-completion",
      "yes-no-not-given",
      "multiple-choice"
    ],
    "questionTypeDetails": {
      "summary-completion": [
        "option_mapping"
      ],
      "yes-no-not-given": [
        "single_choice"
      ],
      "multiple-choice": [
        "single_choice"
      ]
    }
  },
  "p3-low-44": {
    "examId": "p3-low-44",
    "dataKey": "p3-low-44",
    "script": "./p3-low-44.js",
    "title": "Conformity 从众心理",
    "category": "P3",
    "frequency": "low",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/138. P3 - Conformity 从众心理/",
    "filename": "138. P3 - Conformity 从众心理.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/138. P3 - Conformity 从众心理.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "yes-no-not-given",
      "summary-completion",
      "sentence-completion"
    ],
    "questionTypeDetails": {
      "yes-no-not-given": [
        "single_choice"
      ],
      "summary-completion": [
        "text_entry"
      ],
      "sentence-completion": [
        "text_entry"
      ]
    }
  },
  "p1-low-45": {
    "examId": "p1-low-45",
    "dataKey": "p1-low-45",
    "script": "./p1-low-45.js",
    "title": "Sleep Study on Modern-Day Hunter-Gatherers Dispels Popular Notions 部落睡眠研究",
    "category": "P1",
    "frequency": "高频",
    "difficultyScore": 2.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/139. P1 - Sleep Study on Modern-Day Hunter-Gatherers Dispels Popular Notions 部落睡眠研究/",
    "filename": "139. P1 - Sleep Study on Modern-Day Hunter-Gatherers Dispels Popular Notions 部落睡眠研究.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/139. P1 - Sleep Study on Modern-Day Hunter-Gatherers Dispels Popular Notions 部落睡眠研究.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b008.p1-011.sleep-study",
    "questionTypes": [
      "true-false-not-given",
      "note-completion"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "note-completion": [
        "text_entry"
      ]
    }
  },
  "p1-low-46": {
    "examId": "p1-low-46",
    "dataKey": "p1-low-46",
    "script": "./p1-low-46.js",
    "title": "Sydney Opera House 悉尼歌剧院",
    "category": "P1",
    "frequency": "高频",
    "difficultyScore": 2.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/14. P1 - Sydney Opera House 悉尼歌剧院/",
    "filename": "14. P1 - Sydney Opera House 悉尼歌剧院.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/14. P1 - Sydney Opera House 悉尼歌剧院.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b002.p1-017.sydney-opera-house",
    "questionTypes": [
      "true-false-not-given",
      "note-completion"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "note-completion": [
        "text_entry"
      ]
    }
  },
  "p1-low-47": {
    "examId": "p1-low-47",
    "dataKey": "p1-low-47",
    "script": "./p1-low-47.js",
    "title": "The Burgess Shale fossils 伯吉斯页岩",
    "category": "P1",
    "frequency": "低频",
    "difficultyScore": 2.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/140. P1 - The Burgess Shale fossils 伯吉斯页岩/",
    "filename": "140. P1 - The Burgess Shale fossils 伯吉斯页岩.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/140. P1 - The Burgess Shale fossils 伯吉斯页岩.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b002.p1-013.burgess-shale",
    "questionTypes": [
      "true-false-not-given",
      "note-completion",
      "table-completion"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "note-completion": [
        "text_entry"
      ],
      "table-completion": [
        "text_entry"
      ]
    }
  },
  "p1-low-48": {
    "examId": "p1-low-48",
    "dataKey": "p1-low-48",
    "script": "./p1-low-48.js",
    "title": "The history of the guitar 吉他的历史",
    "category": "P1",
    "frequency": "低频",
    "frequencyMonth": "2026-11",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/141. P1 - The history of the guitar 吉他的历史/",
    "filename": "141. P1 - The history of the guitar 吉他的历史.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/141. P1 - The history of the guitar 吉他的历史.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "true-false-not-given",
      "table-completion"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "table-completion": [
        "text_entry"
      ]
    }
  },
  "p2-low-49": {
    "examId": "p2-low-49",
    "dataKey": "p2-low-49",
    "script": "./p2-low-49.js",
    "title": "Born to Trade 交易的本能",
    "category": "P2",
    "frequency": "低频",
    "difficultyScore": 3.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/142. P2 - Born to Trade 交易的本能/",
    "filename": "142. P2 - Born to Trade 交易的本能.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/142. P2 - Born to Trade 交易的本能.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b008.p2-062.born-to-trade",
    "questionTypes": [
      "heading-matching",
      "multiple-choice",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "heading-matching": [
        "option_mapping"
      ],
      "multiple-choice": [
        "single_choice"
      ],
      "summary-completion": [
        "option_mapping"
      ]
    }
  },
  "p2-low-50": {
    "examId": "p2-low-50",
    "dataKey": "p2-low-50",
    "script": "./p2-low-50.js",
    "title": "Jellyfish – The Dominant Species 水母·海洋中的优势物种",
    "category": "P2",
    "frequency": "中频",
    "difficultyScore": 3.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/143. P2 - Jellyfish – The Dominant Species 水母·海洋中的优势物种/",
    "filename": "143. P2 - Jellyfish – The Dominant Species 水母·海洋中的优势物种.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/143. P2 - Jellyfish – The Dominant Species 水母·海洋中的优势物种.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b007.p2-022.jellyfish-dominant-species",
    "questionTypes": [
      "matching-information",
      "multiple-choice",
      "sentence-completion"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "multiple-choice": [
        "choice_set"
      ],
      "sentence-completion": [
        "text_entry"
      ]
    }
  },
  "p2-low-51": {
    "examId": "p2-low-51",
    "dataKey": "p2-low-51",
    "script": "./p2-low-51.js",
    "title": "The gender gap in New Zealand’s high school examination results 新西兰考试成绩的性别差异",
    "category": "P2",
    "frequency": "low",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/144. P2 - The gender gap in New Zealand’s high school examination results 新西兰考试成绩的性别差异/",
    "filename": "144. P2 - The gender gap in New Zealand’s high school examination results 新西兰考试成绩的性别差异.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/144. P2 - The gender gap in New Zealand’s high school examination results 新西兰考试成绩的性别差异.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "summary-completion",
      "table-completion",
      "matching-features"
    ],
    "questionTypeDetails": {
      "summary-completion": [
        "text_entry"
      ],
      "table-completion": [
        "single_choice"
      ],
      "matching-features": [
        "option_mapping"
      ]
    }
  },
  "p1-low-52": {
    "examId": "p1-low-52",
    "dataKey": "p1-low-52",
    "script": "./p1-low-52.js",
    "title": "Caral an ancient South American city 卡拉尔古城",
    "category": "P1",
    "frequency": "中频",
    "difficultyScore": 2.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/145. P1 - Caral an ancient South American city 卡拉尔古城/",
    "filename": "145. P1 - Caral an ancient South American city 卡拉尔古城.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/145. P1 - Caral an ancient South American city 卡拉尔古城.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b003.p1-047.caral",
    "questionTypes": [
      "true-false-not-given",
      "note-completion"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "note-completion": [
        "text_entry"
      ]
    }
  },
  "p1-low-53": {
    "examId": "p1-low-53",
    "dataKey": "p1-low-53",
    "script": "./p1-low-53.js",
    "title": "The Early History of Olive Oil 橄榄油的历史",
    "category": "P1",
    "frequency": "低频",
    "difficultyScore": 2.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/146. P1 - The Early History of Olive Oil 橄榄油的历史/",
    "filename": "146. P1 - The Early History of Olive Oil 橄榄油的历史.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/146. P1 - The Early History of Olive Oil 橄榄油的历史.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.olive-oil",
    "questionTypes": [
      "true-false-not-given",
      "flow-chart",
      "note-completion"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "flow-chart": [
        "text_entry"
      ],
      "note-completion": [
        "text_entry"
      ]
    }
  },
  "p3-low-54": {
    "examId": "p3-low-54",
    "dataKey": "p3-low-54",
    "script": "./p3-low-54.js",
    "title": "Movement Underwater 水下运动",
    "category": "P3",
    "frequency": "低频",
    "frequencyMonth": "2026-11",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/147. P3 - Movement Underwater 水下运动/",
    "filename": "147. P3 - Movement Underwater 水下运动.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/147. P3 - Movement Underwater 水下运动.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "table-completion",
      "diagram-labelling"
    ],
    "questionTypeDetails": {
      "table-completion": [
        "single_choice",
        "text_entry"
      ],
      "diagram-labelling": [
        "text_entry"
      ]
    }
  },
  "p3-low-55": {
    "examId": "p3-low-55",
    "dataKey": "p3-low-55",
    "script": "./p3-low-55.js",
    "title": "Improving Patient Safety 药品包装设计",
    "category": "P3",
    "frequency": "高频",
    "difficultyScore": 4,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/148. P3 - Improving Patient Safety 药品包装设计/",
    "filename": "148. P3 - Improving Patient Safety 药品包装设计.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/148. P3 - Improving Patient Safety 药品包装设计.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b006.p3-032.patient-safety",
    "questionTypes": [
      "matching-features",
      "summary-completion",
      "multiple-choice"
    ],
    "questionTypeDetails": {
      "matching-features": [
        "option_mapping"
      ],
      "summary-completion": [
        "option_mapping"
      ],
      "multiple-choice": [
        "single_choice"
      ]
    }
  },
  "p3-low-56": {
    "examId": "p3-low-56",
    "dataKey": "p3-low-56",
    "script": "./p3-low-56.js",
    "title": "Learning to be bilingual 双语学习",
    "category": "P3",
    "frequency": "low",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/149. P3 - Learning to be bilingual 双语学习/",
    "filename": "149. P3 - Learning to be bilingual 双语学习.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/149. P3 - Learning to be bilingual 双语学习.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "multiple-choice",
      "summary-completion",
      "yes-no-not-given"
    ],
    "questionTypeDetails": {
      "multiple-choice": [
        "single_choice"
      ],
      "summary-completion": [
        "option_mapping"
      ],
      "yes-no-not-given": [
        "single_choice"
      ]
    }
  },
  "p1-medium-57": {
    "examId": "p1-medium-57",
    "dataKey": "p1-medium-57",
    "script": "./p1-medium-57.js",
    "title": "The Blockbuster Phenomenon 博物馆爆款现象",
    "category": "P1",
    "frequency": "中频",
    "difficultyScore": 3.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/15. P1 - The Blockbuster Phenomenon 博物馆爆款现象【次】/",
    "filename": "15. P1 - The Blockbuster Phenomenon 博物馆爆款现象【次】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/15. P1 - The Blockbuster Phenomenon 博物馆爆款现象.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b008.p1-031.blockbuster-phenomenon",
    "questionTypes": [
      "matching-information",
      "sentence-completion",
      "multiple-choice"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "sentence-completion": [
        "text_entry"
      ],
      "multiple-choice": [
        "choice_set"
      ]
    }
  },
  "p2-medium-58": {
    "examId": "p2-medium-58",
    "dataKey": "p2-medium-58",
    "script": "./p2-medium-58.js",
    "title": "Insect Decision-Making 昆虫决策",
    "category": "P2",
    "frequency": "中频",
    "difficultyScore": 3.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/150. P2 - Insect Decision-Making 昆虫决策【次】/",
    "filename": "150. P2 - Insect Decision-Making 昆虫决策【次】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/150. P2 - Insect Decision-Making 昆虫决策.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b005.p2-053.insect-decision-making",
    "questionTypes": [
      "heading-matching",
      "matching-features",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "heading-matching": [
        "option_mapping"
      ],
      "matching-features": [
        "option_mapping"
      ],
      "summary-completion": [
        "text_entry"
      ]
    }
  },
  "p3-low-59": {
    "examId": "p3-low-59",
    "dataKey": "p3-low-59",
    "script": "./p3-low-59.js",
    "title": "Inside the mind of a fan 观赛心境",
    "category": "P3",
    "frequency": "中频",
    "difficultyScore": 4,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/151. P3 - Inside the mind of a fan 观赛心境/",
    "filename": "151. P3 - Inside the mind of a fan 观赛心境.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/151. P3 - Inside the mind of a fan 观赛心境.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b007.p3-048.inside-the-mind-of-a-fan",
    "questionTypes": [
      "matching-information",
      "multiple-choice",
      "yes-no-not-given"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "multiple-choice": [
        "single_choice"
      ],
      "yes-no-not-given": [
        "single_choice"
      ]
    }
  },
  "p1-medium-60": {
    "examId": "p1-medium-60",
    "dataKey": "p1-medium-60",
    "script": "./p1-medium-60.js",
    "title": "Sorry—who are you 脸盲症",
    "category": "P1",
    "frequency": "中频",
    "difficultyScore": 3,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/152. P1 - Sorry—who are you 脸盲症【次】/",
    "filename": "152. P1 - Sorry—who are you 脸盲症【次】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/152. P1 - Sorry—who are you 脸盲症.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b007.p1-024.sorry-who-are-you",
    "questionTypes": [
      "true-false-not-given",
      "note-completion"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "note-completion": [
        "text_entry"
      ]
    }
  },
  "p1-low-61": {
    "examId": "p1-low-61",
    "dataKey": "p1-low-61",
    "script": "./p1-low-61.js",
    "title": "Carnivorous plants 食虫植物",
    "category": "P1",
    "frequency": "高频",
    "difficultyScore": 2.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/153. P1 - Carnivorous plants 食虫植物/",
    "filename": "153. P1 - Carnivorous plants 食虫植物.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/153. P1 - Carnivorous plants 食虫植物.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b003.p1-041.carnivorous-plants",
    "questionTypes": [
      "note-completion",
      "true-false-not-given"
    ],
    "questionTypeDetails": {
      "note-completion": [
        "text_entry"
      ],
      "true-false-not-given": [
        "single_choice"
      ]
    }
  },
  "p2-low-62": {
    "examId": "p2-low-62",
    "dataKey": "p2-low-62",
    "script": "./p2-low-62.js",
    "title": "The purpose of facial expressions 面部表情",
    "category": "P2",
    "frequency": "low",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/154. P2 - The purpose of facial expressions 面部表情/",
    "filename": "154. P2 - The purpose of facial expressions 面部表情.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/154. P2 - The purpose of facial expressions 面部表情.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "table-completion",
      "matching-features",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "table-completion": [
        "single_choice"
      ],
      "matching-features": [
        "option_mapping"
      ],
      "summary-completion": [
        "text_entry"
      ]
    }
  },
  "p1-medium-63": {
    "examId": "p1-medium-63",
    "dataKey": "p1-medium-63",
    "script": "./p1-medium-63.js",
    "title": "A Brief History of Humans and Food 人类食物的历史",
    "category": "P1",
    "frequency": "高频",
    "difficultyScore": 2.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/155. P1 - A Brief History of Humans and Food 人类食物的历史【次】/",
    "filename": "155. P1 - A Brief History of Humans and Food 人类食物的历史【次】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/155. P1 - A Brief History of Humans and Food 人类食物的历史.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b002.p1-021.humans-food",
    "questionTypes": [
      "true-false-not-given",
      "note-completion"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "note-completion": [
        "text_entry"
      ]
    }
  },
  "p2-low-64": {
    "examId": "p2-low-64",
    "dataKey": "p2-low-64",
    "script": "./p2-low-64.js",
    "title": "New filter promises clean water for millions 新型泥土净水器",
    "category": "P2",
    "frequency": "高频",
    "difficultyScore": 3,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/156. P2 - New filter promises clean water for millions 新型泥土净水器/",
    "filename": "156. P2 - New filter promises clean water for millions 新型泥土净水器.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/156. P2 - New filter promises clean water for millions 新型泥土净水器.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.filter",
    "questionTypes": [
      "flow-chart",
      "true-false-not-given",
      "multiple-choice"
    ],
    "questionTypeDetails": {
      "flow-chart": [
        "text_entry"
      ],
      "true-false-not-given": [
        "single_choice"
      ],
      "multiple-choice": [
        "single_choice"
      ]
    }
  },
  "p2-low-65": {
    "examId": "p2-low-65",
    "dataKey": "p2-low-65",
    "script": "./p2-low-65.js",
    "title": "Boring Buildings 无聊建筑",
    "category": "P2",
    "frequency": "low",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/157. P2 - Boring Buildings 无聊建筑/",
    "filename": "157. P2 - Boring Buildings 无聊建筑.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/157. P2 - Boring Buildings 无聊建筑.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "table-completion",
      "matching-features",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "table-completion": [
        "single_choice"
      ],
      "matching-features": [
        "option_mapping"
      ],
      "summary-completion": [
        "text_entry"
      ]
    }
  },
  "p3-medium-66": {
    "examId": "p3-medium-66",
    "dataKey": "p3-medium-66",
    "script": "./p3-medium-66.js",
    "title": "Mercator - The Map Maker 地理制图师",
    "category": "P3",
    "frequency": "中频",
    "difficultyScore": 4.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/158. P3 - Mercator - The Map Maker 地理制图师【次】/",
    "filename": "158. P3 - Mercator - The Map Maker 地理制图师【次】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/158. P3 - Mercator - The Map Maker 地理制图师.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.mercator-the-map-maker",
    "questionTypes": [
      "true-false-not-given",
      "note-completion"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "note-completion": [
        "text_entry"
      ]
    }
  },
  "p1-low-67": {
    "examId": "p1-low-67",
    "dataKey": "p1-low-67",
    "script": "./p1-low-67.js",
    "title": "Scented Plants 植物的味道",
    "category": "P1",
    "frequency": "低频",
    "difficultyScore": 3,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/159. P1 - Scented Plants 植物的味道/",
    "filename": "159. P1 - Scented Plants 植物的味道.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/159. P1 - Scented Plants 植物的味道.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b008.p1-063.scented-plants",
    "questionTypes": [
      "matching-information",
      "multiple-choice",
      "true-false-not-given"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "multiple-choice": [
        "single_choice"
      ],
      "true-false-not-given": [
        "single_choice"
      ]
    }
  },
  "p1-low-68": {
    "examId": "p1-low-68",
    "dataKey": "p1-low-68",
    "script": "./p1-low-68.js",
    "title": "The Clipper Races 帆船竞速",
    "category": "P1",
    "frequency": "低频",
    "difficultyScore": 2.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/16. P1 - The Clipper Races 帆船竞速/",
    "filename": "16. P1 - The Clipper Races 帆船竞速.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/16. P1 - The Clipper Races 帆船竞速.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b008.p1-045.clipper-races",
    "questionTypes": [
      "true-false-not-given",
      "note-completion"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "note-completion": [
        "text_entry"
      ]
    }
  },
  "p1-low-69": {
    "examId": "p1-low-69",
    "dataKey": "p1-low-69",
    "script": "./p1-low-69.js",
    "title": "An important language development 楔形文字",
    "category": "P1",
    "frequency": "中频",
    "difficultyScore": 2,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/160. P1 - An important language development 楔形文字/",
    "filename": "160. P1 - An important language development 楔形文字.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/160. P1 - An important language development 楔形文字.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b003.p1-043.important-language-development",
    "questionTypes": [
      "true-false-not-given",
      "note-completion"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "note-completion": [
        "text_entry"
      ]
    }
  },
  "p1-low-70": {
    "examId": "p1-low-70",
    "dataKey": "p1-low-70",
    "script": "./p1-low-70.js",
    "title": "Fluorescence Deep sea discovery深海发光生物研究",
    "category": "P1",
    "frequency": "中频",
    "difficultyScore": 3,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/161. P1 - Fluorescence Deep sea discovery深海发光生物研究/",
    "filename": "161. P1 - Fluorescence Deep sea discovery深海发光生物研究.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/161. P1 - Deep sea discovery 深海发光生物研究.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b007.p1-058.deep-sea-discovery",
    "questionTypes": [
      "true-false-not-given",
      "note-completion"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "note-completion": [
        "text_entry"
      ]
    }
  },
  "p3-low-71": {
    "examId": "p3-low-71",
    "dataKey": "p3-low-71",
    "script": "./p3-low-71.js",
    "title": "Sea Change for Salinity 土地盐碱化",
    "category": "P3",
    "frequency": "中频",
    "difficultyScore": 4.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/162. P3 - Sea Change for Salinity 土地盐碱化/",
    "filename": "162. P3 - Sea Change for Salinity 土地盐碱化.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/162. P3 - Sea Change for Salinity 土地盐碱化.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b006.p3-054.sea-change-salinity",
    "questionTypes": [
      "matching-information",
      "matching-features",
      "multiple-choice"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "matching-features": [
        "option_mapping"
      ],
      "multiple-choice": [
        "single_choice"
      ]
    }
  },
  "p1-low-72": {
    "examId": "p1-low-72",
    "dataKey": "p1-low-72",
    "script": "./p1-low-72.js",
    "title": "How to find your way out of a food desert 城市食物荒漠",
    "category": "P1",
    "frequency": "低频",
    "difficultyScore": 2.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/163. P1 - How to find your way out of a food desert 城市食物荒漠/",
    "filename": "163. P1 - How to find your way out of a food desert 城市食物荒漠.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/163. P1 - How to find your way out of a food desert 城市食物荒漠.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b003.p1-042.food-desert",
    "questionTypes": [
      "note-completion",
      "true-false-not-given"
    ],
    "questionTypeDetails": {
      "note-completion": [
        "text_entry"
      ],
      "true-false-not-given": [
        "single_choice"
      ]
    }
  },
  "p2-low-73": {
    "examId": "p2-low-73",
    "dataKey": "p2-low-73",
    "script": "./p2-low-73.js",
    "title": "The Power of Smell 嗅觉的力量",
    "category": "P2",
    "frequency": "中频",
    "difficultyScore": 3,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/164. P2 - The Power of Smell 嗅觉的力量/",
    "filename": "164. P2 - The Power of Smell 嗅觉的力量.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/164. P2 - The Power of Smell 嗅觉的力量.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b005.p2-036.power-of-smell",
    "questionTypes": [
      "matching-information",
      "matching-features",
      "sentence-completion"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "matching-features": [
        "option_mapping"
      ],
      "sentence-completion": [
        "text_entry"
      ]
    }
  },
  "p3-low-74": {
    "examId": "p3-low-74",
    "dataKey": "p3-low-74",
    "script": "./p3-low-74.js",
    "title": "The Placebo Effect5 安慰剂效应",
    "category": "P3",
    "frequency": "low",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/165. P3 - The Placebo Effect5 安慰剂效应/",
    "filename": "165. P3 - The Placebo Effect5 安慰剂效应.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/165. P3 - The Placebo Effect5 安慰剂效应.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "short-answer",
      "multiple-choice",
      "yes-no-not-given"
    ],
    "questionTypeDetails": {
      "short-answer": [
        "text_entry"
      ],
      "multiple-choice": [
        "single_choice"
      ],
      "yes-no-not-given": [
        "single_choice"
      ]
    }
  },
  "p2-low-75": {
    "examId": "p2-low-75",
    "dataKey": "p2-low-75",
    "script": "./p2-low-75.js",
    "title": "Lean Production Innovation 精益生产",
    "category": "P2",
    "frequency": "低频",
    "frequencyMonth": "2026-11",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/166. P2 - Lean Production Innovation 精益生产/",
    "filename": "166. P2 - Lean Production Innovation 精益生产.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/166. P2 - Lean Production Innovation 精益生产.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "heading-matching",
      "sentence-completion"
    ],
    "questionTypeDetails": {
      "heading-matching": [
        "option_mapping"
      ],
      "sentence-completion": [
        "text_entry"
      ]
    }
  },
  "p3-low-76": {
    "examId": "p3-low-76",
    "dataKey": "p3-low-76",
    "script": "./p3-low-76.js",
    "title": "Sign, Baby, Sign! 美国手语",
    "category": "P3",
    "frequency": "高频",
    "difficultyScore": 3.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/167. P3 - Sign, Baby, Sign! 美国手语/",
    "filename": "167. P3 - Sign, Baby, Sign! 美国手语.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/167. P3 - Sign, Baby, Sign! 美国手语.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "questionTypes": [
      "matching-information",
      "true-false-not-given"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "true-false-not-given": [
        "single_choice"
      ]
    },
    "zyzPassageId": "passage.owner.20261004.intake2.f13"
  },
  "p2-low-77": {
    "examId": "p2-low-77",
    "dataKey": "p2-low-77",
    "script": "./p2-low-77.js",
    "title": "Mammoth Kill 猛犸象的灭绝",
    "category": "P2",
    "frequency": "低频",
    "difficultyScore": 3.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/168. P2 - Mammoth Kill 猛犸象的灭绝/",
    "filename": "168. P2 - Mammoth Kill 猛犸象的灭绝.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/168. P2 - Mammoth Kill 猛犸象的灭绝.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b008.p2-023.mammoth-kill",
    "questionTypes": [
      "summary-completion",
      "matching-features"
    ],
    "questionTypeDetails": {
      "summary-completion": [
        "text_entry"
      ],
      "matching-features": [
        "option_mapping"
      ]
    }
  },
  "p3-low-78": {
    "examId": "p3-low-78",
    "dataKey": "p3-low-78",
    "script": "./p3-low-78.js",
    "title": "The Costs of Brand Loyalty 品牌忠诚的代价",
    "category": "P3",
    "frequency": "中频",
    "difficultyScore": 4.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/169. P3 - The Costs of Brand Loyalty 品牌忠诚的代价/",
    "filename": "169. P3 - The Costs of Brand Loyalty 品牌忠诚的代价.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/169. P3 - The Costs of Brand Loyalty 品牌忠诚的代价.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b007.p3-049.the-costs-of-brand-loyalty",
    "questionTypes": [
      "multiple-choice",
      "yes-no-not-given",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "multiple-choice": [
        "single_choice"
      ],
      "yes-no-not-given": [
        "single_choice"
      ],
      "summary-completion": [
        "option_mapping"
      ]
    }
  },
  "p1-high-79": {
    "examId": "p1-high-79",
    "dataKey": "p1-high-79",
    "script": "./p1-high-79.js",
    "title": "The Development of The Silk Industry 丝绸产业发展",
    "category": "P1",
    "frequency": "高频",
    "difficultyScore": 2,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/17. P1 - The Development of The Silk Industry 丝绸产业发展【高】/",
    "filename": "17. P1 - The Development of The Silk Industry 丝绸产业发展【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/17. P1 - The Development of The Silk Industry 丝绸产业发展.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b003.p1-038.silk-industry",
    "questionTypes": [
      "note-completion",
      "true-false-not-given"
    ],
    "questionTypeDetails": {
      "note-completion": [
        "text_entry"
      ],
      "true-false-not-given": [
        "single_choice"
      ]
    }
  },
  "p1-low-80": {
    "examId": "p1-low-80",
    "dataKey": "p1-low-80",
    "script": "./p1-low-80.js",
    "title": "The unsung sense 被低估的嗅觉",
    "category": "P1",
    "frequency": "低频",
    "difficultyScore": 3,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/170. P1 - The unsung sense 被低估的嗅觉/",
    "filename": "170. P1 - The unsung sense 被低估的嗅觉.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/170. P1 - The unsung sense 被低估的嗅觉.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b003.p1-048.unsung-sense",
    "questionTypes": [
      "note-completion",
      "true-false-not-given"
    ],
    "questionTypeDetails": {
      "note-completion": [
        "text_entry"
      ],
      "true-false-not-given": [
        "single_choice"
      ]
    }
  },
  "p1-low-81": {
    "examId": "p1-low-81",
    "dataKey": "p1-low-81",
    "script": "./p1-low-81.js",
    "title": "Salt  盐的历史",
    "category": "P1",
    "frequency": "low",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/171. P1 - Salt  盐的历史/",
    "filename": "171. P1 - Salt  盐的历史.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/171. P1 - Salt  盐的历史.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "true-false-not-given",
      "sentence-completion",
      "diagram-labelling"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "sentence-completion": [
        "text_entry"
      ],
      "diagram-labelling": [
        "text_entry"
      ]
    }
  },
  "p1-high-82": {
    "examId": "p1-high-82",
    "dataKey": "p1-high-82",
    "script": "./p1-high-82.js",
    "title": "Think Small 微观科学",
    "category": "P1",
    "frequency": "低频",
    "difficultyScore": 2.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/172. P1 - Think Small 微观科学【高】/",
    "filename": "172. P1 - Think Small 微观科学.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/172. P1 - Think Small 微观科学.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b007.p1-055.think-small",
    "questionTypes": [
      "true-false-not-given",
      "note-completion"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "note-completion": [
        "text_entry"
      ]
    }
  },
  "p3-low-83": {
    "examId": "p3-low-83",
    "dataKey": "p3-low-83",
    "script": "./p3-low-83.js",
    "title": "1018纸笔 Looking for inspiration 寻找灵感",
    "category": "P3",
    "frequency": "low",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/173. 1018纸笔 P3 - Looking for inspiration 寻找灵感/",
    "filename": "173. 1018纸笔 P3 - Looking for inspiration 寻找灵感.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/173. P3(1018纸笔 ) - Looking for inspiration 寻找灵感.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "matching-features",
      "summary-completion",
      "true-false-not-given"
    ],
    "questionTypeDetails": {
      "matching-features": [
        "option_mapping"
      ],
      "summary-completion": [
        "text_entry"
      ],
      "true-false-not-given": [
        "single_choice"
      ]
    }
  },
  "p1-low-84": {
    "examId": "p1-low-84",
    "dataKey": "p1-low-84",
    "script": "./p1-low-84.js",
    "title": "Why good ideas fail TF公司",
    "category": "P1",
    "frequency": "高频",
    "difficultyScore": 2.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/174. P1 - Why good ideas fail TF公司/",
    "filename": "174. P1 - Why good ideas fail TF公司.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/174. P1 - Why good ideas fail TF公司.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b003.p1-049.why-good-ideas-fail",
    "questionTypes": [
      "true-false-not-given",
      "note-completion"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "note-completion": [
        "text_entry"
      ]
    }
  },
  "p3-low-85": {
    "examId": "p3-low-85",
    "dataKey": "p3-low-85",
    "script": "./p3-low-85.js",
    "title": "Music soothes and awes 音乐疗愈",
    "category": "P3",
    "frequency": "low",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/175. P3 - Music soothes and awes 音乐疗愈/",
    "filename": "175. P3 - Music soothes and awes 音乐疗愈.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/175. P3 - Music soothes and awes 音乐疗愈.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "yes-no-not-given",
      "multiple-choice",
      "matching-sentence-endings"
    ],
    "questionTypeDetails": {
      "yes-no-not-given": [
        "single_choice"
      ],
      "multiple-choice": [
        "single_choice"
      ],
      "matching-sentence-endings": [
        "option_mapping"
      ]
    }
  },
  "p2-medium-86": {
    "examId": "p2-medium-86",
    "dataKey": "p2-medium-86",
    "script": "./p2-medium-86.js",
    "title": "Urban Regeneration 柏林公园改造",
    "category": "P2",
    "frequency": "中频",
    "difficultyScore": 3.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/176. P2 - Urban Regeneration 柏林公园改造【次】/",
    "filename": "176. P2 - Urban Regeneration 柏林公园改造.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/176. P2 - Urban Regeneration 柏林公园改造.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b005.p2-037.urban-regeneration",
    "questionTypes": [
      "heading-matching",
      "multiple-choice",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "heading-matching": [
        "option_mapping"
      ],
      "multiple-choice": [
        "choice_set"
      ],
      "summary-completion": [
        "text_entry"
      ]
    }
  },
  "p2-low-87": {
    "examId": "p2-low-87",
    "dataKey": "p2-low-87",
    "script": "./p2-low-87.js",
    "title": "1025纸笔Speaking of Nothing [Pretest] 闲聊的意义",
    "category": "P2",
    "frequency": "low",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/177. 1025纸笔P2 - Speaking of Nothing [Pretest] 闲聊的意义/",
    "filename": "177. 1025纸笔P2 - Speaking of Nothing [Pretest] 闲聊的意义.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/177. P2（1025纸笔）[Pretest]  - Speaking of Nothing 闲聊的意义.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "heading-matching",
      "matching-features",
      "sentence-completion"
    ],
    "questionTypeDetails": {
      "heading-matching": [
        "option_mapping"
      ],
      "matching-features": [
        "option_mapping"
      ],
      "sentence-completion": [
        "text_entry"
      ]
    }
  },
  "p3-low-88": {
    "examId": "p3-low-88",
    "dataKey": "p3-low-88",
    "script": "./p3-low-88.js",
    "title": "1025纸笔Translating a key to international understanding 翻译的艺术",
    "category": "P3",
    "frequency": "low",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/178. 1025纸笔P3 - Translating a key to international understanding 翻译的艺术/",
    "filename": "178. 1025纸笔P3 - Translating a key to international understanding 翻译的艺术.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/178. P3（1025纸笔）[Pretest]  - Translating a key to international understanding 翻译的艺术.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "table-completion",
      "summary-completion",
      "matching-features",
      "multiple-choice"
    ],
    "questionTypeDetails": {
      "table-completion": [
        "single_choice"
      ],
      "summary-completion": [
        "text_entry"
      ],
      "matching-features": [
        "option_mapping"
      ],
      "multiple-choice": [
        "choice_set"
      ]
    }
  },
  "p3-high-89": {
    "examId": "p3-high-89",
    "dataKey": "p3-high-89",
    "script": "./p3-high-89.js",
    "title": "Looking at daily life in ancient Rome  古罗马的日常",
    "category": "P3",
    "frequency": "低频",
    "difficultyScore": 5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/179. P3 - Looking at daily life in ancient Rome  古罗马的日常【高】/",
    "filename": "179. P3 - Looking at daily life in ancient Rome  古罗马的日常.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/179. P3 - Looking at daily life in ancient Rome  古罗马的日常.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b006.p3-050.ancient-rome",
    "questionTypes": [
      "multiple-choice",
      "yes-no-not-given",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "multiple-choice": [
        "single_choice"
      ],
      "yes-no-not-given": [
        "single_choice"
      ],
      "summary-completion": [
        "option_mapping"
      ]
    }
  },
  "p1-high-90": {
    "examId": "p1-high-90",
    "dataKey": "p1-high-90",
    "script": "./p1-high-90.js",
    "title": "The History of Tea 茶叶的历史",
    "category": "P1",
    "frequency": "低频",
    "frequencyMonth": "2026-11",
    "difficultyScore": 2.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/18. P1 - The History of Tea 茶叶的历史【高】/",
    "filename": "18. P1 - The History of Tea 茶叶的历史【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/18. P1 - The History of Tea 茶叶的历史.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "short-answer",
      "true-false-not-given"
    ],
    "questionTypeDetails": {
      "short-answer": [
        "text_entry"
      ],
      "true-false-not-given": [
        "single_choice"
      ]
    }
  },
  "p2-high-91": {
    "examId": "p2-high-91",
    "dataKey": "p2-high-91",
    "script": "./p2-high-91.js",
    "title": "Australia’s camouflaged creatures 澳洲伪装生物",
    "category": "P2",
    "frequency": "中频",
    "difficultyScore": 3.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/180. P2 - Australia’s camouflaged creatures 澳洲伪装生物【高】/",
    "filename": "180. P2 - Australia’s camouflaged creatures 澳洲伪装生物.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/180. P2 - Australia’s camouflaged creatures 澳洲伪装生物.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b004.p2-028.camouflaged-creatures",
    "questionTypes": [
      "matching-information",
      "matching-features",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "matching-features": [
        "option_mapping"
      ],
      "summary-completion": [
        "text_entry"
      ]
    }
  },
  "p1-high-92": {
    "examId": "p1-high-92",
    "dataKey": "p1-high-92",
    "script": "./p1-high-92.js",
    "title": "Dust and the American West 美国西部尘埃",
    "category": "P1",
    "frequency": "中频",
    "difficultyScore": 3,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/181. P1 - Dust and the American West 美国西部尘埃【高】/",
    "filename": "181. P1 - Dust and the American West 美国西部尘埃.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/181. P1 - Dust and the American West 美国西部尘埃.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b002.p1-027.dust-american-west",
    "questionTypes": [
      "true-false-not-given",
      "note-completion"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "note-completion": [
        "text_entry"
      ]
    }
  },
  "p2-medium-93": {
    "examId": "p2-medium-93",
    "dataKey": "p2-medium-93",
    "script": "./p2-medium-93.js",
    "title": "Antarctic research 南极考察",
    "category": "P2",
    "frequency": "低频",
    "difficultyScore": 3.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/182. P2 - Antarctic research 南极考察【次】/",
    "filename": "182. P2 - Antarctic research 南极考察.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/182. P2 - Antarctic research 南极考察.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b005.p2-047.antarctic-research",
    "questionTypes": [
      "matching-information",
      "summary-completion",
      "matching-features"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "summary-completion": [
        "text_entry"
      ],
      "matching-features": [
        "option_mapping"
      ]
    }
  },
  "p2-low-94": {
    "examId": "p2-low-94",
    "dataKey": "p2-low-94",
    "script": "./p2-low-94.js",
    "title": "The importance of being playful 玩耍的重要性",
    "category": "P2",
    "frequency": "中频",
    "difficultyScore": 3.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/183. P2 - The importance of being playful 玩耍的重要性/",
    "filename": "183. P2 - The importance of being playful 玩耍的重要性.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/183. P2 - The importance of being playful 玩耍的重要性.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b005.p2-048.importance-being-playful",
    "questionTypes": [
      "matching-information",
      "matching-features",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "matching-features": [
        "option_mapping"
      ],
      "summary-completion": [
        "text_entry"
      ]
    }
  },
  "p3-low-95": {
    "examId": "p3-low-95",
    "dataKey": "p3-low-95",
    "script": "./p3-low-95.js",
    "title": "The strange world of sight 奇异的视觉世界",
    "category": "P3",
    "frequency": "高频",
    "difficultyScore": 5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/184. P3 - The strange world of sight 奇异的视觉世界/",
    "filename": "184. P3 - The strange world of sight 奇异的视觉世界.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/184. P3 - The strange world of sight 奇异的视觉世界.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b006.p3-006.strange-world-sight",
    "questionTypes": [
      "multiple-choice",
      "yes-no-not-given",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "multiple-choice": [
        "single_choice"
      ],
      "yes-no-not-given": [
        "single_choice"
      ],
      "summary-completion": [
        "option_mapping"
      ]
    }
  },
  "p2-low-96": {
    "examId": "p2-low-96",
    "dataKey": "p2-low-96",
    "script": "./p2-low-96.js",
    "title": "[Pretest] Why Do We Need Sleep 睡眠的目的",
    "category": "P2",
    "frequency": "low",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/185. [Pretest] P2 - Why Do We Need Sleep 睡眠的目的/",
    "filename": "185. [Pretest] P2 - Why Do We Need Sleep 睡眠的目的.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/185. [Pretest] P2 - Why Do We Need Sleep 睡眠的目的.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "short-answer",
      "multiple-choice",
      "sentence-completion"
    ],
    "questionTypeDetails": {
      "short-answer": [
        "text_entry"
      ],
      "multiple-choice": [
        "choice_set"
      ],
      "sentence-completion": [
        "text_entry"
      ]
    }
  },
  "p3-low-97": {
    "examId": "p3-low-97",
    "dataKey": "p3-low-97",
    "script": "./p3-low-97.js",
    "title": "Saving languages 拯救濒危语言",
    "category": "P3",
    "frequency": "low",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/186. P3 - Saving languages 拯救濒危语言/",
    "filename": "186. P3 - Saving languages 拯救濒危语言.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/186. P3 - Saving languages 拯救濒危语言.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "heading-matching",
      "matching-features",
      "multiple-choice"
    ],
    "questionTypeDetails": {
      "heading-matching": [
        "option_mapping"
      ],
      "matching-features": [
        "option_mapping"
      ],
      "multiple-choice": [
        "single_choice"
      ]
    }
  },
  "p3-low-98": {
    "examId": "p3-low-98",
    "dataKey": "p3-low-98",
    "script": "./p3-low-98.js",
    "title": "Petrol power an eco-revolution 交通的革命",
    "category": "P3",
    "frequency": "中频",
    "difficultyScore": 4,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/187. P3 - Petrol power an eco-revolution 交通的革命/",
    "filename": "187. P3 - Petrol power an eco-revolution 交通的革命.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/187. P3 - Petrol power an eco-revolution 交通的革命.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b006.p3-023.petrol-power",
    "questionTypes": [
      "multiple-choice",
      "summary-completion",
      "yes-no-not-given"
    ],
    "questionTypeDetails": {
      "multiple-choice": [
        "single_choice"
      ],
      "summary-completion": [
        "option_mapping"
      ],
      "yes-no-not-given": [
        "single_choice"
      ]
    }
  },
  "p1-low-99": {
    "examId": "p1-low-99",
    "dataKey": "p1-low-99",
    "script": "./p1-low-99.js",
    "title": "The history of the bar code 条形码的历史",
    "category": "P1",
    "frequency": "中频",
    "difficultyScore": 3,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/188. P1 - The history of the bar code 条形码的历史/",
    "filename": "188. P1 - The history of the bar code 条形码的历史.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/188. P1 - The history of the bar code 条形码的历史.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b002.p1-035.history-bar-code",
    "questionTypes": [
      "note-completion",
      "true-false-not-given"
    ],
    "questionTypeDetails": {
      "note-completion": [
        "text_entry"
      ],
      "true-false-not-given": [
        "single_choice"
      ]
    }
  },
  "p3-low-100": {
    "examId": "p3-low-100",
    "dataKey": "p3-low-100",
    "script": "./p3-low-100.js",
    "title": "Mirror 镜子研究",
    "category": "P3",
    "frequency": "low",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/189. P3 - Mirror 镜子研究/",
    "filename": "189. P3 - Mirror 镜子研究.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/189. P3 - Mirror 镜子研究.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "yes-no-not-given",
      "multiple-choice",
      "short-answer"
    ],
    "questionTypeDetails": {
      "yes-no-not-given": [
        "single_choice"
      ],
      "multiple-choice": [
        "single_choice"
      ],
      "short-answer": [
        "option_mapping"
      ]
    }
  },
  "p1-high-101": {
    "examId": "p1-high-101",
    "dataKey": "p1-high-101",
    "script": "./p1-high-101.js",
    "title": "The Impact of the Potato 土豆的影响",
    "category": "P1",
    "frequency": "高频",
    "difficultyScore": 1,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/19. P1 - The Impact of the Potato 土豆的影响【高】/",
    "filename": "19. P1 - The Impact of the Potato 土豆的影响【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/19. P1 - The Impact of the Potato 土豆的影响.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "true-false-not-given",
      "short-answer"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "short-answer": [
        "text_entry"
      ]
    }
  },
  "p2-low-102": {
    "examId": "p2-low-102",
    "dataKey": "p2-low-102",
    "script": "./p2-low-102.js",
    "title": "The power of music 音乐的力量",
    "category": "P2",
    "frequency": "low",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/190. P2 - The power of music 音乐的力量/",
    "filename": "190. P2 - The power of music 音乐的力量.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/190. P2 - The power of music 音乐的力量.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "table-completion",
      "summary-completion",
      "matching-features"
    ],
    "questionTypeDetails": {
      "table-completion": [
        "single_choice"
      ],
      "summary-completion": [
        "text_entry"
      ],
      "matching-features": [
        "option_mapping"
      ]
    }
  },
  "p2-low-103": {
    "examId": "p2-low-103",
    "dataKey": "p2-low-103",
    "script": "./p2-low-103.js",
    "title": "The economic effect of climate 气候对经济的影响",
    "category": "P2",
    "frequency": "低频",
    "frequencyMonth": "2026-11",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/191. P2 - The economic effect of climate 气候对经济的影响/",
    "filename": "191. P2 - The economic effect of climate 气候对经济的影响.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/191. P2 - The economic effect of climate 气候对经济的影响.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "heading-matching",
      "sentence-completion"
    ],
    "questionTypeDetails": {
      "heading-matching": [
        "option_mapping"
      ],
      "sentence-completion": [
        "text_entry"
      ]
    }
  },
  "p2-low-104": {
    "examId": "p2-low-104",
    "dataKey": "p2-low-104",
    "script": "./p2-low-104.js",
    "title": "1115纸笔Should we stop eating meat 是否应该吃素",
    "category": "P2",
    "frequency": "低频",
    "difficultyScore": 3.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/192. 1115纸笔P2 - Should we stop eating meat 是否应该吃素/",
    "filename": "192. 1115纸笔P2 - Should we stop eating meat 是否应该吃素.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/192. P2(1115纸笔) - Should we stop eating meat 是否应该吃素.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b004.p2-024.stop-eating-meat",
    "questionTypes": [
      "matching-information",
      "summary-completion",
      "matching-features"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "summary-completion": [
        "text_entry"
      ],
      "matching-features": [
        "option_mapping"
      ]
    }
  },
  "p1-high-105": {
    "examId": "p1-high-105",
    "dataKey": "p1-high-105",
    "script": "./p1-high-105.js",
    "title": "A survivor’s story 新西兰猫头鹰",
    "category": "P1",
    "frequency": "高频",
    "difficultyScore": 3,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/2. P1 - A survivor’s story 新西兰猫头鹰【高】/",
    "filename": "2. P1 - A survivor’s story 新西兰猫头鹰【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/2. P1 - A survivor’s story 新西兰猫头鹰.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b002.p1-003.survivor-story",
    "questionTypes": [
      "true-false-not-given",
      "note-completion"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "note-completion": [
        "text_entry"
      ]
    }
  },
  "p1-low-106": {
    "examId": "p1-low-106",
    "dataKey": "p1-low-106",
    "script": "./p1-low-106.js",
    "title": "The Importance of Business Cards 名片的重要性",
    "category": "P1",
    "frequency": "中频",
    "difficultyScore": 2.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/20. P1 - The Importance of Business Cards 名片的重要性/",
    "filename": "20. P1 - The Importance of Business Cards 名片的重要性.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/20. P1 - The Importance of Business Cards 名片的重要性.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b003.p1-036.business-cards",
    "questionTypes": [
      "true-false-not-given",
      "note-completion"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "note-completion": [
        "text_entry"
      ]
    }
  },
  "p1-low-107": {
    "examId": "p1-low-107",
    "dataKey": "p1-low-107",
    "script": "./p1-low-107.js",
    "title": "The life of Beatrix Potter 彼得兔作家",
    "category": "P1",
    "frequency": "低频",
    "difficultyScore": 2.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/21. P1 - The life of Beatrix Potter 彼得兔作家/",
    "filename": "21. P1 - The life of Beatrix Potter 彼得兔作家.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/21. P1 - The life of Beatrix Potter 彼得兔作家.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b010.p1-079.the-life-of-beatrix-potter",
    "questionTypes": [
      "note-completion",
      "true-false-not-given"
    ],
    "questionTypeDetails": {
      "note-completion": [
        "text_entry"
      ],
      "true-false-not-given": [
        "single_choice"
      ]
    }
  },
  "p1-low-108": {
    "examId": "p1-low-108",
    "dataKey": "p1-low-108",
    "script": "./p1-low-108.js",
    "title": "The nature of Yawning 打哈欠的本质",
    "category": "P1",
    "frequency": "low",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/22. P1 - The nature of Yawning 打哈欠的本质/",
    "filename": "22. P1 - The nature of Yawning 打哈欠的本质.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/22. P1 - The nature of Yawning 打哈欠的本质.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "table-completion",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "table-completion": [
        "single_choice"
      ],
      "summary-completion": [
        "text_entry"
      ]
    }
  },
  "p1-low-109": {
    "examId": "p1-low-109",
    "dataKey": "p1-low-109",
    "script": "./p1-low-109.js",
    "title": "The Origin of Paper 造纸术起源",
    "category": "P1",
    "frequency": "低频",
    "difficultyScore": 2.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/23. P1 - The Origin of Paper 造纸术起源/",
    "filename": "23. P1 - The Origin of Paper 造纸术起源.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/23. P1 - The Origin of Paper 造纸术起源.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b011.new-010.the-origin-of-paper",
    "questionTypes": [
      "true-false-not-given",
      "table-completion"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "table-completion": [
        "text_entry"
      ]
    }
  },
  "p1-high-110": {
    "examId": "p1-high-110",
    "dataKey": "p1-high-110",
    "script": "./p1-high-110.js",
    "title": "The Pearls 珍珠",
    "category": "P1",
    "frequency": "高频",
    "difficultyScore": 3,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/24. P1 - The Pearls 珍珠【高】/",
    "filename": "24. P1 - The Pearls 珍珠【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/24. P1 - The Pearls 珍珠.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "table-completion",
      "summary-completion",
      "true-false-not-given"
    ],
    "questionTypeDetails": {
      "table-completion": [
        "single_choice"
      ],
      "summary-completion": [
        "option_mapping"
      ],
      "true-false-not-given": [
        "single_choice"
      ]
    }
  },
  "p1-low-111": {
    "examId": "p1-low-111",
    "dataKey": "p1-low-111",
    "script": "./p1-low-111.js",
    "title": "The Rise and Fall of Detective Stories 侦探小说的兴衰",
    "category": "P1",
    "frequency": "低频",
    "difficultyScore": 3,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/25. P1 - The Rise and Fall of Detective Stories 侦探小说的兴衰/",
    "filename": "25. P1 - The Rise and Fall of Detective Stories 侦探小说的兴衰.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/25. P1 - The Rise and Fall of Detective Stories 侦探小说的兴衰.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b008.p1-064.rise-fall-detective-stories",
    "questionTypes": [
      "true-false-not-given",
      "table-completion"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "table-completion": [
        "text_entry"
      ]
    }
  },
  "p1-low-112": {
    "examId": "p1-low-112",
    "dataKey": "p1-low-112",
    "script": "./p1-low-112.js",
    "title": "The Tuatara of New Zealand 新西兰蜥蜴",
    "category": "P1",
    "frequency": "低频",
    "difficultyScore": 2,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/26. P1 - The Tuatara of New Zealand 新西兰蜥蜴/",
    "filename": "26. P1 - The Tuatara of New Zealand 新西兰蜥蜴.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/26. P1 - The Tuatara of New Zealand 新西兰蜥蜴.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b008.p1-065.tuatara-new-zealand",
    "questionTypes": [
      "true-false-not-given",
      "note-completion"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "note-completion": [
        "text_entry"
      ]
    }
  },
  "p1-low-113": {
    "examId": "p1-low-113",
    "dataKey": "p1-low-113",
    "script": "./p1-low-113.js",
    "title": "Thomas Young The last man who knew everything 托马斯·杨",
    "category": "P1",
    "frequency": "低频",
    "difficultyScore": 2.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/27. P1 - Thomas Young The last man who knew everything 托马斯·杨/",
    "filename": "27. P1 - Thomas Young The last man who knew everything 托马斯·杨.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/27. P1 - Thomas Young The last man who knew everything 托马斯·杨.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b007.p1-061.the-last-man-who-knew-everything",
    "questionTypes": [
      "true-false-not-given",
      "short-answer"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "short-answer": [
        "text_entry"
      ]
    }
  },
  "p1-low-114": {
    "examId": "p1-low-114",
    "dataKey": "p1-low-114",
    "script": "./p1-low-114.js",
    "title": "Triumph of the City 城市的胜利",
    "category": "P1",
    "frequency": "中频",
    "difficultyScore": 2.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/28. P1 - Triumph of the City 城市的胜利/",
    "filename": "28. P1 - Triumph of the City 城市的胜利.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/28. P1 - Triumph of the City 城市的胜利.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b007.p1-052.triumph-of-the-city",
    "questionTypes": [
      "note-completion",
      "true-false-not-given"
    ],
    "questionTypeDetails": {
      "note-completion": [
        "text_entry"
      ],
      "true-false-not-given": [
        "single_choice"
      ]
    }
  },
  "p1-medium-115": {
    "examId": "p1-medium-115",
    "dataKey": "p1-medium-115",
    "script": "./p1-medium-115.js",
    "title": "Tunnelling under the Thames",
    "category": "P1",
    "frequency": "高频",
    "difficultyScore": 2,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/29. P1 - Tunnelling under the Thames 泰晤士河隧道【次】/",
    "filename": "29. P1 - Tunnelling under the Thames 泰晤士河隧道【次】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/29. P1 - Tunnelling under the Thames 泰晤士河隧道.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b002.p1-022.tunnelling-thames",
    "questionTypes": [
      "true-false-not-given",
      "note-completion"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "note-completion": [
        "text_entry"
      ]
    }
  },
  "p1-low-116": {
    "examId": "p1-low-116",
    "dataKey": "p1-low-116",
    "script": "./p1-low-116.js",
    "title": "Advertising Needs Attention 广告的吸引力",
    "category": "P1",
    "frequency": "low",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/3. P1 - Advertising Needs Attention 广告的吸引力/",
    "filename": "3. P1 - Advertising Needs Attention 广告的吸引力.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/3. P1 - Advertising Needs Attention 广告的吸引力.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "true-false-not-given",
      "sentence-completion"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "sentence-completion": [
        "text_entry"
      ]
    }
  },
  "p1-medium-117": {
    "examId": "p1-medium-117",
    "dataKey": "p1-medium-117",
    "script": "./p1-medium-117.js",
    "title": "What Lucy Taught Us 露西化石",
    "category": "P1",
    "frequency": "高频",
    "difficultyScore": 3,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/30. P1 - What Lucy Taught Us 露西化石【次】/",
    "filename": "30. P1 - What Lucy Taught Us 露西化石【次】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/30. P1 - What Lucy Taught Us 露西化石.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b002.p1-018.what-lucy-taught-us",
    "questionTypes": [
      "true-false-not-given",
      "note-completion"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "note-completion": [
        "text_entry"
      ]
    }
  },
  "p1-high-118": {
    "examId": "p1-high-118",
    "dataKey": "p1-high-118",
    "script": "./p1-high-118.js",
    "title": "William Gilbert and Magnetism 电磁学之父",
    "category": "P1",
    "frequency": "高频",
    "difficultyScore": 3,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/31. P1 - William Gilbert and Magnetism 电磁学之父【高】/",
    "filename": "31. P1 - William Gilbert and Magnetism 电磁学之父【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/31. P1 - William Gilbert and Magnetism 电磁学之父.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "heading-matching",
      "yes-no-not-given",
      "multiple-choice"
    ],
    "questionTypeDetails": {
      "heading-matching": [
        "option_mapping"
      ],
      "yes-no-not-given": [
        "single_choice"
      ],
      "multiple-choice": [
        "choice_set"
      ]
    },
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.owner.20261005.adjudication.n066"
  },
  "p1-medium-119": {
    "examId": "p1-medium-119",
    "dataKey": "p1-medium-119",
    "script": "./p1-medium-119.js",
    "title": "Wood 新西兰木材产业",
    "category": "P1",
    "frequency": "低频",
    "difficultyScore": 2,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/32. P1 - Wood 新西兰木材产业【次】/",
    "filename": "32. P1 - Wood 新西兰木材产业【次】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/32. P1 - Wood 新西兰木材产业.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b003.p1-053.wood",
    "questionTypes": [
      "true-false-not-given",
      "short-answer"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "short-answer": [
        "text_entry"
      ]
    }
  },
  "p2-high-120": {
    "examId": "p2-high-120",
    "dataKey": "p2-high-120",
    "script": "./p2-high-120.js",
    "title": "A new look for Talbot Park 奥克兰社区改造",
    "category": "P2",
    "frequency": "高频",
    "difficultyScore": 4,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/33. P2 - A new look for Talbot Park 奥克兰社区改造【高】/",
    "filename": "ai_studio_code (9).html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/33. P2 - A new look for Talbot Park 奥克兰社区改造.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b004.p2-014.talbot-park",
    "questionTypes": [
      "heading-matching",
      "matching-features",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "heading-matching": [
        "option_mapping"
      ],
      "matching-features": [
        "option_mapping"
      ],
      "summary-completion": [
        "text_entry"
      ]
    }
  },
  "p2-medium-121": {
    "examId": "p2-medium-121",
    "dataKey": "p2-medium-121",
    "script": "./p2-medium-121.js",
    "title": "A unique golden textile 蜘蛛丝",
    "category": "P2",
    "frequency": "低频",
    "difficultyScore": 3.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/34. P2 - A unique golden textile 蜘蛛丝【次】/",
    "filename": "34. P2 - A unique golden textile 蜘蛛丝【次】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/34. P2 - A unique golden textile 蜘蛛丝.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b004.p2-002.golden-textile",
    "questionTypes": [
      "heading-matching",
      "matching-features",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "heading-matching": [
        "option_mapping"
      ],
      "matching-features": [
        "option_mapping"
      ],
      "summary-completion": [
        "text_entry"
      ]
    }
  },
  "p2-low-122": {
    "examId": "p2-low-122",
    "dataKey": "p2-low-122",
    "script": "./p2-low-122.js",
    "title": "Biophilic Design 亲自然设计",
    "category": "P2",
    "frequency": "中频",
    "difficultyScore": 3.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/35. P2 - Biophilic Design 亲自然设计/",
    "filename": "35. P2 - Biophilic Design 亲自然设计.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/35. P2 - Biophilic Design 亲自然设计.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b005.p2-040.biophilic-design",
    "questionTypes": [
      "matching-information",
      "sentence-completion",
      "multiple-choice"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "sentence-completion": [
        "text_entry"
      ],
      "multiple-choice": [
        "choice_set"
      ]
    }
  },
  "p2-high-123": {
    "examId": "p2-high-123",
    "dataKey": "p2-high-123",
    "script": "./p2-high-123.js",
    "title": "Bird Migration 鸟类迁徙",
    "category": "P2",
    "frequency": "高频",
    "difficultyScore": 3.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/36. P2 - Bird Migration 鸟类迁徙【高】/",
    "filename": "36. P2 - Bird Migration 鸟类迁徙【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/36. P2 - Bird Migration 鸟类迁徙.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b004.p2-010.bird-migration",
    "questionTypes": [
      "heading-matching",
      "multiple-choice",
      "sentence-completion"
    ],
    "questionTypeDetails": {
      "heading-matching": [
        "option_mapping"
      ],
      "multiple-choice": [
        "choice_set"
      ],
      "sentence-completion": [
        "text_entry"
      ]
    }
  },
  "p2-high-124": {
    "examId": "p2-high-124",
    "dataKey": "p2-high-124",
    "script": "./p2-high-124.js",
    "title": "Corporate Social Responsibility  企业社会责任",
    "category": "P2",
    "frequency": "高频",
    "difficultyScore": 3.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/37. P2 - Corporate Social Responsibility  企业社会责任【高】/",
    "filename": "37. P2 - Corporate Social Responsibility  企业社会责任【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/37. P2 - Corporate Social Responsibility  企业社会责任.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b007.p2-008.corporate-social-responsibility",
    "questionTypes": [
      "heading-matching",
      "summary-completion",
      "matching-features"
    ],
    "questionTypeDetails": {
      "heading-matching": [
        "option_mapping"
      ],
      "summary-completion": [
        "text_entry"
      ],
      "matching-features": [
        "option_mapping"
      ]
    }
  },
  "p2-low-125": {
    "examId": "p2-low-125",
    "dataKey": "p2-low-125",
    "script": "./p2-low-125.js",
    "title": "Egypt’s ancient boat-builders 古埃及造船",
    "category": "P2",
    "frequency": "low",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/38. P2 - Egypt’s ancient boat-builders 古埃及造船/",
    "filename": "38. P2 - Egypt’s ancient boat-builders 古埃及造船.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/38. P2 - Egypt’s ancient boat-builders 古埃及造船.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "table-completion",
      "sentence-completion",
      "matching-features"
    ],
    "questionTypeDetails": {
      "table-completion": [
        "single_choice"
      ],
      "sentence-completion": [
        "text_entry"
      ],
      "matching-features": [
        "option_mapping"
      ]
    }
  },
  "p2-medium-126": {
    "examId": "p2-medium-126",
    "dataKey": "p2-medium-126",
    "script": "./p2-medium-126.js",
    "title": "How are deserts formed 沙漠成因",
    "category": "P2",
    "frequency": "低频",
    "frequencyMonth": "2026-11",
    "difficultyScore": 3,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/39. P2 - How are deserts formed 沙漠成因【次】/",
    "filename": "39. P2 - How are deserts formed 沙漠成因【次】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/39. P2 - How are deserts formed 沙漠成因.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "table-completion",
      "true-false-not-given"
    ],
    "questionTypeDetails": {
      "table-completion": [
        "single_choice"
      ],
      "true-false-not-given": [
        "single_choice"
      ]
    }
  },
  "p1-low-127": {
    "examId": "p1-low-127",
    "dataKey": "p1-low-127",
    "script": "./p1-low-127.js",
    "title": "Ambergris 龙涎香",
    "category": "P1",
    "frequency": "中频",
    "difficultyScore": 3,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/4. P1 - Ambergris 龙涎香/",
    "filename": "4. P1 - Ambergris 龙涎香.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/4. P1 - Ambergris 龙涎香.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.matching-variants.features-main.ambergris",
    "questionTypes": [
      "classification",
      "flow-chart",
      "true-false-not-given"
    ],
    "questionTypeDetails": {
      "classification": [
        "option_mapping"
      ],
      "flow-chart": [
        "text_entry"
      ],
      "true-false-not-given": [
        "single_choice"
      ]
    }
  },
  "p2-high-128": {
    "examId": "p2-high-128",
    "dataKey": "p2-high-128",
    "script": "./p2-high-128.js",
    "title": "How Well Do We Concentrate_  多任务处理",
    "category": "P2",
    "frequency": "低频",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/40. P2 - How Well Do We Concentrate_  多任务处理【高】/",
    "filename": "40. P2 - How Well Do We Concentrate_  多任务处理【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/40. P2 - How Well Do We Concentrate_  多任务处理.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b007.p2-050.how-well-do-people-concentrate",
    "questionTypes": [
      "matching-information",
      "matching-features",
      "sentence-completion"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "matching-features": [
        "option_mapping"
      ],
      "sentence-completion": [
        "text_entry"
      ]
    }
  },
  "p2-medium-129": {
    "examId": "p2-medium-129",
    "dataKey": "p2-medium-129",
    "script": "./p2-medium-129.js",
    "title": "Intelligent behaviour in birds 鸟类智慧行为",
    "category": "P2",
    "frequency": "低频",
    "difficultyScore": 3.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/41. P2 - Intelligent behaviour in birds 鸟类智慧行为【次】/",
    "filename": "41. P2 - Intelligent behaviour in birds 鸟类智慧行为【次】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/41. P2 - Intelligent behaviour in birds 鸟类智慧行为.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b007.p2-058.intelligent-behaviour-in-birds",
    "questionTypes": [
      "heading-matching",
      "matching-features"
    ],
    "questionTypeDetails": {
      "heading-matching": [
        "option_mapping"
      ],
      "matching-features": [
        "option_mapping"
      ]
    }
  },
  "p2-high-130": {
    "examId": "p2-high-130",
    "dataKey": "p2-high-130",
    "script": "./p2-high-130.js",
    "title": "Investment in shares versus investment in other assets 回报数据分析",
    "category": "P2",
    "frequency": "低频",
    "difficultyScore": 4,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/42. P2 - Investment in shares versus investment in other assets 回报数据分析【高】/",
    "filename": "42. P2 - Investment in shares versus investment in other assets 回报数据分析【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/42. P2 - Investment in shares versus investment in other assets 回报数据分析.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b008.p2-063.investment-shares-versus-other-assets",
    "questionTypes": [
      "heading-matching",
      "matching-features",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "heading-matching": [
        "option_mapping"
      ],
      "matching-features": [
        "option_mapping"
      ],
      "summary-completion": [
        "text_entry"
      ]
    }
  },
  "p2-high-131": {
    "examId": "p2-high-131",
    "dataKey": "p2-high-131",
    "script": "./p2-high-131.js",
    "title": "Learning from the Romans 罗马混凝土",
    "category": "P2",
    "frequency": "低频",
    "difficultyScore": 3.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/43. P2 - Learning from the Romans 罗马混凝土【高】/",
    "filename": "43. P2 - Learning from the Romans 罗马混凝土【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/43. P2 - Learning from the Romans 罗马混凝土.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b004.p2-007.learning-from-the-romans",
    "questionTypes": [
      "matching-information",
      "multiple-choice",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "multiple-choice": [
        "choice_set"
      ],
      "summary-completion": [
        "text_entry"
      ]
    }
  },
  "p2-low-132": {
    "examId": "p2-low-132",
    "dataKey": "p2-low-132",
    "script": "./p2-low-132.js",
    "title": "Orientation of Birds 鸟类的定位能力",
    "category": "P2",
    "frequency": "low",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/44. P2 - Orientation of Birds 鸟类的定位能力/",
    "filename": "44. P2 - Orientation of Birds 鸟类的定位能力.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/44. P2 - Orientation of Birds 鸟类的定位能力.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "summary-completion",
      "table-completion",
      "matching-features"
    ],
    "questionTypeDetails": {
      "summary-completion": [
        "text_entry"
      ],
      "table-completion": [
        "single_choice"
      ],
      "matching-features": [
        "option_mapping"
      ]
    }
  },
  "p2-high-133": {
    "examId": "p2-high-133",
    "dataKey": "p2-high-133",
    "script": "./p2-high-133.js",
    "title": "Playing soccer 街头足球",
    "category": "P2",
    "frequency": "高频",
    "difficultyScore": 3.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/45. P2 - Playing soccer 街头足球【高】/",
    "filename": "45. P2 - Playing soccer 街头足球【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/45. P2 - Playing soccer 街头足球.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b004.p2-006.playing-soccer",
    "questionTypes": [
      "matching-information",
      "multiple-choice",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "multiple-choice": [
        "choice_set"
      ],
      "summary-completion": [
        "text_entry"
      ]
    }
  },
  "p2-high-134": {
    "examId": "p2-high-134",
    "dataKey": "p2-high-134",
    "script": "./p2-high-134.js",
    "title": "Roller coaster 过山车",
    "category": "P2",
    "frequency": "高频",
    "difficultyScore": 3,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/46. P2 - Roller coaster 过山车【高】/",
    "filename": "46. P2 - Roller coaster 过山车【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/46. P2 - Roller coaster 过山车.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.diagram.roller",
    "questionTypes": [
      "diagram-labelling",
      "summary-completion",
      "true-false-not-given"
    ],
    "questionTypeDetails": {
      "diagram-labelling": [
        "text_entry"
      ],
      "summary-completion": [
        "text_entry"
      ],
      "true-false-not-given": [
        "single_choice"
      ]
    }
  },
  "p2-low-135": {
    "examId": "p2-low-135",
    "dataKey": "p2-low-135",
    "script": "./p2-low-135.js",
    "title": "Skyscraper Farming 摩天大楼种植",
    "category": "P2",
    "frequency": "低频",
    "frequencyMonth": "2026-11",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/47. P2 - Skyscraper Farming 摩天大楼种植/",
    "filename": "47. P2 - Skyscraper Farming 摩天大楼种植.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/47. P2 - Skyscraper Farming 摩天大楼种植.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "heading-matching",
      "short-answer",
      "multiple-choice"
    ],
    "questionTypeDetails": {
      "heading-matching": [
        "option_mapping"
      ],
      "short-answer": [
        "text_entry"
      ],
      "multiple-choice": [
        "single_choice"
      ]
    }
  },
  "p2-high-136": {
    "examId": "p2-high-136",
    "dataKey": "p2-high-136",
    "script": "./p2-high-136.js",
    "title": "Solving the problem of waste disposal 垃圾处理",
    "category": "P2",
    "frequency": "低频",
    "difficultyScore": 3.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/48. P2 - Solving the problem of waste disposal 垃圾处理【高】/",
    "filename": "48. P2 - Solving the problem of waste disposal 垃圾处理【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/48. P2 - Solving the problem of waste disposal 垃圾处理.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b004.p2-011.waste-disposal",
    "questionTypes": [
      "heading-matching",
      "matching-features",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "heading-matching": [
        "option_mapping"
      ],
      "matching-features": [
        "option_mapping"
      ],
      "summary-completion": [
        "text_entry"
      ]
    }
  },
  "p2-high-137": {
    "examId": "p2-high-137",
    "dataKey": "p2-high-137",
    "script": "./p2-high-137.js",
    "title": "Surviving city life 动物适应城市",
    "category": "P2",
    "frequency": "中频",
    "difficultyScore": 3.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/49. P2 - Surviving city life 动物适应城市【高】/",
    "filename": "49. P2 - Surviving city life 动物适应城市【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/49. P2 - Surviving city life 动物适应城市.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b005.p2-046.surviving-city-life",
    "questionTypes": [
      "heading-matching",
      "matching-features",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "heading-matching": [
        "option_mapping"
      ],
      "matching-features": [
        "option_mapping"
      ],
      "summary-completion": [
        "text_entry"
      ]
    }
  },
  "p1-low-138": {
    "examId": "p1-low-138",
    "dataKey": "p1-low-138",
    "script": "./p1-low-138.js",
    "title": "Australian artist Margaret Preston 澳大利亚艺术家",
    "category": "P1",
    "frequency": "low",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/5. P1 - Australian artist Margaret Preston 澳大利亚艺术家/",
    "filename": "5. P1 - Australian artist Margaret Preston 澳大利亚艺术家.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/5. P1 - Australian artist Margaret Preston 澳大利亚艺术家.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "true-false-not-given",
      "sentence-completion"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "sentence-completion": [
        "text_entry"
      ]
    }
  },
  "p2-high-139": {
    "examId": "p2-high-139",
    "dataKey": "p2-high-139",
    "script": "./p2-high-139.js",
    "title": "The conquest of malaria in Italy 意大利疟疾防治",
    "category": "P2",
    "frequency": "高频",
    "difficultyScore": 3.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/50. P2 - The conquest of malaria in Italy 意大利疟疾防治【高】/",
    "filename": "50. P2 - The conquest of malaria in Italy 意大利疟疾防治【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/50. P2 - The conquest of malaria in Italy 意大利疟疾防治.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b005.p2-033.malaria-italy",
    "questionTypes": [
      "summary-completion",
      "true-false-not-given",
      "matching-information"
    ],
    "questionTypeDetails": {
      "summary-completion": [
        "text_entry"
      ],
      "true-false-not-given": [
        "single_choice"
      ],
      "matching-information": [
        "option_mapping"
      ]
    }
  },
  "p2-low-140": {
    "examId": "p2-low-140",
    "dataKey": "p2-low-140",
    "script": "./p2-low-140.js",
    "title": "The dingo debate 澳洲野犬",
    "category": "P2",
    "frequency": "低频",
    "difficultyScore": 3.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/51. P2 - The dingo debate 澳洲野犬/",
    "filename": "51. P2 - The dingo debate 澳洲野犬.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/51. P2 - The dingo debate 澳洲野犬_澳洲野狗.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b008.p2-064.the-dingo-debate",
    "questionTypes": [
      "matching-information",
      "matching-features",
      "sentence-completion"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "matching-features": [
        "option_mapping"
      ],
      "sentence-completion": [
        "text_entry"
      ]
    }
  },
  "p2-high-141": {
    "examId": "p2-high-141",
    "dataKey": "p2-high-141",
    "script": "./p2-high-141.js",
    "title": "The fascinating world of attine ants 切叶蚁",
    "category": "P2",
    "frequency": "低频",
    "difficultyScore": 4,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/52. P2 - The fascinating world of attine ants 切叶蚁【高】/",
    "filename": "52. P2 - The fascinating world of attine ants 切叶蚁【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/52. P2 - The fascinating world of attine ants 切叶蚁.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b004.p2-009.attine-ants",
    "questionTypes": [
      "matching-information",
      "classification",
      "multiple-choice"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "classification": [
        "option_mapping"
      ],
      "multiple-choice": [
        "single_choice"
      ]
    }
  },
  "p2-low-142": {
    "examId": "p2-low-142",
    "dataKey": "p2-low-142",
    "script": "./p2-low-142.js",
    "title": "The fashion industry 时尚产业",
    "category": "P2",
    "frequency": "中频",
    "difficultyScore": 3,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/53. P2 - The fashion industry 时尚产业/",
    "filename": "53. P2 - The fashion industry 时尚产业.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/53. P2 - The fashion industry 时尚产业.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b004.p2-018.fashion-industry",
    "questionTypes": [
      "heading-matching",
      "summary-completion",
      "multiple-choice"
    ],
    "questionTypeDetails": {
      "heading-matching": [
        "option_mapping"
      ],
      "summary-completion": [
        "text_entry"
      ],
      "multiple-choice": [
        "choice_set"
      ]
    }
  },
  "p2-low-143": {
    "examId": "p2-low-143",
    "dataKey": "p2-low-143",
    "script": "./p2-low-143.js",
    "title": "The impact of invasive species 入侵物种的影响",
    "category": "P2",
    "frequency": "低频",
    "difficultyScore": 3.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/54. P2 - The impact of invasive species 入侵物种的影响/",
    "filename": "54. P2 - The impact of invasive species 入侵物种的影响.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/54. P2 - The impact of invasive species 入侵物种的影响.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b005.p2-051.invasive-species",
    "questionTypes": [
      "matching-information",
      "multiple-choice",
      "sentence-completion"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "multiple-choice": [
        "choice_set"
      ],
      "sentence-completion": [
        "text_entry"
      ]
    }
  },
  "p2-medium-144": {
    "examId": "p2-medium-144",
    "dataKey": "p2-medium-144",
    "script": "./p2-medium-144.js",
    "title": "The plan to bring an asteroid to Earth 捕获小行星",
    "category": "P2",
    "frequency": "中频",
    "difficultyScore": 3.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/55. P2 - The plan to bring an asteroid to Earth 捕获小行星【次】/",
    "filename": "55. P2 - The plan to bring an asteroid to Earth 捕获小行星【次】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/55. P2 - The plan to bring an asteroid to Earth 捕获小行星.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b005.p2-034.asteroid-earth",
    "questionTypes": [
      "heading-matching",
      "matching-features",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "heading-matching": [
        "option_mapping"
      ],
      "matching-features": [
        "option_mapping"
      ],
      "summary-completion": [
        "text_entry"
      ]
    }
  },
  "p2-high-145": {
    "examId": "p2-high-145",
    "dataKey": "p2-high-145",
    "script": "./p2-high-145.js",
    "title": "The return of monkey life 猴群回归",
    "category": "P2",
    "frequency": "低频",
    "difficultyScore": 4,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/56. P2 - The return of monkey life 猴群回归【高】/",
    "filename": "56. P2 - The return of monkey life 猴群回归【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/56. P2 - The return of monkey life 猴群回归.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b005.p2-035.return-monkey-life",
    "questionTypes": [
      "matching-information",
      "summary-completion",
      "matching-features"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "summary-completion": [
        "text_entry"
      ],
      "matching-features": [
        "option_mapping"
      ]
    }
  },
  "p2-medium-146": {
    "examId": "p2-medium-146",
    "dataKey": "p2-medium-146",
    "script": "./p2-medium-146.js",
    "title": "The Tasmanian Tiger 袋狼",
    "category": "P2",
    "frequency": "高频",
    "difficultyScore": 3.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/57. P2 - The Tasmanian Tiger 袋狼【次】/",
    "filename": "57. P2 - The Tasmanian Tiger 袋狼【次】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/57. P2 - The Tasmanian Tiger 袋狼.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b004.p2-003.tasmanian-tiger",
    "questionTypes": [
      "summary-completion",
      "matching-features",
      "multiple-choice"
    ],
    "questionTypeDetails": {
      "summary-completion": [
        "text_entry"
      ],
      "matching-features": [
        "option_mapping"
      ],
      "multiple-choice": [
        "single_choice"
      ]
    }
  },
  "p2-low-147": {
    "examId": "p2-low-147",
    "dataKey": "p2-low-147",
    "script": "./p2-low-147.js",
    "title": "Who wrote Shakespeare's plays 莎士比亚",
    "category": "P2",
    "frequency": "中频",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/58. P2 - Who wrote Shakespeare's plays 莎士比亚/",
    "filename": "58. P2 - Who wrote Shakespeare's plays 莎士比亚.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/58. P2 - Who wrote Shakespeare's plays 莎士比亚.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b005.p2-041.who-wrote-shakespeare",
    "questionTypes": [
      "matching-information",
      "summary-completion",
      "matching-features"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "summary-completion": [
        "text_entry"
      ],
      "matching-features": [
        "option_mapping"
      ]
    }
  },
  "p2-low-148": {
    "examId": "p2-low-148",
    "dataKey": "p2-low-148",
    "script": "./p2-low-148.js",
    "title": "Why do we need the arts_ 艺术的意义",
    "category": "P2",
    "frequency": "low",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/59. P2 - Why do we need the arts_ 艺术的意义/",
    "filename": "59. P2 - Why do we need the arts_ 艺术的意义.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/59. P2 - Why do we need the arts_ 艺术的意义.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "table-completion",
      "summary-completion",
      "multiple-choice"
    ],
    "questionTypeDetails": {
      "table-completion": [
        "single_choice"
      ],
      "summary-completion": [
        "text_entry"
      ],
      "multiple-choice": [
        "choice_set"
      ]
    }
  },
  "p1-low-149": {
    "examId": "p1-low-149",
    "dataKey": "p1-low-149",
    "script": "./p1-low-149.js",
    "title": "Categorizing societies 社会分类",
    "category": "P1",
    "frequency": "low",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/6. P1 - Categorizing societies 社会分类/",
    "filename": "6. P1 - Categorizing societies 社会分类html.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/6. P1 - Categorizing societies 社会分类.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "true-false-not-given",
      "sentence-completion"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "sentence-completion": [
        "text_entry"
      ]
    }
  },
  "p3-high-150": {
    "examId": "p3-high-150",
    "dataKey": "p3-high-150",
    "script": "./p3-high-150.js",
    "title": "A closer examination of a study on verbal and non-verbal messages 语言表达研究",
    "category": "P3",
    "frequency": "高频",
    "difficultyScore": 4.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/60. P3 - A closer examination of a study on verbal and non-verbal messages 语言表达研究【高】/",
    "filename": "60. P3 - A closer examination of a study on verbal and non-verbal messages 语言表达研究【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/60. P3 - A closer examination of a study on verbal and non-verbal messages 语言表达研究.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b006.p3-005.verbal-messages",
    "questionTypes": [
      "summary-completion",
      "yes-no-not-given",
      "multiple-choice"
    ],
    "questionTypeDetails": {
      "summary-completion": [
        "option_mapping"
      ],
      "yes-no-not-given": [
        "single_choice"
      ],
      "multiple-choice": [
        "single_choice"
      ]
    }
  },
  "p3-low-151": {
    "examId": "p3-low-151",
    "dataKey": "p3-low-151",
    "script": "./p3-low-151.js",
    "title": "Book Review The Discovery of Slowness 富兰克林(慢的发现)",
    "category": "P3",
    "frequency": "低频",
    "difficultyScore": 4.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/61. P3 - Book Review The Discovery of Slowness 富兰克林(慢的发现)/",
    "filename": "61. P3 - Book Review The Discovery of Slowness 富兰克林(慢的发现).html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/61. P3 - Book Review The Discovery of Slowness 富兰克林(慢的发现).pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b008.p3-064.book-review-the-discovery-of-slowness",
    "questionTypes": [
      "matching-information",
      "summary-completion",
      "multiple-choice"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "summary-completion": [
        "option_mapping"
      ],
      "multiple-choice": [
        "single_choice"
      ]
    }
  },
  "p3-medium-152": {
    "examId": "p3-medium-152",
    "dataKey": "p3-medium-152",
    "script": "./p3-medium-152.js",
    "title": "Charles Darwin and Evolutionary Psychology 进化心理学",
    "category": "P3",
    "frequency": "中频",
    "difficultyScore": 4,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/62. P3 - Charles Darwin and Evolutionary Psychology 进化心理学【次】/",
    "filename": "62. P3 - Charles Darwin and Evolutionary Psychology 进化心理学【次】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/62. P3 - Charles Darwin and Evolutionary Psychology 进化心理学.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b006.p3-018.charles-darwin-evolutionary-psychology",
    "questionTypes": [
      "multiple-choice",
      "yes-no-not-given",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "multiple-choice": [
        "single_choice"
      ],
      "yes-no-not-given": [
        "single_choice"
      ],
      "summary-completion": [
        "option_mapping"
      ]
    }
  },
  "p3-low-153": {
    "examId": "p3-low-153",
    "dataKey": "p3-low-153",
    "script": "./p3-low-153.js",
    "title": "Crossing the Threshold 奥克兰美术馆",
    "category": "P3",
    "frequency": "low",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/63. P3 - Crossing the Threshold 奥克兰美术馆/",
    "filename": "63. P3 - Crossing the Threshold 奥克兰美术馆.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/63. P3 - Crossing the Threshold 奥克兰美术馆.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "multiple-choice",
      "yes-no-not-given",
      "sentence-completion"
    ],
    "questionTypeDetails": {
      "multiple-choice": [
        "single_choice"
      ],
      "yes-no-not-given": [
        "single_choice"
      ],
      "sentence-completion": [
        "text_entry"
      ]
    }
  },
  "p3-medium-154": {
    "examId": "p3-medium-154",
    "dataKey": "p3-medium-154",
    "script": "./p3-medium-154.js",
    "title": "Decisions, Decisions 决策之间",
    "category": "P3",
    "frequency": "low",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/64. P3 - Decisions, Decisions 决策之间【次】/",
    "filename": "64. P3 - Decisions, Decisions 决策之间【次】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/64. P3 - Decisions, Decisions 决策之间.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "multiple-choice",
      "summary-completion",
      "yes-no-not-given"
    ],
    "questionTypeDetails": {
      "multiple-choice": [
        "single_choice"
      ],
      "summary-completion": [
        "option_mapping"
      ],
      "yes-no-not-given": [
        "single_choice"
      ]
    }
  },
  "p3-medium-155": {
    "examId": "p3-medium-155",
    "dataKey": "p3-medium-155",
    "script": "./p3-medium-155.js",
    "title": "Does class size matter_ 课堂规模",
    "category": "P3",
    "frequency": "高频",
    "difficultyScore": 4.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/65. P3 - Does class size matter_ 课堂规模【次】/",
    "filename": "65. P3 - Does class size matter_ 课堂规模【次】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/65. P3 - Does class size matter 课堂规模.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b006.p3-024.class-size",
    "questionTypes": [
      "matching-information",
      "classification"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "classification": [
        "option_mapping"
      ]
    }
  },
  "p3-high-156": {
    "examId": "p3-high-156",
    "dataKey": "p3-high-156",
    "script": "./p3-high-156.js",
    "title": "Elephant Communication 大象交流",
    "category": "P3",
    "frequency": "高频",
    "difficultyScore": 4,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/66. P3 - Elephant Communication 大象交流【高】/",
    "filename": "66. P3 - Elephant Communication 大象交流【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/66. P3 - Elephant Communication 大象交流.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "diagram-labelling",
      "summary-completion",
      "multiple-choice"
    ],
    "questionTypeDetails": {
      "diagram-labelling": [
        "text_entry"
      ],
      "summary-completion": [
        "text_entry"
      ],
      "multiple-choice": [
        "single_choice"
      ]
    }
  },
  "p3-high-157": {
    "examId": "p3-high-157",
    "dataKey": "p3-high-157",
    "script": "./p3-high-157.js",
    "title": "Flower Power 鲜花的力量(花之力)",
    "category": "P3",
    "frequency": "高频",
    "difficultyScore": 3.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/67. P3 - Flower Power 鲜花的力量(花之力)【高】/",
    "filename": "67. P3 - Flower Power 鲜花的力量(花之力)【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/67. P3 - Flower Power 鲜花的力量(花之力).pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b006.p3-021.flower-power",
    "questionTypes": [
      "heading-matching",
      "matching-features",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "heading-matching": [
        "option_mapping"
      ],
      "matching-features": [
        "option_mapping"
      ],
      "summary-completion": [
        "text_entry"
      ]
    }
  },
  "p3-low-158": {
    "examId": "p3-low-158",
    "dataKey": "p3-low-158",
    "script": "./p3-low-158.js",
    "title": "Game theory 博弈论",
    "category": "P3",
    "frequency": "low",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/68. P3 - Game theory 博弈论/",
    "filename": "68. P3 - Game theory 博弈论.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/68. P3 - Game theory 博弈论.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "multiple-choice",
      "yes-no-not-given"
    ],
    "questionTypeDetails": {
      "multiple-choice": [
        "single_choice"
      ],
      "yes-no-not-given": [
        "single_choice"
      ]
    }
  },
  "p3-high-159": {
    "examId": "p3-high-159",
    "dataKey": "p3-high-159",
    "script": "./p3-high-159.js",
    "title": "Grimm’s Fairy Tales 格林童话",
    "category": "P3",
    "frequency": "低频",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/69. P3 - Grimm’s Fairy Tales 格林童话【高】/",
    "filename": "69. P3 - Grimm’s Fairy Tales 格林童话【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/69. P3 - Grimm’s Fairy Tales 格林童话.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "yes-no-not-given",
      "multiple-choice",
      "matching-sentence-endings"
    ],
    "questionTypeDetails": {
      "yes-no-not-given": [
        "single_choice"
      ],
      "multiple-choice": [
        "single_choice"
      ],
      "matching-sentence-endings": [
        "option_mapping"
      ]
    },
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.owner.20261005.adjudication.f34"
  },
  "p1-low-160": {
    "examId": "p1-low-160",
    "dataKey": "p1-low-160",
    "script": "./p1-low-160.js",
    "title": "Chili peppers 辣椒的历史",
    "category": "P1",
    "frequency": "low",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/7. P1 - Chili peppers 辣椒的历史/",
    "filename": "7. P1 - Chili peppers 辣椒的历史.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/7. P1 - Chili peppers 辣椒的历史.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "true-false-not-given",
      "sentence-completion"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "sentence-completion": [
        "text_entry"
      ]
    }
  },
  "p3-high-161": {
    "examId": "p3-high-161",
    "dataKey": "p3-high-161",
    "script": "./p3-high-161.js",
    "title": "Insect-inspired robots 昆虫机器人",
    "category": "P3",
    "frequency": "高频",
    "difficultyScore": 4.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/70. P3 - Insect-inspired robots 昆虫机器人【高】/",
    "filename": "70. P3 - Insect-inspired robots 昆虫机器人【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/70. P3 - Insect-inspired robots 昆虫机器人.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b006.p3-044.insect-inspired-robots",
    "questionTypes": [
      "matching-information",
      "short-answer",
      "matching-features"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "short-answer": [
        "text_entry"
      ],
      "matching-features": [
        "option_mapping"
      ]
    }
  },
  "p3-medium-162": {
    "examId": "p3-medium-162",
    "dataKey": "p3-medium-162",
    "script": "./p3-medium-162.js",
    "title": "Jean Piaget (1896–1980) 让·皮亚杰",
    "category": "P3",
    "frequency": "高频",
    "difficultyScore": 5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/71. P3 - Jean Piaget (1896–1980) 让·皮亚杰【次】/",
    "filename": "71. P3 - Jean Piaget (1896–1980) 让·皮亚杰【次】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/71. P3 - Jean Piaget (1896–1980) 让·皮亚杰.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b006.p3-025.jean-piaget",
    "questionTypes": [
      "multiple-choice",
      "summary-completion",
      "yes-no-not-given"
    ],
    "questionTypeDetails": {
      "multiple-choice": [
        "single_choice"
      ],
      "summary-completion": [
        "option_mapping"
      ],
      "yes-no-not-given": [
        "single_choice"
      ]
    }
  },
  "p3-low-163": {
    "examId": "p3-low-163",
    "dataKey": "p3-low-163",
    "script": "./p3-low-163.js",
    "title": "Keeping the Fun in Funfairs 游乐场设计科学",
    "category": "P3",
    "frequency": "low",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/72. P3 - Keeping the Fun in Funfairs 游乐场设计科学/",
    "filename": "72. P3 - Keeping the Fun in Funfairs 游乐场设计科学.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/72. P3 - Keeping the Fun in Funfairs 游乐场设计科学.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "heading-matching",
      "short-answer",
      "yes-no-not-given"
    ],
    "questionTypeDetails": {
      "heading-matching": [
        "option_mapping"
      ],
      "short-answer": [
        "text_entry"
      ],
      "yes-no-not-given": [
        "single_choice"
      ]
    }
  },
  "p3-high-164": {
    "examId": "p3-high-164",
    "dataKey": "p3-high-164",
    "script": "./p3-high-164.js",
    "title": "Language Strategy in Multinational Companies 跨国公司语言策略",
    "category": "P3",
    "frequency": "low",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/73. P3 - Language Strategy in Multinational Companies 跨国公司语言策略【高】/",
    "filename": "73. P3 - Language Strategy in Multinational Companies 跨国公司语言策略【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/73. P3 - Language Strategy in Multinational Companies 跨国公司语言策略.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "summary-completion",
      "sentence-completion",
      "multiple-choice"
    ],
    "questionTypeDetails": {
      "summary-completion": [
        "option_mapping"
      ],
      "sentence-completion": [
        "text_entry"
      ],
      "multiple-choice": [
        "single_choice"
      ]
    }
  },
  "p3-low-165": {
    "examId": "p3-low-165",
    "dataKey": "p3-low-165",
    "script": "./p3-low-165.js",
    "title": "Let’s teach them how to teach 教他们如何教学",
    "category": "P3",
    "frequency": "low",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/74. P3 - Let’s teach them how to teach 教他们如何教学/",
    "filename": "74. P3 - Let’s teach them how to teach 教他们如何教学.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/74. P3 - Let’s teach them how to teach 教他们如何教学.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "multiple-choice",
      "yes-no-not-given",
      "sentence-completion"
    ],
    "questionTypeDetails": {
      "multiple-choice": [
        "single_choice"
      ],
      "yes-no-not-given": [
        "single_choice"
      ],
      "sentence-completion": [
        "text_entry"
      ]
    }
  },
  "p3-low-166": {
    "examId": "p3-low-166",
    "dataKey": "p3-low-166",
    "script": "./p3-low-166.js",
    "title": "Life on Mars_ 火星地球化改造",
    "category": "P3",
    "frequency": "高频",
    "difficultyScore": 4,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/75. P3 - Life on Mars_ 火星地球化改造/",
    "filename": "75. P3 - Life on Mars_ 火星地球化改造.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/75. P3 - Life on Mars 火星地球化改造.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "questionTypes": [
      "matching-information",
      "multiple-choice",
      "true-false-not-given"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "multiple-choice": [
        "single_choice"
      ],
      "true-false-not-given": [
        "single_choice"
      ]
    },
    "zyzPassageId": "passage.owner.20261005.adjudication.n097"
  },
  "p3-high-167": {
    "examId": "p3-high-167",
    "dataKey": "p3-high-167",
    "script": "./p3-high-167.js",
    "title": "Living dunes 流动沙丘",
    "category": "P3",
    "frequency": "高频",
    "difficultyScore": 4,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/76. P3 - Living dunes 流动沙丘【高】/",
    "filename": "76. P3 - Living dunes 流动沙丘【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/76. P3 - Living dunes 流动沙丘.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b006.p3-037.living-dunes",
    "questionTypes": [
      "heading-matching",
      "multiple-choice",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "heading-matching": [
        "option_mapping"
      ],
      "multiple-choice": [
        "single_choice"
      ],
      "summary-completion": [
        "text_entry"
      ]
    }
  },
  "p3-medium-168": {
    "examId": "p3-medium-168",
    "dataKey": "p3-medium-168",
    "script": "./p3-medium-168.js",
    "title": "Marketing and the information age 信息时代营销",
    "category": "P3",
    "frequency": "中频",
    "difficultyScore": 4,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/77. P3 - Marketing and the information age 信息时代营销【次】/",
    "filename": "77. P3 - Marketing and the information age 信息时代营销【次】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/77. P3 - Marketing and the information age 信息时代营销.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b006.p3-045.marketing-information-age",
    "questionTypes": [
      "matching-information",
      "yes-no-not-given",
      "flow-chart"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "yes-no-not-given": [
        "single_choice"
      ],
      "flow-chart": [
        "text_entry"
      ]
    }
  },
  "p3-medium-169": {
    "examId": "p3-medium-169",
    "dataKey": "p3-medium-169",
    "script": "./p3-medium-169.js",
    "title": "（无题目）  Music Language We All Speak 音乐语言",
    "category": "P3",
    "frequency": "中频",
    "difficultyScore": 4.5,
    "path": "睡着过项目组/1.11月高频文章[94篇+18背景]/P3 （29高+6次高）/2. P3次高频 (6篇)/78. P3 (仅原文无题) - Music Language We All Speak 音乐语言【次】/",
    "filename": "78. P3 (仅原文无题) - Music Language We All Speak 音乐语言【次】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/78. P3 (仅原文无题) - Music Language We All Speak 音乐语言.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-11",
    "questionTypes": [
      "heading-matching",
      "matching-features",
      "multiple-choice"
    ],
    "questionTypeDetails": {
      "heading-matching": [
        "option_mapping"
      ],
      "matching-features": [
        "option_mapping"
      ],
      "multiple-choice": [
        "single_choice"
      ]
    }
  },
  "p3-high-170": {
    "examId": "p3-high-170",
    "dataKey": "p3-high-170",
    "script": "./p3-high-170.js",
    "title": "Pacific Navigation and Voyaging 太平洋航海",
    "category": "P3",
    "frequency": "低频",
    "difficultyScore": 4.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/79. P3 - Pacific Navigation and Voyaging 太平洋航海【高】/",
    "filename": "79. P3 - Pacific Navigation and Voyaging 太平洋航海【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/79. P3 - Pacific Navigation and Voyaging 太平洋航海.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b008.p3-065.pacific-navigation-and-voyaging",
    "questionTypes": [
      "yes-no-not-given",
      "multiple-choice",
      "matching-sentence-endings"
    ],
    "questionTypeDetails": {
      "yes-no-not-given": [
        "single_choice"
      ],
      "multiple-choice": [
        "single_choice"
      ],
      "matching-sentence-endings": [
        "option_mapping"
      ]
    }
  },
  "p1-high-171": {
    "examId": "p1-high-171",
    "dataKey": "p1-high-171",
    "script": "./p1-high-171.js",
    "title": "Fishbourne Roman Palace 罗马宫殿",
    "category": "P1",
    "frequency": "高频",
    "difficultyScore": 2.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/8. P1 - Fishbourne Roman Palace 罗马宫殿【高】/",
    "filename": "8. P1 - Fishbourne Roman Palace 罗马宫殿【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/8. P1 - Fishbourne Roman Palace 罗马宫殿.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b002.p1-010.fishbourne-roman-palace",
    "questionTypes": [
      "true-false-not-given",
      "note-completion"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "note-completion": [
        "text_entry"
      ]
    }
  },
  "p3-low-172": {
    "examId": "p3-low-172",
    "dataKey": "p3-low-172",
    "script": "./p3-low-172.js",
    "title": "Rebranding art museums 博物馆品牌重塑",
    "category": "P3",
    "frequency": "高频",
    "difficultyScore": 5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/80. P3 - Rebranding art museums 博物馆品牌重塑/",
    "filename": "80. P3 - Rebranding art museums 博物馆品牌重塑.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/80. P3 - Rebranding art museums 博物馆品牌重塑.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b006.p3-010.rebranding-art-museums",
    "questionTypes": [
      "multiple-choice",
      "yes-no-not-given",
      "matching-sentence-endings"
    ],
    "questionTypeDetails": {
      "multiple-choice": [
        "single_choice"
      ],
      "yes-no-not-given": [
        "single_choice"
      ],
      "matching-sentence-endings": [
        "option_mapping"
      ]
    }
  },
  "p3-high-173": {
    "examId": "p3-high-173",
    "dataKey": "p3-high-173",
    "script": "./p3-high-173.js",
    "title": "Robert Louis Stevenson",
    "category": "P3",
    "frequency": "高频",
    "difficultyScore": 5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/81. P3 - Robert Louis Stevenson 苏格兰作家【高】/",
    "filename": "81. P3 - Robert Louis Stevenson 苏格兰作家【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/81. P3 - Robert Louis Stevenson 苏格兰作家.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b006.p3-008.robert-louis-stevenson",
    "questionTypes": [
      "multiple-choice",
      "yes-no-not-given",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "multiple-choice": [
        "single_choice"
      ],
      "yes-no-not-given": [
        "single_choice"
      ],
      "summary-completion": [
        "option_mapping"
      ]
    }
  },
  "p3-high-174": {
    "examId": "p3-high-174",
    "dataKey": "p3-high-174",
    "script": "./p3-high-174.js",
    "title": "Some views on the use of headphones 耳机使用",
    "category": "P3",
    "frequency": "高频",
    "difficultyScore": 4,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/82. P3 - Some views on the use of headphones 耳机使用【高】/",
    "filename": "82. P3 - Some views on the use of headphones 耳机使用【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/82. P3 - Some views on the use of headphones 耳机使用.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b006.p3-012.headphones",
    "questionTypes": [
      "yes-no-not-given",
      "multiple-choice",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "yes-no-not-given": [
        "single_choice"
      ],
      "multiple-choice": [
        "single_choice"
      ],
      "summary-completion": [
        "option_mapping"
      ]
    }
  },
  "p3-low-175": {
    "examId": "p3-low-175",
    "dataKey": "p3-low-175",
    "script": "./p3-low-175.js",
    "title": "Termite Mounds 白蚁丘",
    "category": "P3",
    "frequency": "高频",
    "difficultyScore": 4,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/83. P3 - Termite Mounds 白蚁丘/",
    "filename": "83. P3 - Termite Mounds 白蚁丘.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/83. P3 - Termite Mounds 白蚁丘.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b006.p3-026.termite-mounds",
    "questionTypes": [
      "heading-matching",
      "diagram-labelling",
      "yes-no-not-given"
    ],
    "questionTypeDetails": {
      "heading-matching": [
        "option_mapping"
      ],
      "diagram-labelling": [
        "text_entry"
      ],
      "yes-no-not-given": [
        "single_choice"
      ]
    }
  },
  "p3-medium-176": {
    "examId": "p3-medium-176",
    "dataKey": "p3-medium-176",
    "script": "./p3-medium-176.js",
    "title": "The Analysis of Fear 猴子恐惧实验",
    "category": "P3",
    "frequency": "低频",
    "frequencyMonth": "2026-11",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/84. P3 - The Analysis of Fear 猴子恐惧实验【次】/",
    "filename": "84. P3 - The Analysis of Fear 猴子恐惧实验【次】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/84. P3 - The Analysis of Fear 猴子恐惧实验.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "multiple-choice",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "multiple-choice": [
        "single_choice"
      ],
      "summary-completion": [
        "text_entry"
      ]
    }
  },
  "p3-medium-177": {
    "examId": "p3-medium-177",
    "dataKey": "p3-medium-177",
    "script": "./p3-medium-177.js",
    "title": "The Art of Deception 欺骗的艺术",
    "category": "P3",
    "frequency": "高频",
    "difficultyScore": 4,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/85. P3 - The Art of Deception 欺骗的艺术【次】/",
    "filename": "85. P3 - The Art of Deception 欺骗的艺术【次】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/85. P3 - The Art of Deception 欺骗的艺术.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b006.p3-014.art-of-deception",
    "questionTypes": [
      "multiple-choice",
      "summary-completion",
      "yes-no-not-given"
    ],
    "questionTypeDetails": {
      "multiple-choice": [
        "single_choice"
      ],
      "summary-completion": [
        "option_mapping"
      ],
      "yes-no-not-given": [
        "single_choice"
      ]
    }
  },
  "p3-high-178": {
    "examId": "p3-high-178",
    "dataKey": "p3-high-178",
    "script": "./p3-high-178.js",
    "title": "The benefits of learning an instrument 学乐器的好处",
    "category": "P3",
    "frequency": "low",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/86. P3 - The benefits of learning an instrument 学乐器的好处【高】/",
    "filename": "86. P3 - The benefits of learning an instrument 学乐器的好处【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/86. P3 - The benefits of learning an instrument 学乐器的好处.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "yes-no-not-given",
      "multiple-choice",
      "sentence-completion"
    ],
    "questionTypeDetails": {
      "yes-no-not-given": [
        "single_choice"
      ],
      "multiple-choice": [
        "single_choice"
      ],
      "sentence-completion": [
        "text_entry"
      ]
    }
  },
  "p3-medium-179": {
    "examId": "p3-medium-179",
    "dataKey": "p3-medium-179",
    "script": "./p3-medium-179.js",
    "title": "The Exploration of Mars 火星探索",
    "category": "P3",
    "frequency": "low",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/87. P3 - The Exploration of Mars 火星探索【次】/",
    "filename": "87. P3 - The Exploration of Mars 火星探索【次】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/87. P3 - The Exploration of Mars 火星探索.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "short-answer"
    ],
    "questionTypeDetails": {
      "short-answer": [
        "text_entry"
      ]
    }
  },
  "p3-high-180": {
    "examId": "p3-high-180",
    "dataKey": "p3-high-180",
    "script": "./p3-high-180.js",
    "title": "The fluoridation controversy 氟化水争议",
    "category": "P3",
    "frequency": "low",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/88. P3 - The fluoridation controversy 氟化水争议【高】/",
    "filename": "88. P3 - The fluoridation controversy 氟化水争议【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/88. P3 - The fluoridation controversy 氟化水争议.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "multiple-choice",
      "yes-no-not-given",
      "sentence-completion"
    ],
    "questionTypeDetails": {
      "multiple-choice": [
        "single_choice"
      ],
      "yes-no-not-given": [
        "single_choice"
      ],
      "sentence-completion": [
        "text_entry"
      ]
    }
  },
  "p3-high-181": {
    "examId": "p3-high-181",
    "dataKey": "p3-high-181",
    "script": "./p3-high-181.js",
    "title": "The Fruit Book 果实之书",
    "category": "P3",
    "frequency": "高频",
    "difficultyScore": 5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/89. P3 - The Fruit Book 果实之书【高】/",
    "filename": "89. P3 - The Fruit Book 果实之书【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/89. P3 - The Fruit Book 果实之书.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "table-completion",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "table-completion": [
        "single_choice"
      ],
      "summary-completion": [
        "text_entry"
      ]
    }
  },
  "p1-medium-182": {
    "examId": "p1-medium-182",
    "dataKey": "p1-medium-182",
    "script": "./p1-medium-182.js",
    "title": "Listening to the Ocean 海洋探测",
    "category": "P1",
    "frequency": "高频",
    "difficultyScore": 3,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/9. P1 - Listening to the Ocean 海洋探测【次】/",
    "filename": "9. P1 - Listening to the Ocean 海洋探测【次】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/9. P1 - Listening to the Ocean 海洋探测.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b007.p1-039.listening-to-the-ocean",
    "questionTypes": [
      "true-false-not-given",
      "matching-information",
      "multiple-choice"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "matching-information": [
        "option_mapping"
      ],
      "multiple-choice": [
        "single_choice"
      ]
    }
  },
  "p3-medium-183": {
    "examId": "p3-medium-183",
    "dataKey": "p3-medium-183",
    "script": "./p3-medium-183.js",
    "title": "The hazards of multitasking 多任务处理",
    "category": "P3",
    "frequency": "中频",
    "difficultyScore": 4,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/90. P3 - The hazards of multitasking 多任务处理【次】/",
    "filename": "90. P3 - The hazards of multitasking 多任务处理【次】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/90. P3 - The hazards of multitasking 多任务处理.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b008.p3-066.the-hazards-of-multitasking",
    "questionTypes": [
      "matching-features",
      "multiple-choice",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "matching-features": [
        "option_mapping"
      ],
      "multiple-choice": [
        "single_choice"
      ],
      "summary-completion": [
        "text_entry"
      ]
    }
  },
  "p3-high-184": {
    "examId": "p3-high-184",
    "dataKey": "p3-high-184",
    "script": "./p3-high-184.js",
    "title": "The New Zealand writer Margaret Mahy 新西兰女作家",
    "category": "P3",
    "frequency": "高频",
    "difficultyScore": 4,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/91. P3 - The New Zealand writer Margaret Mahy 新西兰女作家【高】/",
    "filename": "91. P3 - The New Zealand writer Margaret Mahy 新西兰女作家【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/91. P3 - The New Zealand writer Margaret Mahy 新西兰女作家.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.authoring.margaret",
    "questionTypes": [
      "yes-no-not-given",
      "summary-completion",
      "multiple-choice"
    ],
    "questionTypeDetails": {
      "yes-no-not-given": [
        "single_choice"
      ],
      "summary-completion": [
        "option_mapping"
      ],
      "multiple-choice": [
        "single_choice"
      ]
    }
  },
  "p3-medium-185": {
    "examId": "p3-medium-185",
    "dataKey": "p3-medium-185",
    "script": "./p3-medium-185.js",
    "title": "The Pirahã people of Brazil  巴西皮拉罕部落语言",
    "category": "P3",
    "frequency": "低频",
    "difficultyScore": 4.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/92. P3 - The Pirahã people of Brazil  巴西皮拉罕部落语言【次】/",
    "filename": "92. P3 - The Pirahã people of Brazil  巴西皮拉罕部落语言【次】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/92. P3 - The Pirahã people of Brazil  巴西皮拉罕部落语言.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b008.p3-067.the-piraha-people-of-brazil",
    "questionTypes": [
      "multiple-choice",
      "summary-completion",
      "yes-no-not-given"
    ],
    "questionTypeDetails": {
      "multiple-choice": [
        "single_choice"
      ],
      "summary-completion": [
        "option_mapping"
      ],
      "yes-no-not-given": [
        "single_choice"
      ]
    }
  },
  "p3-low-186": {
    "examId": "p3-low-186",
    "dataKey": "p3-low-186",
    "script": "./p3-low-186.js",
    "title": "The Robbers Cave Study (山洞)群体行为实验",
    "category": "P3",
    "frequency": "中频",
    "difficultyScore": 4,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/93. P3 - The Robbers Cave Study (山洞)群体行为实验/",
    "filename": "93. P3 - The Robbers Cave Study (山洞)群体行为实验.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/93. P3 - The Robbers Cave Study (山洞)群体行为实验.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b007.p3-046.the-robbers-cave-study",
    "questionTypes": [
      "multiple-choice",
      "summary-completion",
      "table-completion"
    ],
    "questionTypeDetails": {
      "multiple-choice": [
        "choice_set"
      ],
      "summary-completion": [
        "text_entry"
      ],
      "table-completion": [
        "text_entry"
      ]
    }
  },
  "p3-low-187": {
    "examId": "p3-low-187",
    "dataKey": "p3-low-187",
    "script": "./p3-low-187.js",
    "title": "The science of sleep 睡眠的科学",
    "category": "P3",
    "frequency": "low",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/94. P3 - The science of sleep 睡眠的科学/",
    "filename": "94. P3 - The science of sleep 睡眠的科学.pdf.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/94. P3 - The science of sleep 睡眠的科学.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "matching-features",
      "sentence-completion",
      "multiple-choice"
    ],
    "questionTypeDetails": {
      "matching-features": [
        "option_mapping"
      ],
      "sentence-completion": [
        "text_entry"
      ],
      "multiple-choice": [
        "single_choice"
      ]
    }
  },
  "p3-medium-188": {
    "examId": "p3-medium-188",
    "dataKey": "p3-medium-188",
    "script": "./p3-medium-188.js",
    "title": "The Significant Role of Mother Tongue in Education 母语教育",
    "category": "P3",
    "frequency": "高频",
    "difficultyScore": 4,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/95. P3 - The Significant Role of Mother Tongue in Education 母语教育【次】/",
    "filename": "95. P3 - The Significant Role of Mother Tongue in Education 母语教育【次】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/95. P3 - The Significant Role of Mother Tongue in Education 母语教育.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b011.new-018.the-significant-role-of-mother-tongue-in-education",
    "questionTypes": [
      "multiple-choice",
      "summary-completion",
      "yes-no-not-given"
    ],
    "questionTypeDetails": {
      "multiple-choice": [
        "single_choice"
      ],
      "summary-completion": [
        "option_mapping"
      ],
      "yes-no-not-given": [
        "single_choice"
      ]
    }
  },
  "p3-high-189": {
    "examId": "p3-high-189",
    "dataKey": "p3-high-189",
    "script": "./p3-high-189.js",
    "title": "The tuatara – past and future 新西兰蜥蜴",
    "category": "P3",
    "frequency": "高频",
    "difficultyScore": 4.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/96. P3 - The tuatara – past and future 新西兰蜥蜴【高】/",
    "filename": "96. P3 - The tuatara – past and future 新西兰蜥蜴【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/96. P3 - The tuatara – past and future 新西兰蜥蜴.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b006.p3-031.tuatara",
    "questionTypes": [
      "multiple-choice",
      "yes-no-not-given",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "multiple-choice": [
        "single_choice"
      ],
      "yes-no-not-given": [
        "single_choice"
      ],
      "summary-completion": [
        "option_mapping"
      ]
    }
  },
  "p3-low-190": {
    "examId": "p3-low-190",
    "dataKey": "p3-low-190",
    "script": "./p3-low-190.js",
    "title": "The value of literary prizes 文学奖项的价值",
    "category": "P3",
    "frequency": "low",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/97. P3 - The value of literary prizes 文学奖项的价值/",
    "filename": "97. P3 - The value of literary prizes 文学奖项的价值.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/97. P3 - The value of literary prizes 文学奖项的价值.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "multiple-choice",
      "yes-no-not-given",
      "matching-sentence-endings"
    ],
    "questionTypeDetails": {
      "multiple-choice": [
        "single_choice"
      ],
      "yes-no-not-given": [
        "single_choice"
      ],
      "matching-sentence-endings": [
        "option_mapping"
      ]
    }
  },
  "p3-medium-191": {
    "examId": "p3-medium-191",
    "dataKey": "p3-medium-191",
    "script": "./p3-medium-191.js",
    "title": "Video Games’ Unexpected Benefits to the Human Brain 电子游戏的好处",
    "category": "P3",
    "frequency": "low",
    "difficultyScore": null,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/98. P3 - Video Games’ Unexpected Benefits to the Human Brain 电子游戏的好处【次】/",
    "filename": "98. P3 - Video Games’ Unexpected Benefits to the Human Brain 电子游戏的好处【次】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/98. P3 - Video Games’ Unexpected Benefits to the Human Brain 电子游戏的好处.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "short-answer"
    ],
    "questionTypeDetails": {
      "short-answer": [
        "text_entry"
      ]
    }
  },
  "p3-high-192": {
    "examId": "p3-high-192",
    "dataKey": "p3-high-192",
    "script": "./p3-high-192.js",
    "title": "Voynich Manuscript 伏尼契手稿",
    "category": "P3",
    "frequency": "高频",
    "difficultyScore": 4.5,
    "path": "睡着过项目组/2. 所有文章(11.20)[192篇]/99. P3 - Voynich Manuscript 伏尼契手稿【高】/",
    "filename": "99. P3 - Voynich Manuscript 伏尼契手稿【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/99. P3 - Voynich Manuscript 伏尼契手稿.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b006.p3-001.voynich-manuscript",
    "questionTypes": [
      "true-false-not-given",
      "matching-features",
      "summary-completion",
      "multiple-choice"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "matching-features": [
        "option_mapping"
      ],
      "summary-completion": [
        "text_entry"
      ],
      "multiple-choice": [
        "single_choice"
      ]
    }
  },
  "p1-high-200": {
    "examId": "p1-high-200",
    "dataKey": "p1-high-200",
    "script": "./p1-high-200.js",
    "title": "Australia’s Airborne Dentists 澳洲飞行牙医",
    "category": "P1",
    "frequency": "高频",
    "difficultyScore": 2,
    "path": "三月/1.P1 高频/",
    "filename": "200. P1 - Australia’s Airborne Dentists 澳洲飞行牙医【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/200. P1 - Australia’s Airborne Dentists 澳洲飞行牙医.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b002.p1-030.airborne-dentists",
    "questionTypes": [
      "true-false-not-given",
      "note-completion"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "note-completion": [
        "text_entry"
      ]
    }
  },
  "p1-high-211": {
    "examId": "p1-high-211",
    "dataKey": "p1-high-211",
    "script": "./p1-high-211.js",
    "title": "Ahead of its time 新西兰头骨",
    "category": "P1",
    "frequency": "中频",
    "difficultyScore": 2.5,
    "path": "三月/1.P1 高频/",
    "filename": "211. P1 - Ahead of its time 新西兰头骨【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/211. P1 - Ahead of its time 新西兰头骨.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b002.p1-007.ahead-of-its-time",
    "questionTypes": [
      "true-false-not-given",
      "flow-chart",
      "note-completion"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "flow-chart": [
        "text_entry"
      ],
      "note-completion": [
        "text_entry"
      ]
    }
  },
  "p1-high-216": {
    "examId": "p1-high-216",
    "dataKey": "p1-high-216",
    "script": "./p1-high-216.js",
    "title": "Australia’s cane toad problem 澳洲蟾蜍",
    "category": "P1",
    "frequency": "低频",
    "difficultyScore": 2.5,
    "path": "三月/1.P1 高频/",
    "filename": "216. P1 - Australia’s cane toad problem 澳洲蟾蜍【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/216. P1 - Australia’s cane toad problem 澳洲蟾蜍.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b002.p1-005.cane-toad",
    "questionTypes": [
      "note-completion",
      "true-false-not-given"
    ],
    "questionTypeDetails": {
      "note-completion": [
        "text_entry"
      ],
      "true-false-not-given": [
        "single_choice"
      ]
    }
  },
  "p1-high-194": {
    "examId": "p1-high-194",
    "dataKey": "p1-high-194",
    "script": "./p1-high-194.js",
    "title": "The history of the British wool industry 英国羊毛产业的历史",
    "category": "P1",
    "frequency": "中频",
    "difficultyScore": 2.5,
    "path": "三月/2.P1 次高频/",
    "filename": "194. P1 - The history of the British wool industry 英国羊毛产业的历史【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/194. P1 - The history of the British wool industry 英国羊毛产业的历史.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b003.p1-050.british-wool-industry",
    "questionTypes": [
      "true-false-not-given",
      "note-completion"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "note-completion": [
        "text_entry"
      ]
    }
  },
  "p2-low-222": {
    "examId": "p2-low-222",
    "dataKey": "p2-low-222",
    "script": "./p2-low-222.js",
    "title": "Ideal Homes 理想居所",
    "category": "P2",
    "frequency": "low",
    "difficultyScore": null,
    "path": "三月/",
    "filename": "222. P2 - Ideal Homes 理想居所.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/222. P2 - Ideal Homes 理想居所.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "short-answer",
      "true-false-not-given"
    ],
    "questionTypeDetails": {
      "short-answer": [
        "text_entry"
      ],
      "true-false-not-given": [
        "single_choice"
      ]
    }
  },
  "p1-low-223": {
    "examId": "p1-low-223",
    "dataKey": "p1-low-223",
    "script": "./p1-low-223.js",
    "title": "Effect and Cause 湖泊海啸研究",
    "category": "P1",
    "frequency": "中频",
    "difficultyScore": 3.5,
    "path": "三月/",
    "filename": "223. P1 - Effect and Cause 湖泊海啸研究.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/223. P1 - Effect and Cause 湖泊海啸研究.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b003.p1-051.effect-and-cause",
    "questionTypes": [
      "true-false-not-given",
      "flow-chart"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "flow-chart": [
        "text_entry"
      ]
    }
  },
  "p2-high-201": {
    "examId": "p2-high-201",
    "dataKey": "p2-high-201",
    "script": "./p2-high-201.js",
    "title": "Multi-tasking and the brain 大脑与多任务处理",
    "category": "P2",
    "frequency": "高频",
    "difficultyScore": 3,
    "path": "三月/3.P2 高频/",
    "filename": "201. P2 - Multi-tasking and the brain 大脑与多任务处理【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/201. P2 - Multi-tasking and the brain 大脑与多任务处理.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b007.p2-031.multi-tasking-and-the-brain",
    "questionTypes": [
      "heading-matching",
      "matching-features",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "heading-matching": [
        "option_mapping"
      ],
      "matching-features": [
        "option_mapping"
      ],
      "summary-completion": [
        "text_entry"
      ]
    }
  },
  "p2-medium-217": {
    "examId": "p2-medium-217",
    "dataKey": "p2-medium-217",
    "script": "./p2-medium-217.js",
    "title": "A mechanical friend for children 孩子的机器人朋友",
    "category": "P2",
    "frequency": "低频",
    "difficultyScore": 3.5,
    "path": "三月/3.P2 高频/",
    "filename": "217. P2 - A mechanical friend for children 孩子的机器人朋友【次】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/217. P2 - A mechanical friend for children 孩子的机器人朋友.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b007.p2-055.a-mechanical-friend-for-children",
    "questionTypes": [
      "matching-information",
      "matching-features",
      "sentence-completion"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "matching-features": [
        "option_mapping"
      ],
      "sentence-completion": [
        "text_entry"
      ]
    }
  },
  "p2-medium-209": {
    "examId": "p2-medium-209",
    "dataKey": "p2-medium-209",
    "script": "./p2-medium-209.js",
    "title": "Decision Fatigue 决策疲劳",
    "category": "P2",
    "frequency": "中频",
    "difficultyScore": 3.5,
    "path": "三月/4.P2 次高频/",
    "filename": "209. P2 - Decision Fatigue 决策疲劳【次】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/209. P2 - Decision Fatigue 决策疲劳.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b005.p2-049.decision-fatigue",
    "questionTypes": [
      "matching-information",
      "summary-completion",
      "matching-features"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "summary-completion": [
        "text_entry"
      ],
      "matching-features": [
        "option_mapping"
      ]
    }
  },
  "p2-medium-213": {
    "examId": "p2-medium-213",
    "dataKey": "p2-medium-213",
    "script": "./p2-medium-213.js",
    "title": "Growing more for less 卫星农业",
    "category": "P2",
    "frequency": "中频",
    "difficultyScore": 3.5,
    "path": "三月/4.P2 次高频/",
    "filename": "213. P2 - Growing more for less 卫星农业【次】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/213. P2 - Growing more for less 卫星农业.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b004.p2-025.growing-more-for-less",
    "questionTypes": [
      "matching-information",
      "multiple-choice",
      "sentence-completion"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "multiple-choice": [
        "choice_set"
      ],
      "sentence-completion": [
        "text_entry"
      ]
    }
  },
  "p3-high-204": {
    "examId": "p3-high-204",
    "dataKey": "p3-high-204",
    "script": "./p3-high-204.js",
    "title": "When people are ‘deaf’ to music 失乐症",
    "category": "P3",
    "frequency": "高频",
    "difficultyScore": 4,
    "path": "三月/5.P3 高频/",
    "filename": "204. P3 - When people are ‘deaf’ to music 失乐症【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/204. P3 - When people are ‘deaf’ to music 失乐症.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b006.p3-016.deaf-to-music",
    "questionTypes": [
      "multiple-choice",
      "yes-no-not-given",
      "matching-sentence-endings"
    ],
    "questionTypeDetails": {
      "multiple-choice": [
        "single_choice"
      ],
      "yes-no-not-given": [
        "single_choice"
      ],
      "matching-sentence-endings": [
        "option_mapping"
      ]
    }
  },
  "p3-high-206": {
    "examId": "p3-high-206",
    "dataKey": "p3-high-206",
    "script": "./p3-high-206.js",
    "title": "200 Years of Australian Landscapes at the Royal Academy in London 澳洲风景展",
    "category": "P3",
    "frequency": "高频",
    "difficultyScore": 4.5,
    "path": "三月/5.P3 高频/",
    "filename": "206. P3 - 200 Years of Australian Landscapes at the Royal Academy in London 亚洲风景展【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/206. P3 - 200 Years of Australian Landscapes at the Royal Academy in London 澳洲风景展.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b006.p3-002.australian-landscapes",
    "questionTypes": [
      "yes-no-not-given",
      "multiple-choice",
      "matching-sentence-endings"
    ],
    "questionTypeDetails": {
      "yes-no-not-given": [
        "single_choice"
      ],
      "multiple-choice": [
        "single_choice"
      ],
      "matching-sentence-endings": [
        "option_mapping"
      ]
    }
  },
  "p3-high-212": {
    "examId": "p3-high-212",
    "dataKey": "p3-high-212",
    "script": "./p3-high-212.js",
    "title": "Children’s literature studies today 儿童文学",
    "category": "P3",
    "frequency": "高频",
    "difficultyScore": 4.5,
    "path": "三月/5.P3 高频/",
    "filename": "212. P3 - Children’s literature studies today 儿童文学【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/212. P3 - Children’s literature studies today 儿童文学.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b006.p3-009.childrens-literature",
    "questionTypes": [
      "multiple-choice",
      "yes-no-not-given",
      "matching-sentence-endings"
    ],
    "questionTypeDetails": {
      "multiple-choice": [
        "single_choice"
      ],
      "yes-no-not-given": [
        "single_choice"
      ],
      "matching-sentence-endings": [
        "option_mapping"
      ]
    }
  },
  "p3-high-218": {
    "examId": "p3-high-218",
    "dataKey": "p3-high-218",
    "script": "./p3-high-218.js",
    "title": "The Causes of Linguistic Change 语音的演变",
    "category": "P3",
    "frequency": "高频",
    "difficultyScore": 4.5,
    "path": "三月/5.P3 高频/",
    "filename": "218. P3 - The Causes of Linguistic Change 语音的演变【高】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/218. P3 - The Causes of Linguistic Change 语音的演变.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b006.p3-042.causes-linguistic-change",
    "questionTypes": [
      "summary-completion",
      "true-false-not-given",
      "matching-features"
    ],
    "questionTypeDetails": {
      "summary-completion": [
        "text_entry"
      ],
      "true-false-not-given": [
        "single_choice"
      ],
      "matching-features": [
        "option_mapping"
      ]
    }
  },
  "p3-low-219": {
    "examId": "p3-low-219",
    "dataKey": "p3-low-219",
    "script": "./p3-low-219.js",
    "title": "The origin of language 语言的起源",
    "category": "P3",
    "frequency": "高频",
    "difficultyScore": 4,
    "path": "三月/5.P3 高频/",
    "filename": "219. P3 - The origin of language 语言的起源.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/219. P3 - The origin of language 语言的起源.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b006.p3-020.origin-language",
    "questionTypes": [
      "multiple-choice",
      "matching-sentence-endings"
    ],
    "questionTypeDetails": {
      "multiple-choice": [
        "single_choice",
        "choice_set"
      ],
      "matching-sentence-endings": [
        "option_mapping"
      ]
    }
  },
  "p3-low-999": {
    "examId": "p3-low-999",
    "dataKey": "p3-low-999",
    "script": "./p3-low-999.js",
    "title": "Risk taking",
    "category": "P3",
    "frequency": "高频",
    "difficultyScore": 4,
    "path": "三月/5.P3 高频/",
    "filename": "P3 - Risk taking.html",
    "hasHtml": true,
    "hasPdf": false,
    "pdfFilename": "ReadingPractice/PDF/P3 - Risk taking.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b006.p3-035.risk-taking",
    "questionTypes": [
      "matching-sentence-endings",
      "matching-information",
      "multiple-choice"
    ],
    "questionTypeDetails": {
      "matching-sentence-endings": [
        "option_mapping"
      ],
      "matching-information": [
        "option_mapping"
      ],
      "multiple-choice": [
        "single_choice"
      ]
    }
  },
  "p3-medium-197": {
    "examId": "p3-medium-197",
    "dataKey": "p3-medium-197",
    "script": "./p3-medium-197.js",
    "title": "Australia’s Megafauna Controversy 巨兽灭绝",
    "category": "P3",
    "frequency": "中频",
    "difficultyScore": 4.5,
    "path": "三月/6.P3 次高频/",
    "filename": "197. P3 - Australia’s Megafauna Controversy 巨兽灭绝【次】.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/197. P3 - Australia’s Megafauna Controversy 巨兽灭绝.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b006.p3-040.megafauna",
    "questionTypes": [
      "yes-no-not-given",
      "summary-completion",
      "multiple-choice"
    ],
    "questionTypeDetails": {
      "yes-no-not-given": [
        "single_choice"
      ],
      "summary-completion": [
        "option_mapping"
      ],
      "multiple-choice": [
        "single_choice"
      ]
    }
  },
  "p3-low-198": {
    "examId": "p3-low-198",
    "dataKey": "p3-low-198",
    "script": "./p3-low-198.js",
    "title": "Child’s Play in Medieval England 中世纪的游戏",
    "category": "P3",
    "frequency": "低频",
    "difficultyScore": 4,
    "path": "三月/6.P3 次高频/",
    "filename": "198. P3 - Child’s Play in Medieval England 中世纪的游戏.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/198. P3 - Child’s Play in Medieval England 中世纪的游戏.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.matching-variants.features-main.childs-play",
    "questionTypes": [
      "matching-information",
      "matching-features",
      "yes-no-not-given"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "matching-features": [
        "option_mapping"
      ],
      "yes-no-not-given": [
        "single_choice"
      ]
    }
  },
  "p3-low-078": {
    "examId": "p3-low-078",
    "dataKey": "p3-low-078",
    "script": "./p3-low-078.js",
    "title": "P3 (ds做出来的) - Music Language We All Speak 音乐语言",
    "category": "P3",
    "frequency": "中频",
    "difficultyScore": 4.5,
    "path": "三月/6.P3 次高频/",
    "filename": "78. P3 (ds做出来的) - Music Language We All Speak 音乐语言.html",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/78. P3 (仅原文无题) - Music Language We All Speak 音乐语言.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-11",
    "questionTypes": [
      "short-answer",
      "true-false-not-given",
      "multiple-choice",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "short-answer": [
        "text_entry"
      ],
      "true-false-not-given": [
        "single_choice"
      ],
      "multiple-choice": [
        "single_choice"
      ],
      "summary-completion": [
        "text_entry"
      ]
    }
  },
  "p1-high-227": {
    "examId": "p1-high-227",
    "dataKey": "p1-high-227",
    "script": "./p1-high-227.js",
    "title": "The Whale Goes to Court 鲸鱼油",
    "category": "P1",
    "frequency": "高频",
    "difficultyScore": 3,
    "path": "ReadingPractice/PDF/",
    "filename": "227. P1 - The Whale Goes to Court 鲸鱼油.pdf",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/227. P1 - The Whale Goes to Court 鲸鱼油.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b002.p1-025.whale-goes-to-court",
    "questionTypes": [
      "true-false-not-given",
      "note-completion"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "note-completion": [
        "text_entry"
      ]
    }
  },
  "p2-high-225": {
    "examId": "p2-high-225",
    "dataKey": "p2-high-225",
    "script": "./p2-high-225.js",
    "title": "The problem of graffiti 涂鸦之困",
    "category": "P2",
    "frequency": "高频",
    "difficultyScore": 3.5,
    "path": "ReadingPractice/PDF/",
    "filename": "225. P2 - The problem of graffiti 涂鸦之困.pdf",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/225. P2 - The problem of graffiti 涂鸦之困.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.graffiti",
    "questionTypes": [
      "matching-information",
      "multiple-choice",
      "sentence-completion"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "multiple-choice": [
        "choice_set"
      ],
      "sentence-completion": [
        "text_entry"
      ]
    }
  },
  "p3-high-228": {
    "examId": "p3-high-228",
    "dataKey": "p3-high-228",
    "script": "./p3-high-228.js",
    "title": "On art and artists 艺术与艺术家",
    "category": "P3",
    "frequency": "中频",
    "difficultyScore": 4.5,
    "path": "ReadingPractice/PDF/",
    "filename": "228. P3 - On art and artists 艺术与艺术家.pdf",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/228. P3 - On art and artists 艺术与艺术家.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b006.p3-019.on-art-and-artists",
    "questionTypes": [
      "matching-information",
      "matching-features",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "matching-features": [
        "option_mapping"
      ],
      "summary-completion": [
        "text_entry"
      ]
    }
  },
  "p1-high-229": {
    "examId": "p1-high-229",
    "dataKey": "p1-high-229",
    "script": "./p1-high-229.js",
    "title": "New Understanding of Giraffes in the Wild 野生长颈鹿",
    "category": "P1",
    "frequency": "高频",
    "difficultyScore": 2.5,
    "path": "ReadingPractice/PDF/",
    "filename": "229. P1 - New Understanding of Giraffes in the Wild 野生长颈鹿.pdf",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/229. P1 - New Understanding of Giraffes in the Wild 野生长颈鹿.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.giraffe",
    "questionTypes": [
      "true-false-not-given",
      "table-completion"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "table-completion": [
        "text_entry"
      ]
    }
  },
  "p1-high-230": {
    "examId": "p1-high-230",
    "dataKey": "p1-high-230",
    "script": "./p1-high-230.js",
    "title": "The History of the Pencil 铅笔的历史",
    "category": "P1",
    "frequency": "高频",
    "difficultyScore": 1.5,
    "path": "ReadingPractice/PDF/",
    "filename": "230. P1 - The History of the Pencil 铅笔的历史.pdf",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/230. P1 - The History of the Pencil 铅笔的历史.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b002.pencil.standard",
    "questionTypes": [
      "note-completion",
      "true-false-not-given"
    ],
    "questionTypeDetails": {
      "note-completion": [
        "text_entry"
      ],
      "true-false-not-given": [
        "single_choice"
      ]
    }
  },
  "p1-high-231": {
    "examId": "p1-high-231",
    "dataKey": "p1-high-231",
    "script": "./p1-high-231.js",
    "title": "The History of the Pencil 铅笔的历史（流程图版）",
    "category": "P1",
    "frequency": "低频",
    "difficultyScore": 2,
    "path": "ReadingPractice/PDF/",
    "filename": "231. P1 - The History of the Pencil 铅笔的历史（流程图版）.pdf",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/231. P1 - The History of the Pencil 铅笔的历史（流程图版）.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b002.pencil.flow-chart",
    "questionTypes": [
      "note-completion",
      "true-false-not-given",
      "flow-chart"
    ],
    "questionTypeDetails": {
      "note-completion": [
        "text_entry"
      ],
      "true-false-not-given": [
        "single_choice"
      ],
      "flow-chart": [
        "text_entry"
      ]
    }
  },
  "p2-high-232": {
    "examId": "p2-high-232",
    "dataKey": "p2-high-232",
    "script": "./p2-high-232.js",
    "title": "The origin and development of applause 掌声的历史",
    "category": "P2",
    "frequency": "低频",
    "difficultyScore": 4,
    "path": "ReadingPractice/PDF/",
    "filename": "232. P2 - The origin and development of applause 掌声的历史.pdf",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/232. P2 - The origin and development of applause 掌声的历史.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.origin-and-development-of-applause",
    "questionTypes": [
      "heading-matching",
      "multiple-choice",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "heading-matching": [
        "option_mapping"
      ],
      "multiple-choice": [
        "choice_set"
      ],
      "summary-completion": [
        "text_entry"
      ]
    }
  },
  "p2-high-233": {
    "examId": "p2-high-233",
    "dataKey": "p2-high-233",
    "script": "./p2-high-233.js",
    "title": "Why don’t we sleep 失眠的原因",
    "category": "P2",
    "frequency": "高频",
    "difficultyScore": 3,
    "path": "ReadingPractice/PDF/",
    "filename": "233. P2 - Why don’t we sleep 失眠的原因.pdf",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/233. P2 - Why don’t we sleep 失眠的原因.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b009.p2-073.why-don-t-we-sleep",
    "questionTypes": [
      "summary-completion",
      "matching-information",
      "matching-features"
    ],
    "questionTypeDetails": {
      "summary-completion": [
        "text_entry"
      ],
      "matching-information": [
        "option_mapping"
      ],
      "matching-features": [
        "option_mapping"
      ]
    }
  },
  "p2-high-234": {
    "examId": "p2-high-234",
    "dataKey": "p2-high-234",
    "script": "./p2-high-234.js",
    "title": "How do plants talk to each other 植物交流",
    "category": "P2",
    "frequency": "高频",
    "difficultyScore": 4,
    "path": "ReadingPractice/PDF/",
    "filename": "234. P2 - The Secret Language of Plants 植物交流.pdf",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/234. P2 - The Secret Language of Plants 植物交流.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b004.p2-020.plants-talk",
    "questionTypes": [
      "heading-matching",
      "summary-completion",
      "matching-features"
    ],
    "questionTypeDetails": {
      "heading-matching": [
        "option_mapping"
      ],
      "summary-completion": [
        "text_entry"
      ],
      "matching-features": [
        "option_mapping"
      ]
    }
  },
  "p3-high-221": {
    "examId": "p3-high-221",
    "dataKey": "p3-high-221",
    "script": "./p3-high-221.js",
    "title": "The Animal Connection 动物联结",
    "category": "P3",
    "frequency": "低频",
    "difficultyScore": 4,
    "path": "ReadingPractice/PDF/",
    "filename": "221. P3 - The Animal Connection 动物联结.pdf",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/221. P3 - The Animal Connection 动物联结.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b006.p3-055.animal-connection",
    "questionTypes": [
      "yes-no-not-given",
      "summary-completion",
      "multiple-choice"
    ],
    "questionTypeDetails": {
      "yes-no-not-given": [
        "single_choice"
      ],
      "summary-completion": [
        "option_mapping"
      ],
      "multiple-choice": [
        "single_choice"
      ]
    }
  },
  "p2-high-235": {
    "examId": "p2-high-235",
    "dataKey": "p2-high-235",
    "script": "./p2-high-235.js",
    "title": "The return of the black-footed ferret 黑足鼬",
    "category": "P2",
    "frequency": "高频",
    "difficultyScore": 3,
    "path": "ReadingPractice/PDF/",
    "filename": "235. P2 - The return of the black-footed ferret 黑足鼬.pdf",
    "hasHtml": true,
    "hasPdf": false,
    "pdfFilename": "ReadingPractice/PDF/235. P2 - The return of the black-footed ferret 黑足鼬.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b004.p2-013.ferret",
    "questionTypes": [
      "sentence-completion",
      "matching-features",
      "matching-information"
    ],
    "questionTypeDetails": {
      "sentence-completion": [
        "text_entry"
      ],
      "matching-features": [
        "option_mapping"
      ],
      "matching-information": [
        "option_mapping"
      ]
    }
  },
  "p2-high-236": {
    "examId": "p2-high-236",
    "dataKey": "p2-high-236",
    "script": "./p2-high-236.js",
    "title": "War of the Plants 植物的战争",
    "category": "P2",
    "frequency": "中频",
    "difficultyScore": 4,
    "path": "",
    "filename": "",
    "hasHtml": true,
    "hasPdf": true,
    "pdfFilename": "ReadingPractice/PDF/P2 - War of the Plants.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b005.p2-044.war-of-the-plants",
    "questionTypes": [
      "matching-information",
      "true-false-not-given",
      "multiple-choice"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "true-false-not-given": [
        "single_choice"
      ],
      "multiple-choice": [
        "single_choice"
      ]
    }
  },
  "p3-high-229": {
    "examId": "p3-high-229",
    "dataKey": "p3-high-229",
    "script": "./p3-high-229.js",
    "title": "All in the family 兄弟姐妹的影响",
    "category": "P3",
    "frequency": "低频",
    "difficultyScore": 4,
    "path": "ReadingPractice/PDF/",
    "filename": "237. P3 - All in the family 兄弟姐妹的影响.pdf",
    "hasHtml": true,
    "hasPdf": false,
    "pdfFilename": "ReadingPractice/PDF/237. P3 - All in the family 兄弟姐妹的影响.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b006.p3-004.all-in-family",
    "questionTypes": [
      "yes-no-not-given",
      "multiple-choice",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "yes-no-not-given": [
        "single_choice"
      ],
      "multiple-choice": [
        "single_choice"
      ],
      "summary-completion": [
        "option_mapping"
      ]
    }
  },
  "p2-high-239": {
    "examId": "p2-high-239",
    "dataKey": "p2-high-239",
    "script": "./p2-high-239.js",
    "title": "Nanotechnology: the science of the very small 纳米科技",
    "category": "P2",
    "frequency": "中频",
    "difficultyScore": 3.5,
    "path": "ReadingPractice/PDF/",
    "filename": "239. P2 - Nanotechnology the science of the very small 纳米科技.pdf",
    "hasHtml": true,
    "hasPdf": false,
    "pdfFilename": "ReadingPractice/PDF/239. P2 - Nanotechnology the science of the very small 纳米科技.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b005.p2-038.nanotechnology",
    "questionTypes": [
      "summary-completion",
      "matching-information",
      "multiple-choice"
    ],
    "questionTypeDetails": {
      "summary-completion": [
        "text_entry"
      ],
      "matching-information": [
        "option_mapping"
      ],
      "multiple-choice": [
        "choice_set"
      ]
    }
  },
  "p2-low-240": {
    "examId": "p2-low-240",
    "dataKey": "p2-low-240",
    "script": "./p2-low-240.js",
    "title": "Coins - the first form of money 硬币起源",
    "category": "P2",
    "frequency": "中频",
    "difficultyScore": 3.5,
    "path": "assets/generated/reading-exams/",
    "filename": "reading-practice-unified.html",
    "hasHtml": true,
    "hasPdf": false,
    "pdfFilename": "ReadingPractice/PDF/P2 - Coins – the first form of money.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b005.p2-045.coins-first-money",
    "questionTypes": [
      "heading-matching",
      "multiple-choice",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "heading-matching": [
        "option_mapping"
      ],
      "multiple-choice": [
        "choice_set"
      ],
      "summary-completion": [
        "text_entry"
      ]
    }
  },
  "p1-high-240": {
    "examId": "p1-high-240",
    "dataKey": "p1-high-240",
    "script": "./p1-high-240.js",
    "title": "The Origins of Weather Forecasting 天气预报",
    "category": "P1",
    "frequency": "中频",
    "difficultyScore": 2.5,
    "path": "ReadingPractice/PDF/",
    "filename": "240. P1 - The Origins of Weather Forecasting 天气预报.pdf",
    "hasHtml": true,
    "hasPdf": false,
    "pdfFilename": "ReadingPractice/PDF/240. P1 - The Origins of Weather Forecasting 天气预报.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b002.p1-026.weather-forecasting",
    "questionTypes": [
      "true-false-not-given",
      "note-completion"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "note-completion": [
        "text_entry"
      ]
    }
  },
  "p2-low-242": {
    "examId": "p2-low-242",
    "dataKey": "p2-low-242",
    "script": "./p2-low-242.js",
    "title": "Walking and shoes in eighteenth-century London 伦敦鞋子的发展史",
    "category": "P2",
    "frequency": "低频",
    "difficultyScore": 3.5,
    "path": "ReadingPractice/PDF/",
    "filename": "242. P2 - Walking and shoes in eighteenth-century London 伦敦鞋子的发展史.pdf",
    "hasHtml": true,
    "hasPdf": false,
    "pdfFilename": "ReadingPractice/PDF/242. P2 - Walking and shoes in eighteenth-century London 伦敦鞋子的发展史.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b004.p2-001.walking-and-shoes",
    "questionTypes": [
      "matching-information",
      "multiple-choice",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "multiple-choice": [
        "choice_set"
      ],
      "summary-completion": [
        "text_entry"
      ]
    }
  },
  "p3-low-240": {
    "examId": "p3-low-240",
    "dataKey": "p3-low-240",
    "script": "./p3-low-240.js",
    "title": "How a prehistoric predator took to the skies 翼龙飞行",
    "category": "P3",
    "frequency": "low",
    "difficultyScore": null,
    "path": "ReadingPractice/PDF/",
    "filename": "P3 - How a prehistoric predator took to the skies.pdf",
    "hasHtml": true,
    "hasPdf": false,
    "pdfFilename": "ReadingPractice/PDF/P3 - How a prehistoric predator took to the skies.pdf",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "summary-completion",
      "yes-no-not-given",
      "multiple-choice"
    ],
    "questionTypeDetails": {
      "summary-completion": [
        "option_mapping"
      ],
      "yes-no-not-given": [
        "single_choice"
      ],
      "multiple-choice": [
        "single_choice"
      ]
    }
  },
  "p3-medium-241": {
    "examId": "p3-medium-241",
    "dataKey": "p3-medium-241",
    "script": "./p3-medium-241.js",
    "title": "Who looks after the children in today's Britain? 育儿分工",
    "category": "P3",
    "frequency": "中频",
    "difficultyScore": 4.5,
    "path": "ReadingPractice/PDF/",
    "filename": "P3 - Who looks after the children in today's Britain.pdf",
    "hasHtml": true,
    "hasPdf": false,
    "pdfFilename": "ReadingPractice/PDF/P3 - Who looks after the children in today's Britain.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b006.p3-036.who-looks-after-children",
    "questionTypes": [
      "matching-information",
      "multiple-choice",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "multiple-choice": [
        "single_choice"
      ],
      "summary-completion": [
        "text_entry"
      ]
    }
  },
  "p2-medium-243": {
    "examId": "p2-medium-243",
    "dataKey": "p2-medium-243",
    "script": "./p2-medium-243.js",
    "title": "The internal body clock 生物钟",
    "category": "P2",
    "frequency": "中频",
    "difficultyScore": 3.5,
    "path": "",
    "filename": "",
    "hasHtml": true,
    "hasPdf": false,
    "pdfFilename": "ReadingPractice/PDF/P2 - The internal body clock 生物钟.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b005.p2-054.internal-body-clock",
    "questionTypes": [
      "matching-information",
      "summary-completion",
      "multiple-choice"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "summary-completion": [
        "text_entry"
      ],
      "multiple-choice": [
        "choice_set"
      ]
    }
  },
  "p3-medium-244": {
    "examId": "p3-medium-244",
    "dataKey": "p3-medium-244",
    "script": "./p3-medium-244.js",
    "title": "Look who was talking 语言的起源",
    "category": "P3",
    "frequency": "低频",
    "difficultyScore": 4,
    "path": "",
    "filename": "",
    "hasHtml": true,
    "hasPdf": false,
    "pdfFilename": "ReadingPractice/PDF/P3 - Look who was talking.pdf",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b006.p3-053.look-who-was-talking",
    "questionTypes": [
      "matching-features",
      "yes-no-not-given"
    ],
    "questionTypeDetails": {
      "matching-features": [
        "option_mapping"
      ],
      "yes-no-not-given": [
        "single_choice"
      ]
    }
  },
  "p2-medium-245": {
    "examId": "p2-medium-245",
    "dataKey": "p2-medium-245",
    "script": "./p2-medium-245.js",
    "title": "Understanding climate change 理解气候变化",
    "category": "P2",
    "frequency": "低频",
    "difficultyScore": 3.5,
    "path": "",
    "filename": "",
    "hasHtml": true,
    "hasPdf": false,
    "pdfFilename": "",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.climate",
    "questionTypes": [
      "summary-completion",
      "table-completion",
      "multiple-choice",
      "true-false-not-given"
    ],
    "questionTypeDetails": {
      "summary-completion": [
        "text_entry"
      ],
      "table-completion": [
        "text_entry"
      ],
      "multiple-choice": [
        "choice_set"
      ],
      "true-false-not-given": [
        "single_choice"
      ]
    }
  },
  "p1-medium-246": {
    "examId": "p1-medium-246",
    "dataKey": "p1-medium-246",
    "script": "./p1-medium-246.js",
    "title": "Socotra Island 索科特拉岛",
    "category": "P1",
    "frequency": "低频",
    "difficultyScore": 2.5,
    "path": "",
    "filename": "",
    "hasHtml": true,
    "hasPdf": false,
    "pdfFilename": "",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.socotra-island",
    "questionTypes": [
      "true-false-not-given",
      "note-completion"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "note-completion": [
        "text_entry"
      ]
    }
  },
  "p1-medium-247": {
    "examId": "p1-medium-247",
    "dataKey": "p1-medium-247",
    "script": "./p1-medium-247.js",
    "title": "Building a castle 建造城堡",
    "category": "P1",
    "frequency": "低频",
    "difficultyScore": 3,
    "path": "",
    "filename": "",
    "hasHtml": true,
    "hasPdf": false,
    "pdfFilename": "",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.castle",
    "questionTypes": [
      "true-false-not-given",
      "multiple-choice",
      "flow-chart"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "multiple-choice": [
        "choice_set"
      ],
      "flow-chart": [
        "text_entry"
      ]
    }
  },
  "p2-medium-248": {
    "examId": "p2-medium-248",
    "dataKey": "p2-medium-248",
    "script": "./p2-medium-248.js",
    "title": "Introduction to a book about the assessment of carbon footprints 碳足迹",
    "category": "P2",
    "frequency": "高频",
    "difficultyScore": 3.5,
    "path": "",
    "filename": "",
    "hasHtml": true,
    "hasPdf": false,
    "pdfFilename": "",
    "sourceKind": "generated-reading",
    "frequencyMonth": "2026-12",
    "zyzPassageId": "passage.b011.new-014.introduction-to-a-book-about-the-assessment-of-carbon-footprints",
    "questionTypes": [
      "matching-information",
      "multiple-choice",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "multiple-choice": [
        "choice_set"
      ],
      "summary-completion": [
        "text_entry"
      ]
    }
  },
  "p3-medium-248": {
    "examId": "p3-medium-248",
    "dataKey": "p3-medium-248",
    "script": "./p3-medium-248.js",
    "title": "Marketing and Mind Control 营销心理学",
    "category": "P3",
    "frequency": "中频",
    "difficultyScore": 4.5,
    "path": "",
    "filename": "",
    "hasHtml": true,
    "hasPdf": false,
    "pdfFilename": "",
    "sourceKind": "generated-reading",
    "zyzPassageId": "passage.b009.p3-073.marketing-and-mind-control",
    "frequencyMonth": "2026-12",
    "questionTypes": [
      "multiple-choice",
      "yes-no-not-given",
      "matching-sentence-endings"
    ],
    "questionTypeDetails": {
      "multiple-choice": [
        "single_choice"
      ],
      "yes-no-not-given": [
        "single_choice"
      ],
      "matching-sentence-endings": [
        "option_mapping"
      ]
    }
  },
  "p1-medium-249": {
    "examId": "p1-medium-249",
    "dataKey": "p1-medium-249",
    "script": "./p1-medium-249.js",
    "title": "Mystery Drawing 达芬奇画作",
    "category": "P1",
    "frequency": "中频",
    "difficultyScore": 2.5,
    "path": "",
    "filename": "",
    "hasHtml": true,
    "hasPdf": false,
    "pdfFilename": "",
    "sourceKind": "generated-reading",
    "zyzPassageId": "passage.b009.p1-070.mystery-drawing",
    "frequencyMonth": "2026-12",
    "questionTypes": [
      "note-completion",
      "true-false-not-given"
    ],
    "questionTypeDetails": {
      "note-completion": [
        "text_entry"
      ],
      "true-false-not-given": [
        "single_choice"
      ]
    }
  },
  "p2-high-250": {
    "examId": "p2-high-250",
    "dataKey": "p2-high-250",
    "script": "./p2-high-250.js",
    "title": "Seeing in the Sea 海中视觉",
    "category": "P2",
    "frequency": "低频",
    "difficultyScore": 3.5,
    "path": "",
    "filename": "",
    "hasHtml": true,
    "hasPdf": false,
    "pdfFilename": "",
    "sourceKind": "generated-reading",
    "zyzPassageId": "passage.b007.p2-060.seeing-in-the-sea",
    "frequencyMonth": "2026-12",
    "questionTypes": [
      "matching-information",
      "multiple-choice",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "multiple-choice": [
        "choice_set"
      ],
      "summary-completion": [
        "text_entry"
      ]
    }
  },
  "p1-medium-251": {
    "examId": "p1-medium-251",
    "dataKey": "p1-medium-251",
    "script": "./p1-medium-251.js",
    "title": "Learning by example 动物学习",
    "category": "P1",
    "frequency": "低频",
    "difficultyScore": 3,
    "path": "",
    "filename": "",
    "hasHtml": true,
    "hasPdf": false,
    "pdfFilename": "",
    "sourceKind": "generated-reading",
    "zyzPassageId": "passage.b009.p1-069.learning-by-example-evidence-from-studies-of-rats-and-birds",
    "frequencyMonth": "2026-12",
    "questionTypes": [
      "matching-information",
      "true-false-not-given",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "true-false-not-given": [
        "single_choice"
      ],
      "summary-completion": [
        "option_mapping"
      ]
    }
  },
  "p2-low-252": {
    "examId": "p2-low-252",
    "dataKey": "p2-low-252",
    "script": "./p2-low-252.js",
    "title": "Goya's portraits Goya的肖像画",
    "category": "P2",
    "frequency": "低频",
    "frequencyMonth": "2026-12",
    "difficultyScore": 4,
    "path": "assets/generated/reading-exams/",
    "filename": "p2-low-252.js",
    "hasHtml": true,
    "hasPdf": false,
    "pdfFilename": "",
    "sourceKind": "generated-reading",
    "zyzPassageId": "passage.owner.20261005.overnight.n046",
    "questionTypes": [
      "matching-information",
      "multiple-choice",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "matching-information": [
        "option_mapping"
      ],
      "multiple-choice": [
        "choice_set"
      ],
      "summary-completion": [
        "text_entry"
      ]
    }
  },
  "p2-low-253": {
    "examId": "p2-low-253",
    "dataKey": "p2-low-253",
    "script": "./p2-low-253.js",
    "title": "IQ Scores 智商分数",
    "category": "P2",
    "frequency": "低频",
    "frequencyMonth": "2026-12",
    "difficultyScore": 4,
    "path": "assets/generated/reading-exams/",
    "filename": "p2-low-253.js",
    "hasHtml": true,
    "hasPdf": false,
    "pdfFilename": "",
    "sourceKind": "generated-reading",
    "zyzPassageId": "passage.owner.20261005.overnight.n094-n122",
    "questionTypes": [
      "matching-features",
      "matching-information",
      "summary-completion"
    ],
    "questionTypeDetails": {
      "matching-features": [
        "option_mapping"
      ],
      "matching-information": [
        "option_mapping"
      ],
      "summary-completion": [
        "text_entry"
      ]
    }
  },
  "p1-high-254": {
    "examId": "p1-high-254",
    "dataKey": "p1-high-254",
    "script": "./p1-high-254.js",
    "title": "Traditional Maori Fish Hooks 传统毛利鱼钩",
    "category": "P1",
    "frequency": "高频",
    "frequencyMonth": "2026-12",
    "difficultyScore": 3,
    "path": "assets/generated/reading-exams/",
    "filename": "p1-high-254.js",
    "hasHtml": true,
    "hasPdf": false,
    "pdfFilename": "",
    "sourceKind": "generated-reading",
    "zyzPassageId": "passage.owner.20261005.overnight.n063",
    "questionTypes": [
      "true-false-not-given",
      "note-completion"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "note-completion": [
        "text_entry"
      ]
    }
  },
  "p3-high-255": {
    "examId": "p3-high-255",
    "dataKey": "p3-high-255",
    "script": "./p3-high-255.js",
    "title": "Songs of Ourselves 属于我们自己的歌",
    "category": "P3",
    "frequency": "高频",
    "frequencyMonth": "2026-12",
    "difficultyScore": 4.5,
    "path": "assets/generated/reading-exams/",
    "filename": "p3-high-255.js",
    "hasHtml": true,
    "hasPdf": false,
    "pdfFilename": "",
    "sourceKind": "generated-reading",
    "zyzPassageId": "passage.owner.20261004.intake2.f14",
    "questionTypes": [
      "heading-matching",
      "matching-features",
      "multiple-choice"
    ],
    "questionTypeDetails": {
      "heading-matching": [
        "option_mapping"
      ],
      "matching-features": [
        "option_mapping"
      ],
      "multiple-choice": [
        "single_choice"
      ]
    }
  },
  "p3-high-256": {
    "examId": "p3-high-256",
    "dataKey": "p3-high-256",
    "script": "./p3-high-256.js",
    "title": "The controversy about the origins of money – did it really originate from bartering? 关于货币起源的争论：货币真的源于物物交换吗？",
    "category": "P3",
    "frequency": "高频",
    "frequencyMonth": "2026-12",
    "difficultyScore": 4.5,
    "path": "assets/generated/reading-exams/",
    "filename": "p3-high-256.js",
    "hasHtml": true,
    "hasPdf": false,
    "pdfFilename": "",
    "sourceKind": "generated-reading",
    "zyzPassageId": "passage.owner.20261004.intake2.f16",
    "questionTypes": [
      "multiple-choice",
      "summary-completion",
      "yes-no-not-given"
    ],
    "questionTypeDetails": {
      "multiple-choice": [
        "single_choice"
      ],
      "summary-completion": [
        "option_mapping"
      ],
      "yes-no-not-given": [
        "single_choice"
      ]
    }
  },
  "p1-high-257": {
    "examId": "p1-high-257",
    "dataKey": "p1-high-257",
    "script": "./p1-high-257.js",
    "title": "The Sunlight Soap Story 阳光牌肥皂",
    "category": "P1",
    "frequency": "高频",
    "frequencyMonth": "2026-12",
    "difficultyScore": 2.5,
    "path": "assets/generated/reading-exams/",
    "filename": "p1-high-257.js",
    "hasHtml": true,
    "hasPdf": false,
    "pdfFilename": "",
    "sourceKind": "generated-reading",
    "zyzPassageId": "passage.owner.20261005.adjudication.n062",
    "questionTypes": [
      "true-false-not-given",
      "note-completion"
    ],
    "questionTypeDetails": {
      "true-false-not-given": [
        "single_choice"
      ],
      "note-completion": [
        "text_entry"
      ]
    }
  },
  "p2-medium-258": {
    "examId": "p2-medium-258",
    "dataKey": "p2-medium-258",
    "script": "./p2-medium-258.js",
    "title": "Pantomime 英式圣诞童话剧",
    "category": "P2",
    "frequency": "中频",
    "difficultyScore": 3,
    "path": "assets/generated/reading-exams/",
    "filename": "p2-medium-258.js",
    "hasHtml": true,
    "hasPdf": false,
    "pdfFilename": "",
    "sourceKind": "generated-reading",
    "questionTypes": [
      "heading-matching",
      "sentence-completion",
      "matching-features"
    ],
    "questionTypeDetails": {
      "heading-matching": [
        "option_mapping"
      ],
      "sentence-completion": [
        "text_entry"
      ],
      "matching-features": [
        "option_mapping"
      ]
    }
  }
};

  // Released duplicates of one passage. A retired ID keeps resolving to the
  // entry that superseded it, but only canonical entries are listed.
  const RETIRED_EXAM_IDS = {
    "p2-high-192": "p2-low-104",
    "p2-low-051": "p2-low-140",
    "p2-medium-058": "p2-low-147"
  };
  Object.keys(RETIRED_EXAM_IDS).forEach(function aliasRetiredExam(id) {
    Object.defineProperty(manifest, id, { value: manifest[RETIRED_EXAM_IDS[id]], enumerable: false });
  });

  function resolveReadingExamId(id) {
    const key = id == null ? '' : String(id);
    return Object.prototype.hasOwnProperty.call(RETIRED_EXAM_IDS, key) ? RETIRED_EXAM_IDS[key] : key;
  }

  function clonePathRoot() {
    return Object.assign({}, PATH_ROOT);
  }

  function cloneIndexEntry(entry) {
    return Object.assign({}, entry, cloneQuestionTypeMetadata(entry));
  }

  function cloneQuestionTypeMetadata(entry) {
    return {
      questionTypes: Array.isArray(entry.questionTypes) ? entry.questionTypes.slice() : [],
      questionTypeDetails: Object.fromEntries(Object.entries(entry.questionTypeDetails || {}).map(function ([type, variants]) { return [type, variants.slice()]; }))
    };
  }

  function buildReadingExamIndex() {
    const index = Object.keys(manifest).map(function mapEntry(id) {
      const entry = manifest[id] || {};
      return {
        id: entry.examId || id,
        title: entry.title || '',
        category: entry.category || '',
        frequency: entry.frequency || '',
        ...cloneQuestionTypeMetadata(entry),
        difficultyScore: entry.difficultyScore,
        path: entry.path || '',
        filename: entry.filename || '',
        hasHtml: entry.hasHtml === true,
        hasPdf: entry.hasPdf === true,
        pdfFilename: entry.pdfFilename || '',
        sourceKind: entry.sourceKind || (entry.script ? 'generated-reading' : 'pdf-only'),
        type: 'reading'
      };
    });
    index.pathRoot = clonePathRoot();
    return index;
  }

  function getReadingExamIndex() {
    const index = global.__READING_EXAM_INDEX__;
    const cloned = Array.isArray(index) ? index.map(cloneIndexEntry) : buildReadingExamIndex();
    cloned.pathRoot = clonePathRoot();
    return cloned;
  }

  global.__READING_EXAM_MANIFEST__ = manifest;
  global.__READING_EXAM_ALIASES__ = Object.freeze(Object.assign({}, RETIRED_EXAM_IDS));
  global.resolveReadingExamId = resolveReadingExamId;
  global.__READING_EXAM_INDEX__ = buildReadingExamIndex();
  global.__READING_EXAM_INDEX__.pathRoot = clonePathRoot();
  global.__READING_EXAM_PATH_ROOT__ = clonePathRoot();
  global.getReadingExamIndex = getReadingExamIndex;
  global.getReadingExamIndex.pathRoot = clonePathRoot();
  global.completeExamIndex = getReadingExamIndex();
})(typeof window !== "undefined" ? window : globalThis);
