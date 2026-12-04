use super::*;

#[test]
fn authorizes_only_a_new_material_request_explicit_in_this_turn() {
    let cases = [
        ("为什么这道题选 FALSE？", None),
        ("它为什么不是 Not Given？", None),
        ("那第二题呢？", None),
        ("那还能再给我一个吗？", None),
        ("能给我另一种解法吗？", None),
        ("找出这篇文章的另一道题", None),
        ("找一下同一份资料里的其他题", None),
        ("给我讲另一道题的解法，还是这套题。", None),
        ("请给这道题再来一道解析", None),
        ("这个句子里的‘找一道类似题’是什么意思？", None),
        ("「请再给我一道类似的题」", None),
        ("不要找其他题，只讲当前题。", None),
        ("给我一道类似题，不过别查题库。", None),
        ("再给我一道类似题，但仍然只在这篇文章里。", None),
        ("再给我一道类似题，在这篇文章里面。", None),
        ("帮我找类似练习，限定当前材料。", None),
        ("我没有让你找别的题，继续讲刚才那道。", None),
        ("The History of Tea", None),
        (
            "Why is the correct heading for paragraph A 'A chance discovery'?",
            None,
        ),
        ("What about the next one?", None),
        ("Could you give me more detail on this question?", None),
        ("Can you find another question in this passage?", None),
        ("Give me another question using the same passage.", None),
        ("Can you give me another exercise with this text?", None),
        ("Show me more questions from the next paragraph.", None),
        (
            "Can you recommend a different technique to answer question 14?",
            None,
        ),
        (
            "Find another question, but keep within the current passage.",
            None,
        ),
        (
            "Find another practice exercise, but only from this material.",
            None,
        ),
        ("Find another practice exercise, from this material.", None),
        (
            "Find a similar reading exercise；no searching in the library.",
            None,
        ),
        (
            "Can you find a similar reading exercise, 不要从 library 找。",
            None,
        ),
        ("再给我一道类似练习，but do not use other materials.", None),
        (
            "The instructions say “find a similar reading exercise”；先解释第14题。",
            None,
        ),
        ("请解释这句：`Find another exercise.`", None),
        ("Please don't give me a similar practice question.", None),
        (
            "Find another practice exercise. Actually, do not search the library.",
            None,
        ),
        (
            r#"What does "find a different practice exercise" mean?"#,
            None,
        ),
        (
            "My tutor said, find another exercise from the book. What did she mean?",
            None,
        ),
        (
            "Can you give me another exercise like this?",
            Some(OtherPractice::Similar),
        ),
        (
            "Recommend a similar IELTS reading exercise.",
            Some(OtherPractice::Similar),
        ),
        (
            "Do you have any other matching headings exercises?",
            Some(OtherPractice::Similar),
        ),
        ("再给我一道类似的阅读题", Some(OtherPractice::Similar)),
        ("有没有同类型的题可以练习？", Some(OtherPractice::Similar)),
        ("换一道同类题", Some(OtherPractice::Similar)),
        (
            "先解释第14题，再找一道类似题。",
            Some(OtherPractice::Similar),
        ),
        (
            "Explain q14 and find a similar exercise.",
            Some(OtherPractice::Similar),
        ),
        (
            "Could you find another exercise about ancient tea?",
            Some(OtherPractice::Topic),
        ),
        (
            r#"Find a similar exercise about "other uses of lotus"."#,
            Some(OtherPractice::Topic),
        ),
        (
            "Find a similar exercise from a different practice material: The History of Tea",
            Some(OtherPractice::Topic),
        ),
        (
            "先解释Q14，再 recommend a similar reading exercise about wetlands.",
            Some(OtherPractice::Topic),
        ),
        (
            "Can you recommend 一道类似阅读题？",
            Some(OtherPractice::Similar),
        ),
        (
            r#"Find a similar exercise about "why teachers say only from this material"."#,
            Some(OtherPractice::Topic),
        ),
        (
            "请找一道关于城市湿地的其他阅读练习。",
            Some(OtherPractice::Topic),
        ),
        (
            "先解释第14题，顺便推荐另一篇关于城市湿地的阅读材料。",
            Some(OtherPractice::Topic),
        ),
    ];
    for (text, expected) in cases {
        assert_eq!(other_practice(text), expected, "{text}");
    }
}
