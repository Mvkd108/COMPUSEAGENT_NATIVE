use std::io;
use std::path::Path;

use compuse_agent::RecipeBook;
use compuse_companion::{World, WorldStore};

#[cfg(any(windows, target_os = "macos"))]
const WORLD_ENTROPY: &[u8] = b"compuse.world.v1";
#[cfg(any(windows, target_os = "macos"))]
const RECIPES_ENTROPY: &[u8] = b"compuse.recipes.v1";

#[cfg(target_os = "macos")]
pub(crate) use compuse_macos::keychain::{seal, unseal};
#[cfg(windows)]
pub(crate) use compuse_windows::dpapi::{seal, unseal};

pub fn load_world(store: &WorldStore) -> io::Result<World> {
    #[cfg(any(windows, target_os = "macos"))]
    {
        store.load_with(|raw| unseal(raw, WORLD_ENTROPY))
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    store.load()
}

pub fn save_world(store: &WorldStore, world: &World) -> io::Result<()> {
    #[cfg(any(windows, target_os = "macos"))]
    {
        store.save_with(world, |plain| seal(plain, WORLD_ENTROPY))
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    store.save(world)
}

pub fn load_recipes(path: &Path) -> io::Result<RecipeBook> {
    #[cfg(any(windows, target_os = "macos"))]
    {
        RecipeBook::load_with(path, |raw| unseal(raw, RECIPES_ENTROPY))
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    RecipeBook::load(path)
}

pub fn save_recipes(book: &RecipeBook, path: &Path) -> io::Result<()> {
    #[cfg(any(windows, target_os = "macos"))]
    {
        book.save_with(path, |plain| seal(plain, RECIPES_ENTROPY))
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    book.save(path)
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use compuse_agent::{RecipeStep, StoredAction};
    use compuse_companion::{Author, Observation, SourceKind};

    use super::*;

    #[test]
    #[ignore = "requires the login Keychain and COMPUSE_HOME pointing to a new directory"]
    fn keychain_protects_all_cli_stores() {
        let home = std::path::PathBuf::from(std::env::var_os("COMPUSE_HOME").unwrap());
        assert!(!home.exists(), "COMPUSE_HOME must not already exist");
        let marker = "compuse qualification storage fixture";
        let start = std::time::Instant::now();
        let mut config = crate::config::UserConfig::default();
        config.keys.insert("FIXTURE".to_owned(), marker.to_owned());
        crate::config::save_config(&config).unwrap();
        assert_eq!(crate::config::load_config().keys, config.keys);
        let config_ms = start.elapsed().as_secs_f64() * 1000.0;

        let start = std::time::Instant::now();
        let store = WorldStore::new(home.join("world.json"));
        let mut world = World::default();
        world.record(&Observation::new(
            1,
            SourceKind::Hook,
            "fixture",
            marker,
            Author::User,
            "",
        ));
        save_world(&store, &world).unwrap();
        assert!(
            load_world(&store)
                .unwrap()
                .thread("fixture", marker)
                .is_some()
        );
        let world_ms = start.elapsed().as_secs_f64() * 1000.0;

        let start = std::time::Instant::now();
        let memory = home.join("memory.json");
        let mut book = RecipeBook::default();
        book.record(
            marker,
            "fixture",
            vec![RecipeStep {
                action: StoredAction::Invoke,
                target: None,
            }],
        );
        save_recipes(&book, &memory).unwrap();
        assert_eq!(load_recipes(&memory).unwrap(), book);
        let memory_ms = start.elapsed().as_secs_f64() * 1000.0;

        for name in ["config.json", "world.json", "memory.json"] {
            let bytes = std::fs::read(home.join(name)).unwrap();
            assert!(compuse_macos::keychain::is_sealed(&bytes));
            assert!(
                !bytes
                    .windows(marker.len())
                    .any(|window| window == marker.as_bytes())
            );
            assert!(unseal(&bytes, b"incorrect-purpose").is_err());
        }
        println!(
            "Encrypted save + load ms: config={config_ms:.2}, world={world_ms:.2}, memory={memory_ms:.2}"
        );
    }
}
