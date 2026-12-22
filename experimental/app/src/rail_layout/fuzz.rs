//! Random sequences of rail edits (every operation, valid and invalid ids, steps
//! far out of range): after each one the layout must still be a valid rail.
use super::*;
use crate::web_bundle::fuzz::Rng;
use std::collections::HashSet;

fn server(n: usize) -> String {
    format!("{n:016x}")
}

fn assert_valid(layout: &Layout, servers: &HashSet<String>, step: usize) {
    let flat = layout.flat();
    let unique: HashSet<&String> = flat.iter().collect();
    assert_eq!(
        unique.len(),
        flat.len(),
        "a server is shown twice, step {step}"
    );
    assert_eq!(
        &flat.iter().cloned().collect::<HashSet<_>>(),
        servers,
        "servers lost or invented, step {step}"
    );
    let mut folders = HashSet::new();
    for item in &layout.items {
        if let Item::Folder {
            id,
            servers,
            name,
            color,
            ..
        } = item
        {
            assert!(!servers.is_empty(), "an empty folder, step {step}");
            assert!(folders.insert(id.clone()), "a folder twice, step {step}");
            assert!(name.chars().count() <= MAX_NAME && !name.chars().any(char::is_control));
            assert!(color.as_deref().is_none_or(|c| clean_color(c).is_some()));
            assert!(
                !servers.iter().any(|s| is_folder_id(s)),
                "a folder in a folder, step {step}"
            );
        }
    }
    assert!(layout.aliases.keys().all(|k| servers.contains(k)));
}

fn random_edit(rng: &mut Rng, ids: &[String], folder_ids: &[String]) -> Edit {
    const OPS: [&str; 10] = [
        "place",
        "group",
        "new_folder",
        "ungroup",
        "step",
        "toggle",
        "folder_edit",
        "folder_delete",
        "rename",
        "bogus",
    ];
    let pick = |rng: &mut Rng| -> Option<String> {
        match rng.below(6) {
            0 => None,
            1 => Some(String::new()),
            2 => Some("not an id".into()),
            3 => Some(folder_ids[rng.below(folder_ids.len())].clone()),
            _ => Some(ids[rng.below(ids.len())].clone()),
        }
    };
    Edit {
        op: OPS[rng.below(OPS.len())].into(),
        id: pick(rng),
        target: pick(rng),
        before: pick(rng),
        delta: [
            None,
            Some(0),
            Some(1),
            Some(-1),
            Some(i32::MAX),
            Some(i32::MIN),
        ][rng.below(6)],
        flag: [None, Some(true), Some(false)][rng.below(3)],
        name: [
            None,
            Some("  a\u{7}b  ".to_owned()),
            Some("x".repeat(100)),
            Some(String::new()),
        ][rng.below(4)]
        .clone(),
        color: [
            None,
            Some("#ABCDEF".to_owned()),
            Some("red".to_owned()),
            Some("#12".to_owned()),
        ][rng.below(4)]
        .clone(),
    }
}

#[test]
fn random_edits_never_break_the_rail() {
    let ids: Vec<String> = (1..=6).map(server).collect();
    let all: HashSet<String> = ids.iter().cloned().collect();
    let mut layout = Layout::load(None, BTreeMap::new(), &ids, &ids);
    let mut rng = Rng(0x0dd_ba11_cafe_f00d);
    let mut made = 0usize;
    for step in 0..20_000 {
        let mut folder_ids: Vec<String> = layout
            .items
            .iter()
            .filter_map(|i| {
                if let Item::Folder { id, .. } = i {
                    Some(id.clone())
                } else {
                    None
                }
            })
            .collect();
        folder_ids.push("f-00000000".into());
        let edit = random_edit(&mut rng, &ids, &folder_ids);
        let before = layout.clone();
        let result = apply(&mut layout, &edit, || {
            made += 1;
            format!("f-{:08x}", (made * 2654435761) as u32)
        });
        if result.is_err() {
            assert_eq!(
                layout, before,
                "a refused edit changed the rail, step {step}: {edit:?}"
            );
        }
        assert_valid(&layout, &all, step);
    }
}
