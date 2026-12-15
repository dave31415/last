use shared::*;

#[test]
fn sha256_matches_the_standard_examples() {
    assert_eq!(sha256_hex(""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    assert_eq!(sha256_hex("abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    assert_eq!(sha256_hex(&"a".repeat(200)).len(), 64);
    assert_eq!(sha256_hex("abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"), "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1");
}

#[test]
fn codes_come_from_random_bytes() {
    let random: Vec<u8> = (0..32).collect();
    assert_eq!(token_from(&random).unwrap().len(), 43);
    let code = invite_code_from(&random).unwrap();
    assert_eq!(code.len(), 9);
    assert_eq!(plain_code(&code.to_lowercase()), plain_code(&code.replace('-', " ")));
    assert_eq!(password_from(&random).unwrap().split('-').count(), 4);
    assert!(token_from(&random[..5]).is_none() && invite_code_from(&[]).is_none());
}

// The expected results below were produced by running the original Python rules on the same inputs.
#[test]
fn password_rules() {
    let easy = Err(TOO_EASY.to_string());
    assert!(check_password("short", "ann", "Ann Lee").is_err());
    assert_eq!(check_password("password12345", "ann", "Ann Lee"), easy);
    assert_eq!(check_password("annabelle2024!", "annabelle", "Annabelle Lee"), easy);
    assert_eq!(check_password("qwertyuiopasdf", "ann", "Ann Lee"), easy);
    assert_eq!(check_password("aaaaaaaaaaaaaa", "ann", "Ann Lee"), easy);
    assert_eq!(check_password("Jesus-Christ-Church1", "bob", "Bob"), easy);
    assert_eq!(check_password("zyxwvu-98765-mnbv", "bob", "Bob"), easy);
    assert_eq!(check_password("annabelle-lee-2024", "annabelle", "Annabelle Lee"), Ok(()));
    assert_eq!(check_password("correct horse battery", "ann", "Ann Lee"), Ok(()));
    assert_eq!(check_password("x7#Lm2!pQz9", "ann", "Ann Lee"), Ok(()));
    assert_eq!(check_password("théologie-étoile-9", "bob", "Bob"), Ok(()));
}

#[test]
fn sign_up_answers() {
    for (given, expected, right) in [
        ("Main Street", "Main St", true),
        ("main", "Main Street", true),
        ("99 Main St., Springfield", "Main Street", true),
        ("mainstreet", "Main", true),
        ("Mainland", "Main", false),
        ("Oak", "Main", false),
        ("main oak elm pine birch cedar maple ash fir yew larch", "Main", false),
        ("anything", "", false),
        ("St. Main", "Main", true),
        ("Church Street", "Church St", true),
        ("the church street one", "Church", true),
        ("st", "St", true),
    ] {
        assert_eq!(answer_matches(given, expected), right, "{given:?} against {expected:?}");
    }
}

#[test]
fn usernames_names_and_emails() {
    assert_eq!(check_username_and_name("  ann ", " Ann   Lee "), Ok(("ann".into(), "Ann Lee".into())));
    assert!(check_username_and_name("a b", "Ann").is_err());
    assert!(check_username_and_name("a", "Ann").is_err());
    assert!(check_username_and_name("ann", "  ").is_err());
    assert!(is_email("ann@example.org") && is_email("a.b@c.d.e"));
    assert!(!is_email("ann@example") && !is_email("ann example@x.org") && !is_email("a@b@c.org") && !is_email("@x.org") && !is_email("a@.org") && !is_email("a@x."));
}
