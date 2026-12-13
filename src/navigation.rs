use crate::Screen;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Route {
    Destination(Screen),
    Hold,
    Infer,
}

const LABELS: &[&str] = &["화면", "페이지", "메뉴", "탭", "창"];
const OPENERS: &[&str] = &[
    "부탁인데",
    "가능하면",
    "이번에는",
    "일단",
    "제발",
    "지금",
    "바로",
];
const MODIFIERS: &[&str] = &["한번", "다시", "바로", "먼저", "좀"];
const POLITE_ENDINGS: &[&str] = &[
    "주실래요",
    "주세요",
    "줄래요",
    "볼래요",
    "줄래",
    "볼래",
    "줘요",
    "세요",
    "줘",
    "봐",
];
const ACTIONS: &[&str] = &[
    "보고싶어요",
    "보고싶어",
    "가고싶어요",
    "가고싶어",
    "이동하고싶어요",
    "이동하고싶어",
    "이동합니다",
    "이동하다",
    "이동해",
    "이동",
    "돌아가고싶어",
    "돌아갈래",
    "돌아가자",
    "돌아가",
    "전환해",
    "전환",
    "돌려",
    "들어갈게",
    "들어가",
    "넘어가",
    "보내",
    "갈게요",
    "갈래요",
    "갈래",
    "갈게",
    "가자",
    "가",
    "열어",
    "열기",
    "열자",
    "열",
    "띄워",
    "켜",
    "바꿔",
    "옮겨",
    "보여",
    "펼쳐",
    "볼래",
    "보자",
];
const NEGATIVE_ENDINGS: &[&str] = &[
    "지마",
    "지마세요",
    "지말아줘",
    "지말아주세요",
    "지맙시다",
    "지말자",
    "지않아도돼",
    "지않아도됩니다",
    "지않을래",
    "지않겠습니다",
    "지않았으면좋겠어",
    "고싶지않아",
    "안가도돼",
    "하면안돼",
    "열면안돼",
    "필요없어",
    "필요없어요",
    "필요는없어",
    "필요없습니다",
    "그대로있어",
    "그대로있어줘",
    "그대로두자",
    "그대로둬",
    "그대로둘래",
    "그대로유지해줘",
    "그대로유지해주세요",
    "취소해줘",
    "취소해주세요",
    "취소할게",
    "취소합니다",
];
const ALTERNATIVES: &[&str] = &[
    "아니면",
    "또는",
    "혹은",
    "이랑",
    "이나",
    "하고",
    "랑",
    "나",
    "와",
    "과",
    "및",
    ",",
    "/",
];

pub(crate) fn explicit_route(text: &str) -> Route {
    let compact: String = text
        .chars()
        .filter(|c| {
            !c.is_whitespace() && !matches!(c, '"' | '\'' | '“' | '”' | '‘' | '’' | '「' | '」')
        })
        .collect();
    let command = compact.trim_end_matches(['.', '!', '?', '…', '。', '！', '？']);
    let command = strip_prefix(command, OPENERS).trim_start_matches(',');
    if command.is_empty()
        || NEGATIVE_ENDINGS
            .iter()
            .any(|ending| command.ends_with(ending))
    {
        return Route::Hold;
    }
    if let Some(screen) = direct_destination(command) {
        return Route::Destination(screen);
    }

    // A source or a contrast leaves only the destination after the connector.
    for connector in ["에서", "말고", "대신", "이아니라", "가아니라"] {
        if let Some((first, remaining)) = command.split_once(connector)
            && target_name(first, false).is_some()
        {
            let remaining = remaining.trim_start_matches(',');
            if let Some(screen) = direct_destination(remaining) {
                return Route::Destination(screen);
            }
            if has_alternatives(remaining) {
                return Route::Hold;
            }
        }
    }

    if has_alternatives(command)
        || ["라는문장", "라는말", "하라는부분"]
            .iter()
            .any(|phrase| command.contains(phrase))
    {
        Route::Hold
    } else {
        Route::Infer
    }
}

fn direct_destination(command: &str) -> Option<Screen> {
    target_name(command, false).or_else(|| {
        [strip_suffix(command, POLITE_ENDINGS), command]
            .into_iter()
            .find_map(|command| {
                ACTIONS.iter().find_map(|action| {
                    let target = command.strip_suffix(action)?;
                    target_name(strip_suffix(target, MODIFIERS), true)
                })
            })
    })
}

fn has_alternatives(command: &str) -> bool {
    ALTERNATIVES.iter().any(|connector| {
        let Some((first, rest)) = command.split_once(connector) else {
            return false;
        };
        let Some(first) = target_name(first, true) else {
            return false;
        };
        rest.char_indices()
            .skip(1)
            .map(|(index, _)| &rest[..index])
            .chain([rest])
            .filter_map(|name| target_name(name, false))
            .any(|second| first != second)
    })
}

fn target_name(text: &str, with_action: bool) -> Option<Screen> {
    let target = strip_suffix(text, &["으로", "로"]);
    let directed = target != text;
    let target = if with_action {
        strip_suffix(target, &["을", "를", "은", "는", "이", "가", "만"])
    } else {
        target
    };
    let target = strip_suffix(target, &["쪽"]);
    let name = strip_suffix(target, LABELS);
    let in_command = with_action || directed || name != target;
    if let Some(screen) = Screen::ALL
        .into_iter()
        .find(|screen| screen.title() == name)
    {
        return Some(screen);
    }
    match name {
        "메인" | "편집기" | "초안작성" => return Some(Screen::Home),
        "미리보기" | "초안미리보기" | "본문미리보기" => {
            return Some(Screen::Detail);
        }
        "환경설정" | "앱설정" | "세팅" | "셋팅" | "앱옵션" => {
            return Some(Screen::Settings);
        }
        "첫" | "처음" | "시작" | "입력" | "편집" if in_command => {
            return Some(Screen::Home);
        }
        "세부" | "읽기" | "작성결과" if in_command => return Some(Screen::Detail),
        "옵션" | "표시옵션" if in_command => return Some(Screen::Settings),
        _ => {}
    }

    let keys = hangul_keys(name)?;
    // A short directional command can use a syllable with the same vowel and coda.
    let short_direction = with_action && directed && name == target && name.chars().count() == 1;
    let mut candidates = Screen::ALL.into_iter().filter(|screen| {
        let title = screen.title();
        let title_keys = hangul_keys(title).unwrap();
        let same_rhyme = matches!((&keys[..], &title_keys[..]),
            ([_, vowel, final_key], [_, title_vowel, title_final])
                if vowel == title_vowel && final_key == title_final);
        within_one_edit(&keys, &title_keys)
            || (in_command && name.chars().eq(title.chars().rev()))
            || (short_direction && title.chars().count() == 1 && same_rhyme)
    });
    let best = candidates.next()?;
    candidates.next().is_none().then_some(best)
}

fn strip_prefix<'a>(text: &'a str, prefixes: &[&str]) -> &'a str {
    prefixes
        .iter()
        .find_map(|prefix| text.strip_prefix(prefix))
        .unwrap_or(text)
}

fn strip_suffix<'a>(text: &'a str, suffixes: &[&str]) -> &'a str {
    suffixes
        .iter()
        .find_map(|suffix| text.strip_suffix(suffix))
        .unwrap_or(text)
}

// Map precomposed syllables, conjoining jamo and compatibility jamo onto the same keys.
fn hangul_keys(text: &str) -> Option<Vec<char>> {
    const INITIAL: [char; 19] = [
        'ㄱ', 'ㄲ', 'ㄴ', 'ㄷ', 'ㄸ', 'ㄹ', 'ㅁ', 'ㅂ', 'ㅃ', 'ㅅ', 'ㅆ', 'ㅇ', 'ㅈ', 'ㅉ', 'ㅊ',
        'ㅋ', 'ㅌ', 'ㅍ', 'ㅎ',
    ];
    const FINAL: [char; 28] = [
        ' ', 'ㄱ', 'ㄲ', 'ㄳ', 'ㄴ', 'ㄵ', 'ㄶ', 'ㄷ', 'ㄹ', 'ㄺ', 'ㄻ', 'ㄼ', 'ㄽ', 'ㄾ', 'ㄿ',
        'ㅀ', 'ㅁ', 'ㅂ', 'ㅄ', 'ㅅ', 'ㅆ', 'ㅇ', 'ㅈ', 'ㅊ', 'ㅋ', 'ㅌ', 'ㅍ', 'ㅎ',
    ];
    let mut jamo = Vec::new();
    for character in text.chars() {
        let code = character as usize;
        match code {
            0xac00..=0xd7a3 => {
                let syllable = code - 0xac00;
                let final_index = syllable % 28;
                jamo.push(INITIAL[syllable / (21 * 28)]);
                jamo.push(char::from_u32(0x314f + (syllable / 28 % 21) as u32).unwrap());
                if final_index != 0 {
                    jamo.push(FINAL[final_index]);
                }
            }
            0x1100..=0x1112 => jamo.push(INITIAL[code - 0x1100]),
            0x1161..=0x1175 => jamo.push(char::from_u32(0x314f + (code - 0x1161) as u32).unwrap()),
            0x11a8..=0x11c2 => jamo.push(FINAL[code - 0x11a7]),
            0x3131..=0x3163 => jamo.push(character),
            _ => return None,
        }
    }
    let mut keys = Vec::with_capacity(jamo.len());
    for character in jamo {
        let pair = match character {
            'ㄳ' => ['ㄱ', 'ㅅ'],
            'ㄵ' => ['ㄴ', 'ㅈ'],
            'ㄶ' => ['ㄴ', 'ㅎ'],
            'ㄺ' => ['ㄹ', 'ㄱ'],
            'ㄻ' => ['ㄹ', 'ㅁ'],
            'ㄼ' => ['ㄹ', 'ㅂ'],
            'ㄽ' => ['ㄹ', 'ㅅ'],
            'ㄾ' => ['ㄹ', 'ㅌ'],
            'ㄿ' => ['ㄹ', 'ㅍ'],
            'ㅀ' => ['ㄹ', 'ㅎ'],
            'ㅄ' => ['ㅂ', 'ㅅ'],
            'ㅘ' => ['ㅗ', 'ㅏ'],
            'ㅙ' => ['ㅗ', 'ㅐ'],
            'ㅚ' => ['ㅗ', 'ㅣ'],
            'ㅝ' => ['ㅜ', 'ㅓ'],
            'ㅞ' => ['ㅜ', 'ㅔ'],
            'ㅟ' => ['ㅜ', 'ㅣ'],
            'ㅢ' => ['ㅡ', 'ㅣ'],
            _ => {
                keys.push(character);
                continue;
            }
        };
        keys.extend(pair);
    }
    Some(keys)
}

fn within_one_edit(a: &[char], b: &[char]) -> bool {
    let (shorter, longer) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    if longer.len() - shorter.len() > 1 {
        return false;
    }
    let common = shorter
        .iter()
        .zip(longer)
        .take_while(|(a, b)| a == b)
        .count();
    let shorter = &shorter[common..];
    let longer = &longer[common..];
    match (shorter, longer) {
        ([], []) => true,
        (_, [_, rest @ ..]) if shorter.len() < longer.len() => shorter == rest,
        ([a, rest_a @ ..], [b, rest_b @ ..]) => {
            (rest_a == rest_b && adjacent_keys(*a, *b))
                || matches!((rest_a, rest_b), ([next_a, tail_a @ ..], [next_b, tail_b @ ..])
                    if a == next_b && b == next_a && tail_a == tail_b)
        }
        _ => false,
    }
}

fn adjacent_keys(a: char, b: char) -> bool {
    const ROWS: [&[&str]; 3] = [
        &[
            "ㅂㅃ", "ㅈㅉ", "ㄷㄸ", "ㄱㄲ", "ㅅㅆ", "ㅛ", "ㅕ", "ㅑ", "ㅐㅒ", "ㅔㅖ",
        ],
        &["ㅁ", "ㄴ", "ㅇ", "ㄹ", "ㅎ", "ㅗ", "ㅓ", "ㅏ", "ㅣ"],
        &["ㅋ", "ㅌ", "ㅊ", "ㅍ", "ㅠ", "ㅜ", "ㅡ"],
    ];
    let position = |key| {
        ROWS.iter().enumerate().find_map(|(row, keys)| {
            keys.iter()
                .position(|chars| chars.contains(key))
                .map(|column| (row, column))
        })
    };
    matches!((position(a), position(b)), (Some((row_a, col_a)), Some((row_b, col_b)))
        if row_a.abs_diff(row_b) + col_a.abs_diff(col_b) <= 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_allows_one_key_edit() {
        let keys = |text| hangul_keys(text).unwrap();
        for text in ["상새", "상ㅅ", "상세ㅔ", "상ㅔㅅ", "상세"] {
            assert!(within_one_edit(&keys(text), &keys("상세")), "{text}");
        }
        for text in ["상상", "상태", "상"] {
            assert!(!within_one_edit(&keys(text), &keys("상세")), "{text}");
        }
    }
}
