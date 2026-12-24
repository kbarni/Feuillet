//! The frames in the place of pictures.

use super::*;

/// A library with a document and pictures of these sizes, next to it or where their path leads.
fn with_pictures(text: &str, pictures: &[(&str, u32, u32)]) -> Result<Bench, Box<dyn Error>> {
    let b = Bench::sized(&[("a.md", text)], 90, 40)?;
    for (name, w, h) in pictures {
        image::RgbImage::new(*w, *h).save(b.path(name))?;
    }
    Ok(b)
}

/// The columns and lines of each frame on the screen, from the top.
fn frames(b: &Bench) -> Vec<(usize, usize)> {
    let lines: Vec<Vec<char>> = b.screen().lines().map(|l| l.chars().collect()).collect();
    let mut out = Vec::new();
    for (y, line) in lines.iter().enumerate() {
        let Some(x) = line.iter().position(|c| *c == '┌') else {
            continue;
        };
        let wide = line[x..].iter().position(|c| *c == '┐');
        let below = lines[y..].iter();
        let high = below.take_while(|l| l.get(x) != Some(&'└')).count();
        if let Some(wide) = wide {
            out.push((wide + 1, high + 1));
        }
    }
    out
}

/// Frames are on time: the clock of the app goes on while it waits.
fn wait_for(b: &mut Bench, count: usize) {
    b.wait(3.0);
    b.until(|b| frames(b).len() == count);
}

#[test]
fn a_frame_has_the_proportions_of_its_picture() -> Res {
    let mut b = with_pictures(
        "![Large](wide.png){width=50%}\n\n![](tall.png){width=20%}\n\n![[square.png|160]]\n",
        &[
            ("wide.png", 900, 300),
            ("tall.png", 300, 600),
            ("square.png", 500, 500),
        ],
    )?;
    wait_for(&mut b, 3);
    let found = frames(&b);
    // A cell is about twice as high as it is wide.
    for ((w, h), proportion) in found.iter().zip([3.0, 0.5, 1.0]) {
        let high = *w as f32 / proportion / 2.0;
        assert!((*h as f32 - high).abs() <= 1.0, "{found:?}\n{}", b.screen());
    }
    assert!(found[0].0 > found[1].0 && found[0].0 > found[2].0);
    // The name in the frame, the description under it.
    let ((_, name), (_, under)) = (b.find("wide.png")?, b.find("Large")?);
    let (_, bottom) = b.find("└")?;
    assert!(name < bottom && bottom < under, "{}", b.screen());
    assert_eq!(b.screen().matches("wide.png").count(), 1);
    Ok(())
}

#[test]
fn a_tall_picture_can_be_seen_whole() -> Res {
    let mut b = with_pictures("![](a.png)\n\nafter\n", &[("a.png", 2000, 6000)])?;
    wait_for(&mut b, 1);
    let (w, h) = frames(&b)[0];
    assert!(h < 40 && b.shows("after"), "{}", b.screen());
    assert!((w as f32 / 2.0 - h as f32 / 3.0).abs() <= 1.0, "{w} {h}");
    Ok(())
}

#[test]
fn a_name_too_long_for_its_frame_is_also_written_in_full() -> Res {
    let name = "a-very-long-name-for-such-a-small-picture.png";
    let mut b = with_pictures(&format!("![x]({name})\n"), &[(name, 120, 120)])?;
    wait_for(&mut b, 1);
    assert!(b.shows("…") && b.shows(name), "{}", b.screen());
    Ok(())
}

#[test]
fn the_caption_under_a_frame_is_written_as_before() -> Res {
    let mut b = with_pictures("one\n\n![Cap](a.png)\n\ntwo\n", &[("a.png", 400, 200)])?;
    wait_for(&mut b, 1);
    b.key(KeyCode::Down);
    b.key(KeyCode::End);
    b.type_text("tion");
    b.key(KeyCode::Down);
    b.key(KeyCode::End);
    b.type_text("!");
    assert_eq!(b.text(), "one\n\n![Caption](a.png)\n\ntwo!\n");
    Ok(())
}

#[test]
fn frames_are_turned_off_in_the_settings() -> Res {
    let text = "![x](a.png)\n";
    let mut b = with_pictures(text, &[("a.png", 400, 200)])?;
    wait_for(&mut b, 1);
    b.press(KeyCode::Char(','), CTRL);
    let row = "Frames in the proportions";
    for _ in 0..30 {
        let Ok((_, y)) = b.find(row) else { break };
        if b.cursor().y >= y {
            break;
        }
        b.key(KeyCode::Down);
    }
    b.key(KeyCode::Enter);
    b.key(KeyCode::Esc);
    b.wait(3.0);
    assert_eq!(frames(&b), [], "{}", b.screen());
    assert!(b.shows("a.png"));
    let prefs = std::fs::read_to_string(b.dir.path().join("prefs"))?;
    assert!(prefs.contains("picture-frames=off"), "{prefs}");
    assert_eq!(b.text(), text);
    Ok(())
}

#[test]
fn only_pictures_of_the_library_are_read_and_their_changes_followed() -> Res {
    let mut b = with_pictures(
        "![](../out.png)\n\n![](https://example.org/a.png)\n\n![](gone.png)\n\n![](bad.png)\n\n![](a.svg)\n",
        &[("../out.png", 400, 200)],
    )?;
    std::fs::write(b.path("bad.png"), "not a picture")?;
    let svg =
        |w: u32| format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="160"/>"#);
    std::fs::write(b.path("a.svg"), svg(320))?;
    wait_for(&mut b, 1);
    let before = frames(&b)[0];
    assert!(b.find("a.svg")?.1 < b.find("└")?.1, "{}", b.screen());
    std::fs::write(b.path("a.svg"), svg(80))?;
    b.until(|b| frames(b).first().is_some_and(|f| *f != before));
    let after = frames(&b)[0];
    assert!(
        after.0 < before.0 && after.1 == before.1,
        "{before:?} {after:?}"
    );
    Ok(())
}

#[test]
fn the_caret_is_right_in_a_caption_under_its_frame() -> Res {
    let mut b = with_pictures("![Cap](a.png)\n", &[("a.png", 400, 200)])?;
    wait_for(&mut b, 1);
    let (x, y) = b.find("Cap")?;
    b.click(x + 1, y);
    assert_eq!(b.app.page.editor.selection().head.offset, 1);
    for _ in 0..40 {
        let before = b.cursor();
        assert!(before.y >= y, "never on the frame: {}", b.screen());
        b.type_text("é ");
        assert!(b.text().starts_with("![C") && b.text().contains("ap](a.png)"));
    }
    assert_eq!(frames(&b).len(), 1, "{}", b.screen());
    Ok(())
}
