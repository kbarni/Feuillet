//! HTML import, as a file or from the clipboard.

use feuillet_core::{BlockKind, Mark};
use feuillet_interop::import_html;

#[test]
fn only_the_copied_fragment_is_read() {
    // What Windows puts on the clipboard: a header, then a page around the fragment.
    let clip = "Version:0.9\r\nStartHTML:0000000105\r\nEndHTML:0000000300\r\n\
                <html><body>Outside<!--StartFragment--><p>Inside <b>bold</b></p><!--EndFragment-->After</body></html>";
    let doc = import_html(clip, &mut feuillet_interop::NoPictures).doc;
    assert_eq!(doc.len(), 1);
    let b = &doc.blocks()[0];
    assert_eq!(b.text, "Inside bold");
    assert!(b.spans.iter().any(|s| s.mark == Mark::Bold));
    // A header without fragment comments: the header is dropped.
    let doc = import_html(
        "Version:1.0\r\nStartHTML:10\r\n<p>Texte</p>",
        &mut feuillet_interop::NoPictures,
    )
    .doc;
    assert_eq!(doc.blocks()[0].text, "Texte");
}

#[test]
fn structure_comes_over_and_pictures_are_counted() {
    let html = "<h3>Titre</h3><ol><li>un<ol><li>sous</li></ol></li></ol>\
                <pre>code\nligne</pre><p><img src=\"a.png\"> <IMG src=\"data:,x\"></p>";
    let imported = import_html(html, &mut feuillet_interop::NoPictures);
    let kinds: Vec<&BlockKind> = imported.doc.blocks().iter().map(|b| &b.kind).collect();
    assert_eq!(kinds[0], &BlockKind::Heading(3));
    assert!(matches!(
        kinds[1],
        BlockKind::ListItem { ordered: true, .. }
    ));
    assert_eq!(imported.doc.blocks()[2].indent, 1);
    assert!(
        imported
            .doc
            .blocks()
            .iter()
            .any(|b| b.kind == BlockKind::Raw && b.text.contains("code\nligne"))
    );
    assert_eq!(imported.losses.images, 2);
}

#[test]
fn table_cells_keep_their_formatting() {
    let page = "<table><tr><th>a</th><th>b</th></tr>\
        <tr><td><b>gras</b> et <i>i</i></td><td>x | y</td></tr></table>";
    let doc = feuillet_interop::import_html(page, &mut feuillet_interop::NoPictures).doc;
    let md = feuillet_md::write(&doc);
    assert!(
        md.contains("**gras** et *i*") && md.contains(r"x \| y"),
        "{md}"
    );
    assert_eq!(feuillet_md::write(&feuillet_md::read(&md)), md);
}
