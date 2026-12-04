//! Permission for this turn. Chat history and model outputs never grant it.

use std::sync::LazyLock;

use regex::Regex;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OtherPractice {
    Similar,
    Topic,
}

static DENIAL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?ix)
      \b(?:don['’]t|do\s+not|never|no\s+need\s+to|avoid)\s+
        (?:(?:go|please|want\s+you\s+to|mean\s+you\s+should)\s+)?
        (?:search|look\s+up|find|recommend|suggest|pick)\b
      | \b(?:no|without)\s+(?:searching|browsing|looking\s+up)\b
      | \b(?:don['’]t|do\s+not|never)\s+(?:give|show|send)\s+(?:me\s+)?
        (?:any\s+)?(?:another|other|different|similar|more)\b
      | \b(?:no|without|don['’]t\s+use|do\s+not\s+use|not\s+(?:from|in))\s+
        (?:(?:any|a|an)\s+)?(?:external|other|outside|different)\s+
        (?:materials?|sources?|exercises?|passages?)\b
      | \b(?:not\s+from|don['’]t\s+use|do\s+not\s+use|without)\s+
        (?:the\s+)?(?:local\s+|practice\s+)?(?:library|catalog(?:ue)?|corpus)\b
      | \b(?:only|just)\s+(?:explain|use|discuss|answer)\b[^,;.!?]{0,40}
        \b(?:this|current|same)\b
      | (?:别|不用|不要|不必|不想|不需要|不是[让要])\s*(?:再|去|帮我|给我){0,2}\s*
        (?:查|搜|找|推荐|挑选|另|其他|别的|类似|相似|同类|跨|题库|search\b|look\b)
      | (?:别|不用|不要|不必|无需)\s*(?:再|去)?\s*(?:从|在|用)\s*
        (?:本地题库|题库|别的材料|其他材料|(?:the\s+)?library\b)
      | (?:只|仅)(?:需|要|想)?(?:讲|看|解释|分析|回答)(?:这|当前|本|这一)",
    )
    .unwrap()
});

// A restriction can follow the request it qualifies, or mix languages with
// it. Resolve it before examining any positive clauses.
static BOUND_TO_CURRENT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?ix)
      (?:
        \b(?:only|solely|exclusively|just)\s+(?:from|within|inside|in|using|use)\s+
        | \b(?:stay|stick|keep|limit|restrict)\b[^,;.!?]{0,32}\b(?:within|inside|in|to|with)\s+
        | (?:^|[,;.!?])\s*(?:but\s+)?(?:from|within|inside|in)\s+
      )
        (?:this|current|the(?:\s+(?:same|current))?)\s+
        (?:material|passage|article|text|test|exercise|set|question|packet|sheet)\b
      | \b(?:this|current|the\s+(?:same|current))\s+
        (?:material|passage|article|text|test|exercise|set|question|packet|sheet)\s+only\b
      | (?:只|仅|就|限于|限定在?|(?:^|[，,；。])\s*(?:但)?(?:从|在))
        (?:能|要|用|使用|限于|限在|从|在){0,3}\s*
        (?:这篇|这套|这份|这道|当前|同一篇|同一份|本篇|本套|本文|本资料)
        (?:文章|材料|题目|阅读|练习|资料|试卷|题)?(?:里|中|内|范围|。|，|；|\s|$)",
    )
    .unwrap()
});

static CLAUSE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)[,，]|\s+(?:and(?:\s+then)?|then|but|also)\s+").unwrap());

static DIRECT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?ix)^\s*
      (?:
        (?:(?:please|kindly)\s+|(?:can|could|would|will)\s+you\s+|i\s+want\s+you\s+to\s+)*
          (?:explain|answer|check|show|give|send|find|recommend|suggest|pick|look|walk|help)\b
        | (?:然后|接着|请|先|再|帮我|能不能|可以|能否|想要|我想|麻烦|顺便|另外)*
          (?:讲|解释|看|分析|比较|回答|给|来|找|搜|查|推荐|挑|选|发)
      )",
    )
    .unwrap()
});

static CONTINUATION_ZH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*(?:然后|接着|顺便|再|也请)\s*").unwrap());

static EN_REQUEST: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?ix)^\s*
      (?:
        (?:(?:please|kindly)\s+|(?:can|could|would|will)\s+you\s+|i\s+want\s+you\s+to\s+)*
          (?:give|show|send|find|recommend|suggest|pick|search|look\s+for|look\s+up)\b
        | (?:do\s+you\s+have|are\s+there|(?:can|could|may)\s+i\s+get|i(?:['’]d\s+like|\s+want))\b
      )",
    )
    .unwrap()
});

static EN_EXERCISE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"(?ix)
      \b(?:another|different|alternative|similar|comparable|related|other|more)\b
        (?:[\s-]+[\pL\pN]+){0,7}[\s-]+
        (?:exercise|question|practice(?:\s+(?:material|question|set))?|drill|passage|text|material|test)s?\b
      | \b(?:exercise|question|drill|passage|text|material|test)s?\s+(?:like\s+this|from\s+elsewhere)\b"
).unwrap()
});

static ZH_REQUEST: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?x)^\s*
        (?:(?:然后|接着|请|先|再|帮我|能不能|可以|能否|想要|我想|想|麻烦|顺便|另外|想问)*
          (?:给|来|找|搜|查|推荐|挑|选|发|有没有|有没|还有)
        | (?:能不能|可以|能否)?\s*(?:换一道|换一份|换一篇))",
    )
    .unwrap()
});

static ZH_EXERCISE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"(?x)
      (?:另(?:一|外|找|选)?|其他|别的|不同|类似|相似|同(?:类|类型)|再(?:来|找|给|推荐|挑)|换一)
        [^。！？；，,]{0,24}(?:练习|问题|题目|题|篇文章|阅读文章|材料|阅读篇章)
      | (?:有没有|还有|给我)[^。！？；，,]{0,12}(?:练习|题目|题|材料)[^。！？；，,]{0,8}(?:类似|相似|同类)"
).unwrap()
});

static CURRENT_MATERIAL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?ix)
      \b(?:in|of|from|within|on|about|for|to|using|with|answer|solve|explain|approach)\s+
        (?:this|the\s+(?:same|current|next|previous))\s+
        (?:test|passage|material|set|question|exercise|text|paragraph|section|packet|sheet)\b
      | \b(?:explain|answer|solve|approach)\s+q(?:uestion)?\s*[0-9]+\b
      | \b(?:this|the\s+same|the\s+current)\s+(?:question|exercise)\b\s+(?:again|another\s+way)
      | (?:这篇|这套|同一篇|同一份|当前|本篇|本套|本文|本资料)(?:文章|材料|题目|阅读|练习|资料|试卷)?(?:里|中|内|的)
      | (?:给我|帮我)(?:讲|解释|分析|说明|回答)
      | (?:什么意思|是什么意思|怎么做|怎么写|怎么答|的解法|如何做|怎么解释)\s*$",
    )
    .unwrap()
});

static TOPIC: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?ix)
      [:：]\s*\S | \b(?:about|on|concerning|focused\s+on|focusing\s+on)\s+\S
      | (?:关于|主题是|围绕|有关|关键词)\s*\S",
    )
    .unwrap()
});

pub(super) fn other_practice(text: &str) -> Option<OtherPractice> {
    let text = without_quotations(text);
    if DENIAL.is_match(&text) || BOUND_TO_CURRENT.is_match(&text) {
        return None;
    }
    let mut matched = None;
    for sentence in text.split(['.', '?', '!', ';', '\n', '。', '？', '！', '；']) {
        let mut clauses = CLAUSE.split(sentence);
        let Some(first) = clauses.next() else {
            continue;
        };
        for clause in std::iter::once(first).chain(clauses.filter(|_| DIRECT.is_match(first))) {
            if CURRENT_MATERIAL.is_match(clause) {
                continue;
            }
            let english_request = CONTINUATION_ZH.replace(clause, "");
            let request = EN_REQUEST.is_match(&english_request) || ZH_REQUEST.is_match(clause);
            let other_exercise = EN_EXERCISE.is_match(clause) || ZH_EXERCISE.is_match(clause);
            if request && other_exercise {
                if TOPIC.is_match(clause) {
                    return Some(OtherPractice::Topic);
                }
                matched = Some(OtherPractice::Similar);
            }
        }
    }
    matched
}

fn without_quotations(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut end = None;
    let mut previous = ' ';
    let mut next = text.chars().peekable();
    while let Some(ch) = next.next() {
        let apostrophe = matches!(ch, '\'' | '’')
            && previous.is_alphanumeric()
            && next.peek().is_some_and(|ch| ch.is_alphanumeric());
        if let Some(close) = end {
            if ch == close && !apostrophe {
                end = None;
            }
        } else {
            end = match ch {
                '"' | '`' => Some(ch),
                '\'' if !apostrophe => Some(ch),
                '“' => Some('”'),
                '‘' => Some('’'),
                '「' => Some('」'),
                '『' => Some('』'),
                '《' => Some('》'),
                _ => None,
            };
            // Preserve a subject written in quotes as a subject, while its
            // words cannot be interpreted as additional request instructions.
            result.push(if end.is_some() { '\u{fffc}' } else { ch });
        }
        previous = ch;
    }
    result
}

#[cfg(test)]
#[path = "../../../../developer/tests/rust/coach_practice_scope.rs"]
mod tests;
