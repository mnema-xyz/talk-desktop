//! Hostile and interrupted trust input: strings and statements damaged at every
//! byte, a state file cut at every length, release metadata and minisign text
//! of any shape. Nothing may panic; nothing unsigned may be taken.
use super::*;
use crate::web_bundle::fixture::signing_key;
use crate::web_bundle::fuzz::Rng;
use base64::Engine;
use ed25519_dalek::Signer;

const NOW: u64 = 1_793_491_200;

fn signed_doc(serial: u64) -> (Vec<u8>, Vec<u8>) {
    let key = |s: u8| hex::encode(signing_key(s).verifying_key().to_bytes());
    let doc = serde_json::json!({
        "schema": 1, "serial": serial,
        "issued_at": "2026-10-17T10:00:00Z", "expires_at": "2027-01-15T10:00:00Z",
        "bundle_keys": [key(2)], "revoked_bundle_keys": [],
        "updater_keys": [], "revoked_updater_keys": [],
    })
    .to_string();
    let sig = STANDARD.encode(signing_key(9).sign(doc.as_bytes()).to_bytes());
    (doc.into_bytes(), sig.into_bytes())
}

#[test]
fn a_statement_or_signature_with_any_byte_changed_is_never_taken() {
    let (doc, sig) = signed_doc(3);
    let root = signing_key(9).verifying_key();
    assert!(verify_statement(&doc, &sig, &root).is_ok());
    for at in 0..doc.len() {
        let mut bad = doc.clone();
        bad[at] ^= 0x20;
        assert!(
            verify_statement(&bad, &sig, &root).is_err(),
            "doc byte {at}"
        );
    }
    for at in 0..sig.len() {
        let mut bad = sig.clone();
        bad[at] ^= 0x01;
        // Base64 padding bits may decode to the same signature; anything else must fail.
        if verify_statement(&doc, &bad, &root).is_ok() {
            assert_eq!(
                STANDARD.decode(&bad).ok(),
                STANDARD.decode(&sig).ok(),
                "sig byte {at}"
            );
        }
    }
    for len in 0..doc.len() {
        assert!(verify_statement(&doc[..len], &sig, &root).is_err());
    }
}

#[test]
fn text_parsers_take_any_input_without_panicking() {
    let mut rng = Rng(0x1234_5678_9abc_def1);
    for _ in 0..4000 {
        let n = rng.below(60);
        let alphabet = b"0123456789-:TZtz /=+\xc3\xa9\xff";
        let bytes: Vec<u8> = (0..n)
            .map(|_| alphabet[rng.below(alphabet.len())])
            .collect();
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let _ = parse_utc(&text);
        let _ = minisign_key_id(&text);
        let _ = signature_key_id(&text);
        let _ = crate::web_bundle::parse_key(&text);
        let _ = crate::web_bundle::Version::parse(&text);
        let wrapped = STANDARD.encode(&bytes);
        let _ = minisign_key_id(&wrapped);
        let _ = signature_key_id(&wrapped);
    }
    // 20 bytes that are not 20 characters, and a date on a char boundary.
    assert_eq!(parse_utc("2026-10-17T10:00:0\u{e9}"), None);
    assert_eq!(
        parse_utc("0000-02-29T00:00:00Z"),
        parse_utc("0000-02-29T00:00:00Z")
    );
}

#[test]
fn a_trust_state_file_cut_at_any_length_keeps_the_floor_and_never_panics() {
    let d = std::env::temp_dir().join(format!("mnema-fuzz-trust-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let root = signing_key(9).verifying_key();
    let (doc, sig) = signed_doc(5);
    let mut state = TrustState::load(Some(&d), root);
    state.accept(&doc, &sig, NOW).unwrap();
    drop(state);
    let full = std::fs::read(d.join(STATE_FILE)).unwrap();
    for len in 0..full.len() {
        std::fs::write(d.join(STATE_FILE), &full[..len]).unwrap();
        let floor = Floor {
            min_serial: 5,
            ..Floor::NONE
        };
        let state = TrustState::load_with(Some(&d), root, floor);
        assert!(
            state.statement().is_none(),
            "a torn file holds no statement, cut {len}"
        );
        // A fresh fetch of an older statement is still refused by the floor.
        let (old, old_sig) = signed_doc(4);
        let mut state = state;
        assert!(state.accept(&old, &old_sig, NOW).is_err());
    }
    std::fs::write(d.join(STATE_FILE), &full).unwrap();
    assert_eq!(
        TrustState::load(Some(&d), root).statement().unwrap().serial,
        5
    );
    let _ = std::fs::remove_dir_all(&d);
}
