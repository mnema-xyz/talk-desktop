//! Hostile and interrupted input: a bundle damaged at every byte or cut at every
//! length, and the cache and trust files left in every half-written state. A
//! deterministic mutator (no new dependency); nothing may panic and nothing but
//! the signed content may ever be served.
use super::*;
use crate::web_bundle::fixture::*;
use std::path::PathBuf;

/// A small xorshift: the same cases on every run.
pub(crate) struct Rng(pub u64);
impl Rng {
    pub(crate) fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    pub(crate) fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

fn dir(tag: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("mnema-fuzz-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    path
}

/// Whatever a verified result holds must be exactly what was signed.
fn assert_unchanged(result: Result<Bundle, String>, spec: &Spec) {
    if let Ok(bundle) = result {
        for (path, body) in &spec.files {
            assert_eq!(bundle.file(path), Some(body.as_bytes()), "{path}");
        }
        assert_eq!(bundle.version, Version::parse(spec.version).unwrap());
    }
}

#[test]
fn a_bundle_cut_at_any_length_never_verifies_and_never_panics() {
    let spec = Spec::new("0.8.0");
    let good = bundle(&spec);
    assert!(verify(&good, &trusted(7)).is_ok());
    for len in 0..good.len() {
        assert!(verify(&good[..len], &trusted(7)).is_err(), "cut at {len}");
    }
}

#[test]
fn a_bundle_with_any_byte_changed_is_refused_or_serves_exactly_the_signed_files() {
    let spec = Spec::new("0.8.0");
    let good = bundle(&spec);
    for at in 0..good.len() {
        for flip in [0x01u8, 0x80, 0xff] {
            let mut bad = good.clone();
            bad[at] ^= flip;
            assert_unchanged(verify(&bad, &trusted(7)), &spec);
        }
    }
}

#[test]
fn random_damage_splices_and_garbage_never_panic() {
    let spec = Spec::new("0.8.0");
    let good = bundle(&spec);
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    for _ in 0..3000 {
        let mut bad = good.clone();
        for _ in 0..1 + rng.below(8) {
            match rng.below(5) {
                0 => {
                    let at = rng.below(bad.len());
                    bad[at] = rng.next() as u8;
                }
                1 => {
                    let at = rng.below(bad.len());
                    let n = rng.below(40).min(bad.len() - at);
                    bad.drain(at..at + n);
                }
                2 => {
                    let at = rng.below(bad.len());
                    let n = rng.below(40);
                    let junk: Vec<u8> = (0..n).map(|_| rng.next() as u8).collect();
                    bad.splice(at..at, junk);
                }
                3 => {
                    // A central directory or end record field set to an extreme.
                    let at = (bad.len().saturating_sub(22) + rng.below(22)).min(bad.len() - 1);
                    bad[at] = 0xff;
                }
                _ => bad.truncate(rng.below(bad.len() + 1)),
            }
            if bad.is_empty() {
                break;
            }
        }
        assert_unchanged(verify(&bad, &trusted(7)), &spec);
    }
    for _ in 0..500 {
        let n = rng.below(300);
        let junk: Vec<u8> = (0..n).map(|_| rng.next() as u8).collect();
        assert!(verify(&junk, &trusted(7)).is_err());
    }
}

#[test]
fn a_cache_with_a_bundle_cut_at_any_length_loads_and_serves_the_builtin() {
    let builtin = bundle(&Spec::new("0.8.0"));
    let newer = bundle(&Spec::new("0.8.1"));
    let d = dir("cut");
    for len in (0..newer.len()).step_by(7).chain([newer.len() - 1]) {
        std::fs::write(d.join("mnema-web-0.8.1.zip"), &newer[..len]).unwrap();
        let store = Store::load(Some(&d), Some(&builtin), &trusted(7));
        assert_eq!(
            store.newest().unwrap().bundle.version,
            Version(0, 8, 0),
            "cut {len}"
        );
        assert!(
            !d.join("mnema-web-0.8.1.zip").exists(),
            "a torn file is removed, cut {len}"
        );
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn an_install_that_cannot_write_changes_nothing_and_a_leftover_partial_is_cleaned() {
    let d = dir("full");
    let mut store = Store::load(Some(&d), Some(&bundle(&Spec::new("0.8.0"))), &trusted(7));
    // A directory where the file must go: the rename fails like a full or read-only disk.
    std::fs::create_dir_all(d.join("mnema-web-0.8.1.zip")).unwrap();
    assert!(
        store
            .install(&bundle(&Spec::new("0.8.1")), &trusted(7))
            .is_err()
    );
    assert_eq!(store.held().len(), 1);
    assert_eq!(store.high_water(1), Some(Version(0, 8, 0)));
    assert!(
        !d.join("mnema-web-0.8.1.zip.partial").exists(),
        "no partial left"
    );
    std::fs::remove_dir_all(d.join("mnema-web-0.8.1.zip")).unwrap();
    // A crash between the write and the rename leaves a partial: the next start removes it.
    std::fs::write(d.join("mnema-web-0.8.2.zip.partial"), b"half").unwrap();
    let reloaded = Store::load(Some(&d), Some(&bundle(&Spec::new("0.8.0"))), &trusted(7));
    assert!(!d.join("mnema-web-0.8.2.zip.partial").exists());
    assert_eq!(reloaded.held().len(), 1);
    // And the same install now works.
    assert!(
        store
            .install(&bundle(&Spec::new("0.8.1")), &trusted(7))
            .is_ok()
    );
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_state_file_cut_at_any_length_never_lowers_the_marks() {
    let d = dir("state");
    let mut store = Store::load(Some(&d), Some(&bundle(&Spec::new("0.8.0"))), &trusted(7));
    store
        .install(&bundle(&Spec::new("0.8.1")), &trusted(7))
        .unwrap();
    drop(store);
    let full = std::fs::read(d.join("state.json")).unwrap();
    for len in 0..full.len() {
        std::fs::write(d.join("state.json"), &full[..len]).unwrap();
        let store = Store::load(Some(&d), Some(&bundle(&Spec::new("0.8.0"))), &trusted(7));
        // The newer bundle is still on disk, so its mark is rebuilt from it.
        assert_eq!(store.high_water(1), Some(Version(0, 8, 1)), "cut {len}");
    }
    let _ = std::fs::remove_dir_all(&d);
}
