use c_conversations__answering__delivery::{step, In, Out, State};
use shared::Stored;
use shared::{Answer, AskAnswer, ChatEvent, MissedRequest, Piece, PieceKind, Reader, Reply, DAY};

const T: u64 = 1_000 * DAY;
const ANN: u64 = 7;
const BOB: u64 = 8;

fn words(s: &str) -> PieceKind {
    PieceKind::Words(s.into())
}

fn piece(state: State, chat: &str, reader: u64, at: u64, first: bool, text: &str) -> (State, ChatEvent) {
    let (state, out) = step(state, In::Pieces(Piece { chat: chat.into(), reader, at, first, what: words(text) }));
    match out.as_slice() {
        [Out::Events(e)] => (state, e.clone()),
        other => panic!("expected exactly one event, got {other:?}"),
    }
}

fn missed(state: State, chat: &str, reader: u64, owner: bool, now: u64, after: u32) -> (State, Result<Vec<ChatEvent>, String>) {
    let (state, out) = step(state, In::Missed(MissedRequest { id: 31, now, reader: Reader { id: reader, owner }, chat: chat.into(), after }));
    match out.as_slice() {
        [Out::MissedReply(Reply { id: 31, result })] => (state, match result.clone() {
            Ok(Answer::Asking(AskAnswer::Pieces(p))) => Ok(p),
            Ok(other) => panic!("expected pieces, got {other:?}"),
            Err(e) => Err(e),
        }),
        other => panic!("expected exactly one reply with the request's id, got {other:?}"),
    }
}

/// An answer of three pieces in chat "a" for Ann.
fn three() -> State {
    let (s, _) = piece(State::default(), "a", ANN, T, true, "one");
    let (s, _) = piece(s, "a", ANN, T + 1, false, "two");
    piece(s, "a", ANN, T + 2, false, "three").0
}

#[test]
fn pieces_are_numbered_in_order() {
    let mut s = State::default();
    for (i, text) in ["one", "two", "three", "four"].iter().enumerate() {
        let (next, e) = piece(s, "a", ANN, T + i as u64, i == 0, text);
        // Another chat's pieces in between do not disturb the count.
        let (next, other) = piece(next, "b", BOB, T + i as u64, i == 0, "x");
        s = next;
        assert_eq!(e, ChatEvent { chat: "a".into(), reader: ANN, answer: 1, number: i as u32 + 1, what: words(text) });
        assert_eq!((other.chat.as_str(), other.reader, other.number), ("b", BOB, i as u32 + 1));
    }
    // A new answer in the same chat starts at one again, and the earlier answer is gone.
    let (s, e) = piece(s, "a", ANN, T + 10, true, "again");
    assert_eq!(e.number, 1);
    let (s, e) = piece(s, "a", ANN, T + 11, false, "more");
    assert_eq!(e.number, 2);
    let (_, got) = missed(s, "a", ANN, false, T + 12, 0);
    assert_eq!(got.unwrap().iter().map(|e| e.what.clone()).collect::<Vec<_>>(), [words("again"), words("more")]);
}

#[test]
fn each_answer_has_its_own_number() {
    // Three pieces of a first answer: all carry 1.
    let s = three();
    let (s, got) = missed(s, "a", ANN, false, T + 3, 0);
    assert!(got.unwrap().iter().all(|e| e.answer == 1));
    // The next answer in the chat is 2, from its first piece on; the one after that is 3.
    let (s, e) = piece(s, "a", ANN, T + 10, true, "again");
    assert_eq!((e.answer, e.number), (2, 1));
    let (s, e) = piece(s, "a", ANN, T + 11, false, "more");
    assert_eq!((e.answer, e.number), (2, 2));
    let (s, e) = piece(s, "a", ANN, T + 12, true, "a third");
    assert_eq!((e.answer, e.number), (3, 1));
    // Another chat counts its own answers.
    let (_, e) = piece(s, "b", BOB, T + 13, true, "x");
    assert_eq!(e.answer, 1);
}

#[test]
fn missed_pieces_can_be_fetched() {
    let (s, got) = missed(three(), "a", ANN, false, T + 5, 1);
    let got = got.unwrap();
    assert_eq!(got.iter().map(|e| e.number).collect::<Vec<_>>(), [2, 3]);
    assert_eq!(got.iter().map(|e| e.what.clone()).collect::<Vec<_>>(), [words("two"), words("three")]);
    assert!(got.iter().all(|e| e.chat == "a" && e.reader == ANN));
    // With none, it is sent all of them; with all, or more than all, none.
    let (s, got) = missed(s, "a", ANN, false, T + 5, 0);
    assert_eq!(got.unwrap().iter().map(|e| e.number).collect::<Vec<_>>(), [1, 2, 3]);
    let (s, got) = missed(s, "a", ANN, false, T + 5, 3);
    assert_eq!(got, Ok(vec![]));
    let (s, got) = missed(s, "a", ANN, false, T + 5, u32::MAX);
    assert_eq!(got, Ok(vec![]));
    // Asking again gives the same again.
    let (_, got) = missed(s, "a", ANN, false, T + 6, 2);
    assert_eq!(got.unwrap().iter().map(|e| e.number).collect::<Vec<_>>(), [3]);
}

#[test]
fn pieces_are_private() {
    let (s, nobody) = missed(three(), "nowhere", BOB, false, T + 5, 0);
    let nobody = nobody.unwrap_err();
    assert_eq!(nobody, "No such chat session (it may have expired). Start a new chat.");
    // Another reader, even the owner, is told exactly what is said of a chat that does not exist.
    let (s, got) = missed(s, "a", BOB, false, T + 5, 0);
    assert_eq!(got, Err(nobody.clone()));
    let (s, got) = missed(s, "a", BOB, true, T + 5, 0);
    assert_eq!(got, Err(nobody));
    let (_, got) = missed(s, "a", ANN, false, T + 5, 0);
    assert_eq!(got.unwrap().len(), 3);
}

#[test]
fn pieces_are_dropped_after_half_a_day() {
    let s = three(); // last piece at T + 2
    let (s, got) = missed(s, "a", ANN, false, T + 2 + DAY / 2 - 1, 0);
    assert_eq!(got.unwrap().len(), 3);
    // A piece in another chat, half a day on, is enough to drop it.
    let (s, _) = piece(s, "b", BOB, T + 2 + DAY / 2, true, "x");
    assert_eq!(s.chats_kept(), 1);
    let (s, got) = missed(s, "a", ANN, false, T + 2 + DAY / 2, 0);
    assert!(got.is_err());
    // A piece that is not a first one, arriving for a chat with nothing kept, is numbered from one.
    let (_, e) = piece(s, "a", ANN, T + DAY, false, "late");
    assert_eq!(e.number, 1);
}

#[test]
fn a_piece_is_kept_without_writing_the_earlier_ones_again() {
    let mut s = three();
    s.take_rows();
    // A fourth piece: two rows to keep, the piece and its answer's count of pieces.
    let (mut s, e) = piece(s, "a", ANN, T + 3, false, "four");
    let rows = s.take_rows();
    assert_eq!(rows.iter().map(|r| r.table).collect::<Vec<_>>(), ["answers", "pieces"]);
    assert!(rows.iter().all(|r| r.value.is_some()));
    assert_eq!(rows[1].value, Some(shared::stored::keep(&e)));
    // Nothing of what it holds is kept any other way: its state apart from the rows is empty.
    assert_eq!(shared::stored::keep(&s), shared::stored::keep(&State::default()));
    // Sending missed pieces again changes nothing that is kept.
    let (mut s, _) = missed(s, "a", ANN, false, T + 4, 0);
    assert!(s.take_rows().is_empty());
    // A new answer takes the old one's place: its pieces are taken out, each one a row.
    let (mut s, _) = piece(s, "a", ANN, T + 5, true, "again");
    let rows = s.take_rows();
    assert_eq!(rows.iter().filter(|r| r.table == "pieces" && r.value.is_none()).count(), 3);
    assert_eq!(rows.iter().filter(|r| r.value.is_some()).count(), 2);
    // So does half a day.
    let (mut s, _) = missed(s, "a", ANN, false, T + 5 + DAY / 2, 0);
    assert!(s.take_rows().iter().all(|r| r.value.is_none()));
    assert_eq!((s.chats_kept(), s.rows().len()), (0, 0));
}
