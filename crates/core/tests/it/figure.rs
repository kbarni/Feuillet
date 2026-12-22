//! Picture commands: what they write in the attributes, and what they refuse.

use feuillet_core::figure::LabelError;
use feuillet_core::{Attrs, BlockId, BlockKind, Document, Editor, NewBlock};

fn editor() -> Editor {
    let image = |id: Option<&str>| {
        let attrs = Attrs {
            id: id.map(str::to_owned),
            ..Attrs::default()
        };
        let url = "a.png".to_owned();
        NewBlock::new(BlockKind::Image { url, attrs }, "Légende")
    };
    Editor::new(Document::from_blocks([
        image(None),
        NewBlock::new(BlockKind::Paragraph, "texte"),
        image(Some("fig:pris")),
    ]))
}

fn attrs(ed: &Editor, id: BlockId) -> String {
    match ed.doc().get(id).map(|b| &b.kind) {
        Some(BlockKind::Image { attrs, .. }) => attrs.to_string(),
        _ => "not a picture".to_owned(),
    }
}

#[test]
fn a_label_gets_its_prefix_and_must_be_a_free_name() {
    let mut ed = editor();
    let id = ed.doc().first().id;
    assert_eq!(ed.set_image_label(id, "gs-1", 0.0), Ok(()));
    assert_eq!(attrs(&ed, id), "{#fig:gs-1}");
    for (bad, why) in [
        ("deux mots", LabelError::BadName),
        ("fig:pris", LabelError::Taken),
        ("pris", LabelError::Taken),
    ] {
        assert_eq!(ed.set_image_label(id, bad, 0.0), Err(why));
        assert_eq!(
            attrs(&ed, id),
            "{#fig:gs-1}",
            "a refused label changes nothing"
        );
    }
    assert_eq!(ed.set_image_label(id, " ", 0.0), Ok(()));
    assert_eq!(attrs(&ed, id), "");
}

#[test]
fn each_change_is_one_undo_step_and_leaves_other_blocks_alone() {
    let mut ed = editor();
    let start = ed.doc().clone();
    let (image, text) = (ed.doc().blocks()[0].id, ed.doc().blocks()[1].id);
    ed.set_image_attr(text, "width", Some("50%"), 0.0);
    assert!(ed.doc().same_content(&start) && !ed.can_undo());
    ed.set_image_attr(image, "width", Some("50%"), 0.0);
    ed.set_image_caption(image, "Autre\nligne", 0.1);
    assert_eq!(ed.doc().first().text, "Autre ligne");
    ed.undo();
    assert_eq!(attrs(&ed, image), "{width=50%}");
    ed.undo();
    assert!(ed.doc().same_content(&start));
}
