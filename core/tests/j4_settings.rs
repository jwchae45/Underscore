//! Journey 4: preferences round-trip, refuse values outside their vocabularies and survive a
//! restart.

mod support;

use underscore_core::settings::SettingsPatch;
use underscore_core::vocabulary::{LinkState, Word};
use underscore_core::CoreError;

#[tokio::test]
async fn settings_journey() {
    let config_dir = tempfile::tempdir().unwrap();
    let papers_dir = tempfile::tempdir().unwrap();
    let core = support::start(config_dir.path()).await;
    core.choose_papers_folder(papers_dir.path()).await.unwrap();

    let stored = core
        .settings()
        .update(SettingsPatch {
            appearance: Some("dark".into()),
            paper_rendering: Some("inverted".into()),
            note_font_pt: Some(10.5),
            widget_order: Some("toc,refs,highlights,captures,notes".into()),
            ..SettingsPatch::default()
        })
        .await
        .unwrap();
    assert_eq!(
        (
            stored.appearance.as_deref(),
            stored.paper_rendering.as_deref(),
            stored.note_font_pt
        ),
        (Some("dark"), Some("inverted"), 10.5)
    );
    assert!(matches!(
        core.settings()
            .update(SettingsPatch {
                note_font_pt: Some(18.5),
                ..SettingsPatch::default()
            })
            .await,
        Err(CoreError::InvalidInput(_))
    ));
    assert!(matches!(
        core.settings()
            .update(SettingsPatch {
                openalex_base_url: Some("http://user:pw@host".into()),
                ..SettingsPatch::default()
            })
            .await,
        Err(CoreError::InvalidInput(_))
    ));

    // The user's words are in a file. A second name of it shows each change and brings changes back.
    let word = |english: &str, korean: &str, is_starred| Word {
        english: english.into(),
        korean: korean.into(),
        is_starred,
    };
    let vocabulary = core.vocabulary();
    let loss = word("loss", "손실", false);
    vocabulary.put(loss.clone(), None).unwrap();
    assert!(vocabulary.put(word("a = b", "c", false), None).is_err());
    assert!(vocabulary.put(word("x", " ", false), None).is_err());
    let outside = tempfile::tempdir().unwrap();
    let linked = outside.path().join("words.txt");
    vocabulary.link(&linked).unwrap();
    let starred = word("loss", "손실", true);
    vocabulary.put(starred.clone(), Some(&loss)).unwrap();
    assert_eq!(std::fs::read_to_string(&linked).unwrap(), "* loss = 손실\n");
    std::fs::write(&linked, "* loss = 손실\r\nmy note\r\nreward = 보상\r\n").unwrap();
    let words = vocabulary.get().unwrap().words;
    assert_eq!(words, [starred.clone(), word("reward", "보상", false)]);

    // An editor that puts a new file in its place ends that. The user settles what differs.
    std::fs::remove_file(&linked).unwrap();
    std::fs::write(&linked, "Loss = 로스\npolicy = 정책\n").unwrap();
    let link = vocabulary.get().unwrap().link.unwrap();
    assert_eq!(link.state, LinkState::Differs);
    let conflicts = vocabulary.conflicts(&linked).unwrap();
    assert_eq!(conflicts.len(), 1);
    assert!(vocabulary.take(&linked, &[]).is_err());
    let both = [starred.clone(), word("Loss", "로스", false)];
    let taken = vocabulary.take(&linked, &both).unwrap();
    assert_eq!(taken.link.unwrap().state, LinkState::Same);
    assert_eq!(
        std::fs::read_to_string(&linked).unwrap(),
        "* loss = 손실\nLoss = 로스\nmy note\nreward = 보상\npolicy = 정책\n"
    );
    let left = vocabulary.remove(&starred).unwrap();
    assert_eq!(left.words.len(), 3);

    drop(core);
    let core = support::start(config_dir.path()).await;
    assert_eq!(core.settings().get().await.unwrap(), stored);
}
