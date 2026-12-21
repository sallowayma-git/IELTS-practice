//! Match whole values in the learner's message before a tool can write them.
//! Matching the quote alone would let a caller clip "7.5" to "7".

use std::sync::LazyLock;

use chrono::{Datelike, NaiveDate};
use regex::{Captures, Regex};

static DATE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?:(?P<year>[0-9]{4})\s*[-./年]\s*|(?P<relative>今年|明年|后年)\s*)?",
        r"(?P<month>[0-9]{1,2}|[一二三四五六七八九十]{1,2})\s*(?P<sep>月|[-./])\s*",
        r"(?P<day>[0-9]{1,2}|[一二三四五六七八九十]{1,3})(?:\s*[日号])?"
    )).unwrap()
});
static NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[0-9]+(?:\.[0-9]+)?").unwrap());

fn date_number(text: &str) -> Option<u32> {
    let digit = |part: &str| "零一二三四五六七八九".chars().position(|c| part == c.to_string()).map(|i| i as u32);
    if let Some((tens, ones)) = text.split_once('十') {
        let tens = if tens.is_empty() { 1 } else { digit(tens)? };
        let ones = if ones.is_empty() { 0 } else { digit(ones)? };
        return Some(10 * tens + ones);
    }
    text.parse().ok().or_else(|| digit(text))
}

fn resolve_date(parts: &Captures<'_>, today: NaiveDate) -> Option<NaiveDate> {
    let month = date_number(&parts["month"])?;
    let day = date_number(&parts["day"])?;
    let year = match (parts.name("year"), parts.name("relative").map(|m| m.as_str())) {
        (Some(full), _) => full.as_str().parse().ok()?,
        (_, Some("今年")) => today.year(),
        (_, Some("明年")) => today.year() + 1,
        (_, Some("后年")) => today.year() + 2,
        // A bare decimal might be a band. A past month/day needs a year.
        _ if matches!(&parts["sep"], "月" | "/") => today.year(),
        _ => return None,
    };
    NaiveDate::from_ymd_opt(year, month, day)
}

fn half_width(text: &str) -> String {
    text.chars().map(|c| match c {
        '０'..='９' | '．' | '／' | '－' => char::from_u32(c as u32 - 0xfee0).unwrap(),
        _ => c,
    }).collect()
}

fn is_band(message: &str, number: regex::Match<'_>, expected: f64) -> bool {
    let suffix = message[number.end()..].trim_start();
    number.as_str().parse::<f64>().ok() == Some(expected)
        && !suffix.starts_with(['月', '日', '号', '年', '天', '次', '周', '点', '小', '道', '套'])
        && !suffix.starts_with("分钟")
        && !message[..number.start()].trim_end().ends_with("考了")
}

pub fn quote_states_goal(
    message: &str,
    quote: &str,
    band: Option<f64>,
    date: Option<&str>,
    today: NaiveDate,
) -> bool {
    if quote.is_empty() || !message.contains(quote) {
        return false;
    }
    let message = half_width(message);
    let quote = half_width(quote);
    let dates: Vec<_> = DATE.captures_iter(&message)
        .filter(|parts| parts.name("year").is_some() || matches!(&parts["sep"], "月" | "/"))
        .collect();
    let matching_dates: Vec<_> = dates.iter().filter_map(|parts| {
        let token = parts.get(0)?;
        let exact = !message[..token.start()].ends_with(|c: char| c.is_ascii_digit())
            && !message[token.end()..].starts_with(|c: char| c.is_ascii_digit());
        (exact && resolve_date(parts, today)?.to_string() == date?).then_some(token)
    }).collect();
    let matching_bands: Vec<_> = NUMBER.find_iter(&message)
        .filter(|number| band.is_some_and(|value| is_band(&message, *number, value)))
        .filter(|number| !dates.iter().any(|parts| parts.get(0).unwrap().range().contains(&number.start())))
        .collect();
    message.match_indices(quote.as_str()).any(|(start, _)| {
        let quoted = |m: &regex::Match<'_>| m.start() >= start && m.end() <= start + quote.len();
        (date.is_none() || matching_dates.iter().any(quoted))
            && (band.is_none() || matching_bands.iter().any(quoted))
    })
}
