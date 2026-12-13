use std::{env, fs, io, path::PathBuf};

use fastembed::{
    Embedding, InitOptionsUserDefined, Pooling, TextEmbedding, TokenizerFiles,
    UserDefinedEmbeddingModel,
};

use crate::{
    Screen,
    navigation::{Route, explicit_route},
};

pub(crate) type ModelError = Box<dyn std::error::Error + Send + Sync>;

#[derive(Clone, Copy)]
pub(crate) enum Model {
    E5,
    MiniLm,
}

impl Model {
    pub(crate) const DEFAULT: Self = Self::E5;
    pub(crate) const MIN_SCORE: f32 = 0.93;
    pub(crate) const MIN_MARGIN: f32 = 0.02;

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::E5 => "e5",
            Self::MiniLm => "minilm",
        }
    }

    fn encode(self, text: &str) -> String {
        match self {
            Self::E5 => format!("query: {text}"),
            Self::MiniLm => text.into(),
        }
    }
}

const EXAMPLES: [(Option<Screen>, &[&str]); 4] = [
    (
        Some(Screen::Home),
        &[
            "홈 화면으로 이동",
            "홈으로 돌아가 줘",
            "처음 화면을 열어 줘",
            "초안을 새로 쓰는 곳으로 보내 줘",
            "작성하던 글을 계속 편집하고 싶어",
            "첫 페이지부터 다시 시작하자",
            "작업 시작 화면으로 돌려줘",
            "메인 화면에 들어갈게",
            "입력 칸을 다시 열자",
            "편집기로 돌아갈 수 있어?",
            "새 문단을 쓰려면 어디서 해?",
            "작성 모드를 보여 줘",
            "글 입력하는 탭으로 가자",
            "초안에 내용을 추가하고 싶어",
            "문서 입력 화면을 불러줘",
        ],
    ),
    (
        Some(Screen::Detail),
        &[
            "상세 화면으로 이동",
            "세부 내용을 보고 싶어",
            "지금까지 쓴 글을 미리 확인할래",
            "작성한 초안을 읽기 화면에서 보여 줘",
            "본문 미리보기를 열어",
            "상세 페이지를 펼쳐 줘",
            "세부 화면이 보고 싶습니다",
            "작성한 결과를 펼쳐서 볼래",
            "저장 전 읽기 화면 좀 띄워 줘",
            "작성한 글의 미리보기가 필요해",
            "출력 화면에서 원고를 읽자",
            "지금 저장된 초안을 열람할게",
            "내가 써 둔 내용 전체를 확인할래",
            "작성 결과 탭에 들어가 줘",
            "텍스트가 어떻게 나왔는지 보자",
        ],
    ),
    (
        Some(Screen::Settings),
        &[
            "설정 화면으로 이동",
            "앱 설정을 열어 줘",
            "환경설정 창을 보고 싶어",
            "표시 언어와 화면 모드를 확인할래",
            "앱의 옵션을 보여 줘",
            "환경설정 쪽으로 넘어가 줘",
            "환경 설정 메뉴를 보고 싶어",
            "환경값을 보는 곳을 열어 줘",
            "화면 테마를 확인할 수 있을까?",
            "앱 언어 옵션 쪽으로 가자",
            "밝기 모드를 선택하는 화면이 어디야?",
            "외관 옵션 페이지를 띄워 주세요",
            "화면 스타일 항목을 보여 줘",
            "표시 옵션을 조정하는 메뉴로",
            "앱 환경을 바꾸는 곳에 들어가 볼래",
        ],
    ),
    (
        None,
        &[
            "기상 예보를 읽어 줘",
            "오늘 미세먼지 어때?",
            "앱을 지금 끝내 줘",
            "음악을 멈춰 줘",
            "문서 내용을 요약해 주세요",
            "메일에 초안을 첨부해 줘",
            "화면을 작게 만들어 줘",
            "캡처해서 클립보드에 넣어 줘",
            "텍스트를 지워 줘",
            "배경색을 자동으로 바꿔 줘",
            "화면 바꿀 필요 없어",
            "홈은 열지 마",
            "상세 화면으로 안 가도 돼",
            "설정은 건드리지 맙시다",
            "메인이나 환경설정을 열어 볼래",
            "상세에서 홈까지 동시에 보여 줘",
            "어디든 화면 하나 좀 띄워",
            "저 메뉴를 열어 줘",
            "화면이 몇 개예요?",
            "홈 버튼이 왜 사라졌어?",
            "설정하는 법을 알려 줘",
            "상세라는 단어의 뜻이 뭐야?",
            "열어 달라고 말한 적 없는데",
            "지금 보고 있는 곳에 있을래",
        ],
    ),
];

pub(crate) struct Classifier {
    model: Model,
    encoder: TextEmbedding,
    examples: Vec<(Option<Screen>, Vec<Embedding>)>,
}

pub(crate) fn match_command(
    text: &str,
    classifier: &mut Option<Classifier>,
) -> Result<Option<Screen>, ModelError> {
    match explicit_route(text) {
        Route::Destination(screen) => return Ok(Some(screen)),
        Route::Hold => return Ok(None),
        Route::Infer => {}
    }
    let classifier = match classifier {
        Some(loaded) => loaded,
        None => classifier.insert(Classifier::load(Model::DEFAULT)?),
    };
    let ranking = classifier.rank(text.trim())?;
    Ok(ranking.destination(Model::MIN_SCORE, Model::MIN_MARGIN))
}

impl Classifier {
    pub(crate) fn load(model: Model) -> Result<Self, ModelError> {
        let root = env::var_os("MAC_INPUT_SCENES_MODELS")
            .map(PathBuf::from)
            .or_else(|| {
                env::home_dir()
                    .map(|home| home.join("Library/Application Support/Mac Input Scenes/models"))
            })
            .ok_or_else(|| io::Error::other("모델 저장 경로를 확인할 수 없습니다."))?;
        let directory = root.join(model.name());
        let read = |name: &str| {
            let path = directory.join(name);
            fs::read(&path).map_err(|error| {
                io::Error::new(error.kind(), format!("{}: {error}", path.display()))
            })
        };
        let tokenizer = TokenizerFiles {
            tokenizer_file: read("tokenizer.json")?,
            config_file: read("config.json")?,
            special_tokens_map_file: read("special_tokens_map.json")?,
            tokenizer_config_file: read("tokenizer_config.json")?,
        };
        let model_files = UserDefinedEmbeddingModel::new(read("model.onnx")?, tokenizer)
            .with_pooling(Pooling::Mean);
        let options = InitOptionsUserDefined::new()
            .with_max_length(128)
            .with_intra_threads(2);
        let mut encoder = TextEmbedding::try_new_from_user_defined(model_files, options)?;
        let mut examples = Vec::with_capacity(EXAMPLES.len());
        for (screen, texts) in EXAMPLES {
            let names = screen.into_iter().flat_map(|screen| {
                let title = screen.title();
                [
                    model.encode(title),
                    model.encode(&format!("{title} 화면")),
                    model.encode(&format!("{title}화면")),
                ]
            });
            let inputs = names.chain(texts.iter().map(|text| model.encode(text)));
            let mut embeddings =
                Vec::with_capacity(texts.len() + 3 * usize::from(screen.is_some()));
            // Use the same single-text inference as a submitted command.
            for input in inputs {
                embeddings.extend(encoder.embed([input], None)?);
            }
            examples.push((screen, embeddings));
        }
        Ok(Self {
            model,
            encoder,
            examples,
        })
    }

    pub(crate) fn rank(&mut self, text: &str) -> Result<Ranking, ModelError> {
        let query = self.encoder.embed([self.model.encode(text)], None)?;
        let mut scores: Vec<_> = self
            .examples
            .iter()
            .map(|(screen, examples)| (*screen, reference_score(&query[0], examples)))
            .collect();
        scores.sort_by(|a, b| b.1.total_cmp(&a.1));
        Ok(Ranking {
            screen: scores[0].0,
            score: scores[0].1,
            margin: scores[0].1 - scores[1].1,
        })
    }
}

fn reference_score(query: &[f32], examples: &[Embedding]) -> f32 {
    // fastembed normalizes the vectors, so their dot product is cosine similarity.
    let mut strongest = f32::NEG_INFINITY;
    let mut second = f32::NEG_INFINITY;
    for example in examples {
        let similarity = query.iter().zip(example).map(|(a, b)| a * b).sum::<f32>();
        if similarity > strongest {
            second = strongest;
            strongest = similarity;
        } else if similarity > second {
            second = similarity;
        }
    }
    0.75 * strongest + 0.25 * second
}

#[derive(Clone, Copy)]
pub(crate) struct Ranking {
    pub(crate) screen: Option<Screen>,
    pub(crate) score: f32,
    pub(crate) margin: f32,
}

impl Ranking {
    pub(crate) fn destination(self, min_score: f32, min_margin: f32) -> Option<Screen> {
        if self.score.is_finite()
            && self.margin.is_finite()
            && self.score >= min_score
            && self.margin >= min_margin
        {
            self.screen
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weighs_the_two_closest_references() {
        let examples = [vec![0.0, 1.0], vec![1.0, 0.0], vec![0.8, 0.6]];
        assert!((reference_score(&[1.0, 0.0], &examples) - 0.95).abs() < 1e-6);
    }

    #[test]
    fn holds_low_scores_and_competing_destinations() {
        let ranking = Ranking {
            screen: Some(Screen::Detail),
            score: 0.85,
            margin: 0.02,
        };
        assert_eq!(ranking.destination(0.82, 0.01), Some(Screen::Detail));
        assert_eq!(ranking.destination(0.86, 0.01), None);
        assert_eq!(ranking.destination(0.82, 0.03), None);
        assert_eq!(
            Ranking {
                screen: None,
                ..ranking
            }
            .destination(0.82, 0.01),
            None
        );
        assert_eq!(
            Ranking {
                margin: f32::NAN,
                ..ranking
            }
            .destination(0.82, 0.01),
            None
        );
    }
}
