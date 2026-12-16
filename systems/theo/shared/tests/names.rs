// How a date and a site's certainty are put into words: the original's rules (its
// `st/index/events.py` and `st/index/places.py`), with that code's own examples.

use shared::{certainty, date_text, year_text, HistoryKind, TimelineEvent};

fn dated(year: Option<i32>, end_year: Option<i32>, about: bool) -> TimelineEvent {
    TimelineEvent { id: "e".into(), title: "E".into(), kind: HistoryKind::Bible, period_of: None, year, end_year, about, lo: year, hi: end_year.or(year), proposals: vec![], weight: 2, seq: 1 }
}

#[test]
fn a_date_is_written_as_history_writes_it() {
    let date = |year, end, about| date_text(&dated(Some(year), end, about));
    assert_eq!(date(-1491, None, true), "c. 1491 BC");
    assert_eq!(date(-1055, Some(-1015), false), "1055–1015 BC");
    assert_eq!(date(-1921, Some(-1635), true), "c. 1921–1635 BC");
    assert_eq!(date(-4, Some(30), false), "4 BC – AD 30");
    assert_eq!(date(-4, Some(30), true), "c. 4 BC – AD 30");
    // "AD" is written in the first thousand years, and not after.
    assert_eq!(date(70, None, false), "AD 70");
    assert_eq!(date(325, None, true), "c. AD 325");
    assert_eq!(date(1643, Some(1653), false), "1643–1653");
    assert_eq!(date(1517, None, false), "1517");
    assert_eq!(date(590, Some(604), false), "AD 590–604");
    // A span that ends after the year 1000 is plain, even if it began before.
    assert_eq!(date(950, Some(1054), true), "c. 950–1054");
    assert_eq!(date_text(&dated(None, None, false)), "");
    assert_eq!((year_text(-1491, false, false), year_text(30, false, false), year_text(30, true, true)), ("1491 BC".to_string(), "30".to_string(), "c. AD 30".to_string()));
}

#[test]
fn how_sure_a_site_is_in_a_word() {
    assert_eq!([certainty(None), certainty(Some(1000)), certainty(Some(900)), certainty(Some(899)), certainty(Some(500)), certainty(Some(499)), certainty(Some(200)), certainty(Some(199)), certainty(Some(0))],
        ["not located", "certain", "certain", "probable", "probable", "possible", "possible", "uncertain", "uncertain"]);
}

#[test]
fn a_kind_of_history_has_its_word_and_its_credit() {
    for kind in [HistoryKind::Bible, HistoryKind::Church, HistoryKind::Period] {
        assert_eq!(HistoryKind::from_word(kind.word()), Some(kind));
    }
    assert_eq!(HistoryKind::from_word("legend"), None);
    assert_eq!((HistoryKind::Church.credit(), HistoryKind::Bible.credit()), (shared::CHURCH_CREDIT, shared::EVENTS_CREDIT));
}
