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
