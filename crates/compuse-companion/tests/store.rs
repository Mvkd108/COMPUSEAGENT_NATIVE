use compuse_companion::{
    AttentionPolicy, Author, Clock, Companion, Observation, SourceKind, WorldStore, search_items,
};

#[test]
fn world_store_redacts_persists_and_recalls_items() {
    let dir = std::env::temp_dir().join(format!("compuse-world-store-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let path = dir.join("world.json");

    let mut companion = Companion::new(Clock::default(), AttentionPolicy::default());
    companion.observe(&Observation::new(
        1_796_029_200_000,
        SourceKind::Screen,
        "WhatsApp",
        "Alex",
        Author::Other("Alex".to_owned()),
        "Can you cut the promo video to 60 seconds by Friday? token=ghp_123456789012345678901234567890123456",
    ));

    let store = WorldStore::new(&path);
    store.save(companion.world()).unwrap();

    let raw = std::fs::read_to_string(&path).unwrap();
    assert!(!raw.contains("ghp_123456789012345678901234567890123456"));

    let loaded = store.load().unwrap();
    let hits = search_items(&loaded, "promo Friday", 10);
    assert_eq!(hits.len(), 1);
    assert!(hits[0].summary.contains("promo video"));

    let _ = std::fs::remove_dir_all(&dir);
}
