//! Journey 5: an update. A library that version 1.0.0-beta.1 wrote opens with everything the user
//! made in it, takes new work, and opens again after a restart.

mod support;

use underscore_core::geometry::Bounds;
use underscore_core::marks::{ColorId, HighlightShape, NewTextBox};
use underscore_core::projects::{Place, ProjectStatus};
use underscore_core::Location;

const PAPER: &str = "local-1815a23ef0edde31981cb725da0ba0342c5c4d0bf52dc8d766023a501ae8c983";
const PDF: &[u8] = include_bytes!(
    "support/beta-1/local-1815a23ef0edde31981cb725da0ba0342c5c4d0bf52dc8d766023a501ae8c983.pdf"
);
/// The database as text, to be read in a diff.
const LIBRARY: &str = include_str!("support/beta-1/library.sql");

#[tokio::test]
async fn released_library_journey() {
    let config_dir = tempfile::tempdir().unwrap();
    let papers_dir = tempfile::tempdir().unwrap();
    let store_dir = papers_dir.path().join(".underscore");
    std::fs::create_dir(&store_dir).unwrap();
    std::fs::write(papers_dir.path().join(format!("{PAPER}.pdf")), PDF).unwrap();
    let store = sqlx::sqlite::SqliteConnectOptions::new()
        .filename(store_dir.join("underscore.db"))
        .foreign_keys(false)
        .create_if_missing(true);
    let store = sqlx::SqlitePool::connect_with(store).await.unwrap();
    sqlx::raw_sql(LIBRARY).execute(&store).await.unwrap();
    store.close().await;

    let core = support::start(config_dir.path()).await;
    core.choose_papers_folder(papers_dir.path()).await.unwrap();

    // The project with its name, status, tag and the place it was left at.
    let projects = core.projects().list().await.unwrap();
    let [project] = projects.as_slice() else {
        panic!("{projects:?}")
    };
    assert_eq!(
        (project.name.as_str(), project.status),
        ("A project", ProjectStatus::Done)
    );
    let tags = core.tags().list().await.unwrap();
    assert_eq!(tags.len(), 1);
    assert_eq!(tags[0].name, "A tag");
    assert_eq!(project.tag_ids, [tags[0].id.clone()]);
    let opened = core.projects().open(&project.id).await.unwrap();
    assert_eq!(opened.tabs.len(), 1);
    assert_eq!(opened.tabs[0].paper_key, PAPER);
    assert_eq!(opened.tabs[0].place, Some(Place { page: 1, y: 120.0 }));
    assert_eq!(core.papers().open(PAPER).await.unwrap().pages.len(), 2);

    // Every kind of mark.
    let marks = core.marks();
    let highlights = marks.highlights(PAPER).await.unwrap().items;
    assert_eq!(highlights.len(), 2);
    let commented = highlights.iter().find(|h| h.color_id == ColorId::H2);
    let commented = commented.unwrap();
    assert!(matches!(commented.shape, HighlightShape::Text { .. }));
    assert_eq!(commented.note_text.as_deref(), Some("A comment"));
    let drawn = highlights.iter().find(|h| h.color_id == ColorId::H1);
    let drawn = &drawn.unwrap().shape;
    assert!(matches!(drawn, HighlightShape::Freeform { path, .. } if path.len() == 2));
    let notes = marks.notes(PAPER).await.unwrap();
    assert_eq!(notes.len(), 1);
    assert_eq!(
        (notes[0].title.as_str(), notes[0].body.as_str()),
        ("A note", "Its text")
    );
    let boxes = marks.text_boxes(PAPER).await.unwrap();
    let mut written: Vec<_> = boxes
        .iter()
        .map(|b| (b.text.as_str(), b.color.as_deref(), b.is_formula))
        .collect();
    written.sort_unstable();
    assert_eq!(
        written,
        [
            ("Black text", None, false),
            ("Red text", Some("#ff0000"), false)
        ]
    );
    let captures = marks.captures(&project.id, PAPER).await.unwrap();
    assert_eq!(captures.len(), 1);

    // The references, the settings and what was read for the search.
    let references = core.references().list(&project.id, PAPER).await.unwrap();
    assert_eq!(references.len(), 1);
    assert_eq!(
        (references[0].title.as_str(), references[0].doi.as_deref()),
        ("A cited paper", Some("10.1000/182"))
    );
    assert_eq!(core.settings().get().await.unwrap().note_font_pt, 12.0);
    core.find().read_texts().await.unwrap();
    let found = core.find().in_library("page 2 of a paper").await.unwrap();
    assert_eq!(found.unread, 0);
    assert!(!found.papers.is_empty());

    // New work, of a kind that beta.1 did not know, is still there after a restart.
    let formula = NewTextBox {
        paper_key: PAPER.to_owned(),
        page: 2,
        rect: Bounds {
            x: 72.0,
            y: 100.0,
            w: 80.0,
            h: 20.0,
        },
        text: "x^2".to_owned(),
        size_pt: 11.0,
        color: None,
        is_formula: true,
    };
    let formula = marks.create_text_box(formula).await.unwrap();
    drop(core);
    let core = support::start(config_dir.path()).await;
    assert!(matches!(core.location(), Location::Ready { .. }));
    let boxes = core.marks().text_boxes(PAPER).await.unwrap();
    assert_eq!(boxes.len(), 3);
    assert!(boxes.contains(&formula));
}
