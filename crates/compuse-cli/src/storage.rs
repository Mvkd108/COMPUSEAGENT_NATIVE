use std::io;
use std::path::Path;

use compuse_agent::RecipeBook;
use compuse_companion::{World, WorldStore};

#[cfg(windows)]
const WORLD_ENTROPY: &[u8] = b"compuse.world.v1";
#[cfg(windows)]
const RECIPES_ENTROPY: &[u8] = b"compuse.recipes.v1";

pub fn load_world(store: &WorldStore) -> io::Result<World> {
    #[cfg(windows)]
    {
        store.load_with(|raw| compuse_windows::dpapi::unseal(raw, WORLD_ENTROPY))
    }
    #[cfg(not(windows))]
    {
        store.load()
    }
}

pub fn save_world(store: &WorldStore, world: &World) -> io::Result<()> {
    #[cfg(windows)]
    {
        store.save_with(world, |plain| {
            compuse_windows::dpapi::seal(plain, WORLD_ENTROPY)
        })
    }
    #[cfg(not(windows))]
    {
        store.save(world)
    }
}

pub fn load_recipes(path: &Path) -> io::Result<RecipeBook> {
    #[cfg(windows)]
    {
        RecipeBook::load_with(path, |raw| {
            compuse_windows::dpapi::unseal(raw, RECIPES_ENTROPY)
        })
    }
    #[cfg(not(windows))]
    {
        RecipeBook::load(path)
    }
}

pub fn save_recipes(book: &RecipeBook, path: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        book.save_with(path, |plain| {
            compuse_windows::dpapi::seal(plain, RECIPES_ENTROPY)
        })
    }
    #[cfg(not(windows))]
    {
        book.save(path)
    }
}
