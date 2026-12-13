use std::time::Instant;

use crate::{
    Screen,
    model::{Classifier, Model, ModelError, Ranking},
};

use Screen::{Detail, Home, Settings};

type Case = (&'static str, Option<Screen>);

const CALIBRATION: &[Case] = &[
    ("홈으로 전환해 줘", Some(Home)),
    ("맨 처음 페이지로 가자", Some(Home)),
    ("쓰던 초안을 수정하고 싶어", Some(Home)),
    ("글을 쓸 수 있는 화면으로 갈래", Some(Home)),
    ("상세 메뉴로 가 줘", Some(Detail)),
    ("어떤 내용을 써 두었는지 보여 줘", Some(Detail)),
    ("초안을 읽기 전용으로 확인할래", Some(Detail)),
    ("본문이 어떻게 보이는지 확인해 줘", Some(Detail)),
    ("환경 설정 메뉴에 들어가 줘", Some(Settings)),
    ("설정 페이지로 바꿔 줘", Some(Settings)),
    ("인터페이스 언어를 확인할래", Some(Settings)),
    ("테마 옵션을 보고 싶어", Some(Settings)),
    ("이거 보여 줘", None),
    ("다른 데로 가자", None),
    ("내일 일정 알려 줘", None),
    ("홈이나 설정 아무 데나 열어 줘", None),
    ("홈이랑 상세를 둘 다 열어 줘", None),
    ("아무 화면이나 열어 줘", None),
    ("이 글을 영어로 번역해 줘", None),
    ("창 닫아 줘", None),
    ("설정이나 상세 중에 아무거나", None),
    ("여기 그대로 있고 싶어", None),
];

const EVALUATION: &[Case] = &[
    ("홈 메뉴를 보여 줘", Some(Home)),
    ("앱의 시작 화면으로 돌아가고 싶어", Some(Home)),
    ("문장을 더 적을 수 있는 곳으로 가 줘", Some(Home)),
    ("아까 쓰던 글을 마저 고칠래", Some(Home)),
    ("상세 화면 켜 줘", Some(Detail)),
    ("작성한 초안 미리보기로 보내 줘", Some(Detail)),
    ("지금 적힌 본문을 읽고 싶어", Some(Detail)),
    ("내가 쓴 글을 검토할 수 있는 화면 열어 줘", Some(Detail)),
    ("설정 탭으로 이동하고 싶어", Some(Settings)),
    ("앱 옵션이 모인 화면을 띄워 줘", Some(Settings)),
    ("한국어로 표시되는지 확인할래", Some(Settings)),
    ("다크 모드 옵션이 어디 있는지 보여 줘", Some(Settings)),
    ("거기로 옮겨 줘", None),
    ("홈하고 설정을 한꺼번에 보여 줘", None),
    ("상세 아니면 설정으로 가 줘", None),
    ("혹시 홈이나 상세 중 하나를 열 수 있어?", None),
    ("안녕하세요", None),
    ("파일을 저장해 줘", None),
    ("브라우저를 실행해 줘", None),
    ("화면을 바꾸고 싶어", None),
    ("이전 작업을 되돌려 줘", None),
    ("1번이랑 2번 중 아무거나", None),
];

const SMOKE_CASES: &[Case] = &[
    ("홈", Some(Home)),
    ("상세", Some(Detail)),
    ("설정", Some(Settings)),
    ("홈!", Some(Home)),
    ("상세.", Some(Detail)),
    ("설정!", Some(Settings)),
    ("홈 화면", Some(Home)),
    ("홈화면", Some(Home)),
    ("상세 화면", Some(Detail)),
    ("상세화면", Some(Detail)),
    ("설정 화면", Some(Settings)),
    ("설정화면", Some(Settings)),
    ("홈으로 돌아가 줘", Some(Home)),
    ("세부 내용을 보고 싶어", Some(Detail)),
    ("앱 설정을 열어 줘", Some(Settings)),
    ("어디든 가 줘", None),
];

#[derive(Default)]
struct Counts {
    correct: usize,
    wrong: usize,
    held: usize,
    declined: usize,
}

fn count(cases: &[Case], ranks: &[Ranking], score: f32, margin: f32) -> Counts {
    let mut counts = Counts::default();
    for ((_, expected), rank) in cases.iter().zip(ranks) {
        match (expected, rank.destination(score, margin)) {
            (Some(expected), Some(actual)) if *expected == actual => counts.correct += 1,
            (_, Some(_)) => counts.wrong += 1,
            (Some(_), None) => counts.held += 1,
            (None, None) => counts.declined += 1,
        }
    }
    counts
}

fn calibrate(ranks: &[Ranking]) -> (f32, f32) {
    let mut thresholds = (1.0, 1.0);
    let mut best = (usize::MAX, 0);
    for score in (0..=95).rev().map(|n| n as f32 / 100.0) {
        for margin in (1..=20).rev().map(|n| n as f32 / 100.0) {
            let counts = count(CALIBRATION, ranks, score, margin);
            let quality = (counts.wrong, counts.held);
            if quality < best {
                best = quality;
                thresholds = (score, margin);
            }
        }
    }
    thresholds
}

pub(crate) fn run(model: Model) -> Result<(), ModelError> {
    let start = Instant::now();
    let mut classifier = Classifier::load(model)?;
    let first = classifier.rank(CALIBRATION[0].0)?;
    let first_ms = start.elapsed().as_secs_f64() * 1000.0;

    let start = Instant::now();
    let mut rank_cases = |cases: &[Case]| {
        cases
            .iter()
            .map(|(text, _)| classifier.rank(text))
            .collect::<Result<Vec<_>, _>>()
    };
    let calibration = rank_cases(&CALIBRATION[1..])?;
    let evaluation = rank_cases(EVALUATION)?;
    let warm_ms =
        start.elapsed().as_secs_f64() * 1000.0 / (calibration.len() + evaluation.len()) as f64;
    let calibration = [vec![first], calibration].concat();
    let app_model = model.name() == Model::DEFAULT.name();
    let (score, margin) = if app_model {
        (Model::MIN_SCORE, Model::MIN_MARGIN)
    } else {
        calibrate(&calibration)
    };
    println!(
        "{} | first {first_ms:.1} ms | warm mean {warm_ms:.1} ms",
        model.name()
    );
    println!("score threshold {score:.2}, margin threshold {margin:.2}");

    for (label, cases, ranks) in [
        ("calibration", CALIBRATION, &calibration),
        ("evaluation", EVALUATION, &evaluation),
    ] {
        let counts = count(cases, ranks, score, margin);
        println!(
            "{label} | correct navigation {} | wrong navigation {} | held targets {} | held ambiguous {} | accuracy {}/{}",
            counts.correct,
            counts.wrong,
            counts.held,
            counts.declined,
            counts.correct + counts.declined,
            cases.len()
        );
        for ((text, expected), rank) in cases.iter().zip(ranks) {
            println!(
                "{text}\t{expected:?}\t{:?}\t{:.3}\t{:.3}\t{:?}",
                rank.screen,
                rank.score,
                rank.margin,
                rank.destination(score, margin)
            );
        }
    }
    if app_model {
        for &(text, expected) in SMOKE_CASES {
            let rank = classifier.rank(text)?;
            let actual = rank.destination(score, margin);
            println!(
                "app example: {text}\t{expected:?}\t{actual:?}\t{:.5}\t{:.5}",
                rank.score, rank.margin
            );
            if actual != expected {
                return Err(format!("앱 확인 문장의 결과가 다릅니다. {text}").into());
            }
        }
    }
    Ok(())
}
