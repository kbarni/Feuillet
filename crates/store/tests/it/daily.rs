//! The words written today.

use chrono::NaiveDate;
use feuillet_store::Daily;

type Res = Result<(), Box<dyn std::error::Error>>;

#[test]
fn two_windows_count_together_and_a_new_day_starts_from_nothing() -> Res {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("cache").join("today.txt");
    let monday: NaiveDate = "2026-12-28".parse()?;
    let tuesday = monday.succ_opt().ok_or("no next day")?;
    let (mut a, mut b) = (Daily::new(path.clone()), Daily::new(path.clone()));
    a.add(monday, 30)?;
    b.add(monday, 12)?;
    a.add(monday, -2)?;
    assert_eq!(a.words(monday), 40);
    assert_eq!(Daily::new(path.clone()).words(monday), 40, "kept");

    assert_eq!(a.words(tuesday), 0);
    // Taking out what was written before today is not a debt.
    a.add(tuesday, -100)?;
    a.add(tuesday, 5)?;
    assert_eq!(a.words(tuesday), 5);

    std::fs::write(&path, "rien de lisible")?;
    assert_eq!(Daily::new(path).words(tuesday), 0);
    Ok(())
}
