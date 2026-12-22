use super::tests::{id, registry, session};
use super::*;
use crate::web_vault::fake::Memory;
use std::sync::Arc;

#[test]
fn a_page_finds_the_sockets_of_the_session_running_now() {
    let mut registry = registry(&["a.example"]);
    let (a, vault) = (id("a.example"), Arc::new(Memory::default()));
    assert!(registry.current_sockets(&a).is_none(), "nothing runs yet");
    let first = session(&registry, &a, &vault, 10);
    registry
        .slot_mut(&a)
        .unwrap()
        .settle(Phase::Ready(first.clone()));
    assert!(Arc::ptr_eq(
        &registry.current_sockets(&a).unwrap(),
        &first.sockets
    ));
    // The server restarts under the same page: the new table is the one to close.
    let second = session(&registry, &a, &vault, 11);
    registry
        .slot_mut(&a)
        .unwrap()
        .settle(Phase::Ready(second.clone()));
    let now = registry.current_sockets(&a).unwrap();
    assert!(Arc::ptr_eq(&now, &second.sockets));
    assert!(!Arc::ptr_eq(&now, &first.sockets));
}
