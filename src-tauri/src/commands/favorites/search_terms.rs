//! 纯本地检索词规范化、离线中日英同义词扩展与多字段打分（零外部 API）。

use super::db::FavoriteRow;
use super::synonyms::SYNONYM_GROUPS;

#[derive(Debug, Clone)]
pub struct TermGroup {
    pub alternatives: Vec<String>,
    pub weight: f32,
}

#[derive(Debug, Clone, Default)]
pub struct QueryPlan {
    pub groups: Vec<TermGroup>,
    pub labels: Vec<String>,
}

pub struct SearchCandidate {
    pub row: FavoriteRow,
    pub content: String,
}

pub fn normalize_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.to_lowercase().chars() {
        if matches!(c, '-' | '_' | '.' | '／' | '/') {
            out.push(' ');
        } else {
            out.push(c);
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_han(c: char) -> bool {
    matches!(c as u32, 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF)
}

fn is_separator(c: char) -> bool {
    c.is_whitespace()
        || matches!(
            c,
            '、' | '，'
                | ','
                | '。'
                | '.'
                | '；'
                | ';'
                | '：'
                | ':'
                | '／'
                | '/'
                | '\\'
                | '（'
                | '('
                | '）'
                | ')'
                | '【'
                | '['
                | '】'
                | ']'
                | '《'
                | '<'
                | '》'
                | '>'
                | '「'
                | '」'
                | '『'
                | '』'
                | '"'
                | '\''
                | '“'
                | '”'
                | '|'
                | '｜'
                | '！'
                | '!'
                | '？'
                | '?'
                | '＝'
                | '='
                | '＋'
                | '+'
                | '＃'
                | '#'
                | '-'
                | '—'
                | '_'
                | '~'
                | '～'
        )
}

fn clean_query(raw: &str) -> String {
    let mut text = raw.replace(".net", " dotnet ").to_lowercase();
    for phrase in [
        "我想找一些",
        "帮我找一些",
        "我想找",
        "帮我找找",
        "帮我找",
        "给我找",
        "找找",
        "想找",
        "有没有",
        "搜索一下",
        "找一些",
        "搜索",
        "查找",
        "推荐一下",
        "推荐",
        "哪些",
        "什么",
        "一下",
        "关于",
        "好用的",
        "好用的",
        "好用的",
    ] {
        text = text.replace(phrase, " ");
    }
    text
}

fn valid_ascii(token: &str) -> bool {
    token.chars().count() >= 2
        && !matches!(
            token,
            "http" | "https" | "www" | "com" | "org" | "net" | "the" | "and" | "for"
        )
}

fn push_token(full: &mut Vec<String>, raw: &str) {
    let token = raw
        .trim_matches(|c: char| c.is_whitespace() || c == '.' || c == '/')
        .to_lowercase();
    if token.is_empty() || token.chars().count() > 40 {
        return;
    }
    let non_ascii: Vec<char> = token.chars().filter(|c| !c.is_ascii()).collect();
    if non_ascii.is_empty() {
        if valid_ascii(&token) && !full.contains(&token) {
            full.push(token);
        }
    } else {
        if token.chars().count() >= 1 && !full.contains(&token) {
            full.push(token);
        }
    }
}

fn tokenize(raw: &str) -> Vec<String> {
    let cleaned = clean_query(raw);
    let mut out = Vec::new();
    for piece in cleaned.split(is_separator).filter(|s| !s.trim().is_empty()) {
        let mut current = String::new();
        let mut ascii_mode: Option<bool> = None;
        for c in piece.chars() {
            let ascii = c.is_ascii();
            if ascii_mode.map(|prev| prev != ascii).unwrap_or(false) {
                push_token(&mut out, &current);
                current.clear();
            }
            ascii_mode = Some(ascii);
            current.push(c);
        }
        push_token(&mut out, &current);
    }
    out
}

fn bigrams(token: &str) -> Vec<String> {
    let chars: Vec<char> = token.chars().collect();
    if chars.len() < 4 || !chars.iter().all(|c| is_han(*c)) {
        return Vec::new();
    }
    let noisy = [
        '我', '想', '找', '的', '些', '要', '有', '什', '么', '哪', '个', '请', '给',
    ];
    let mut out = Vec::new();
    for pair in chars.windows(2) {
        if !pair.iter().any(|c| noisy.contains(c)) {
            let word: String = pair.iter().collect();
            if !out.contains(&word) {
                out.push(word);
            }
        }
    }
    out
}

fn is_ascii_alias(alias: &str) -> bool {
    alias.is_ascii()
}

fn expand_group(token: &str) -> TermGroup {
    let mut alternatives = vec![normalize_text(token)];
    for group in SYNONYM_GROUPS {
        let matched = group.iter().any(|alias| {
            let alias = alias.to_lowercase();
            if is_ascii_alias(alias.as_str()) {
                token.eq_ignore_ascii_case(&alias)
            } else {
                token.contains(alias.as_str())
            }
        });
        if matched {
            for alias in group.iter() {
                let normalized = normalize_text(alias);
                if normalized.chars().count() >= 2 && !alternatives.contains(&normalized) {
                    alternatives.push(normalized);
                }
            }
        }
    }
    alternatives.truncate(14);
    TermGroup {
        alternatives,
        weight: 1.0,
    }
}

pub fn build_plan(keyword: &str, keywords: &[String], max_groups: usize) -> QueryPlan {
    let mut tokens = tokenize(keyword);
    for item in keywords.iter().take(16) {
        for token in tokenize(item) {
            if !tokens.contains(&token) {
                tokens.push(token);
            }
        }
    }
    let labels = tokens.clone();
    let mut full_groups: Vec<TermGroup> = Vec::new();
    let mut partial_groups: Vec<TermGroup> = Vec::new();
    for token in tokens {
        full_groups.push(expand_group(&token));
        for bigram in bigrams(&token) {
            let mut group = expand_group(&bigram);
            group.weight = 0.55;
            partial_groups.push(group);
        }
    }
    full_groups.extend(partial_groups);
    full_groups.truncate(max_groups);
    QueryPlan {
        groups: full_groups,
        labels,
    }
}

fn field_match_score(haystack: &str, needle: &str, weight: f32) -> f32 {
    if needle.is_empty() || !haystack.contains(needle) {
        0.0
    } else {
        weight
    }
}

fn best_alternative_score(alt: &str, fields: &[(&str, f32)]) -> f32 {
    fields
        .iter()
        .map(|(text, weight)| field_match_score(text, alt, *weight))
        .sum()
}

pub fn score_candidate(candidate: &SearchCandidate, plan: &QueryPlan) -> Option<(usize, f32)> {
    let row = &candidate.row;
    let title = normalize_text(&row.title);
    let subtitle = normalize_text(row.subtitle.as_deref().unwrap_or(""));
    let tags = normalize_text(&row.tags.join(" "));
    let url = normalize_text(&row.url);
    let description = normalize_text(row.description.as_deref().unwrap_or(""));
    let content = normalize_text(&candidate.content);
    let fields = [
        (title.as_str(), 6.0),
        (subtitle.as_str(), 3.5),
        (tags.as_str(), 4.0),
        (url.as_str(), 3.0),
        (description.as_str(), 2.0),
        (content.as_str(), 1.2),
    ];
    let mut matched_groups = 0usize;
    let mut weighted = 0.0;
    for group in &plan.groups {
        let best = group
            .alternatives
            .iter()
            .map(|alt| best_alternative_score(alt, &fields))
            .fold(0.0, f32::max);
        if best > 0.0 {
            matched_groups += 1;
            weighted += best * group.weight;
        }
    }
    if matched_groups == 0 {
        None
    } else {
        Some((matched_groups, weighted))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(id: i64, title: &str, url: &str, tags: &[&str]) -> SearchCandidate {
        SearchCandidate {
            row: FavoriteRow {
                id,
                source: "github".into(),
                external_id: id.to_string(),
                url: url.into(),
                title: title.into(),
                subtitle: None,
                description: None,
                status: "ok".into(),
                checked_at: None,
                ai_locked: false,
                ai_model: None,
                created_at: "now".into(),
                updated_at: "now".into(),
                favorited_at: None,
                is_starred: false,
                tags: tags.iter().map(|s| s.to_string()).collect(),
            },
            content: String::new(),
        }
    }

    #[test]
    fn chinese_query_expands_to_english_and_japanese_aliases() {
        let plan = build_plan("网页爬虫框架", &[], 12);
        let flat: Vec<&str> = plan
            .groups
            .iter()
            .flat_map(|g| g.alternatives.iter().map(String::as_str))
            .collect();
        assert!(
            flat.contains(&"crawler") || flat.contains(&"scraping"),
            "{flat:?}"
        );
        assert!(flat.contains(&"スクレイピング"), "{flat:?}");
        assert!(flat.contains(&"framework"), "{flat:?}");
    }

    #[test]
    fn chinese_finds_english_url_and_japanese_title_without_api() {
        let en = candidate(
            1,
            "awesome-scrapy",
            "https://github.com/owner/web-scraping-kit",
            &["工具"],
        );
        let ja = candidate(2, "スクレイピング入門", "https://example.jp/a", &[]);
        let unrelated = candidate(3, "笔记软件", "https://example.com/notes", &[]);
        let plan = build_plan("爬虫", &[], 12);
        assert!(score_candidate(&en, &plan).is_some());
        assert!(score_candidate(&ja, &plan).is_some());
        assert!(score_candidate(&unrelated, &plan).is_none());
    }

    #[test]
    fn multi_group_and_category_matches_rank_higher() {
        let plan = build_plan("rust 爬虫", &[], 12);
        let both = candidate(1, "Rust crawler", "https://example.com", &[]);
        let tag_only = candidate(2, "other", "https://example.com", &["爬虫"]);
        let a = score_candidate(&both, &plan).unwrap();
        let b = score_candidate(&tag_only, &plan).unwrap();
        assert!(a.0 > b.0 || (a.0 == b.0 && a.1 > b.1));
    }

    #[test]
    fn natural_filler_and_script_transitions_are_cleaned() {
        let plan = build_plan("帮我找一些 Rust爬虫工具", &[], 12);
        assert!(plan.labels.contains(&"rust".to_string()));
        assert!(plan.labels.contains(&"爬虫工具".to_string()));
    }

    #[test]
    fn single_cjk_char_is_kept_but_single_ascii_noise_is_skipped() {
        assert_eq!(build_plan("猫", &[], 8).labels, vec!["猫"]);
        assert!(build_plan("a", &[], 8).groups.is_empty());
    }
}
