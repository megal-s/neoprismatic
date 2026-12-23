use bevy_app::App as BevyApp;

use crate::{backend::{identifier::IdStr, modloader::{LoadingMod, ModLoaderContext, SemVer, entry::HardcodedModEntry}}, core_mods::{AUTHORS, CREDIT, CURRENT_API_VER, ICON, LICENSE, MOD_ID_PLAYER, SOURCE, block::CORE_BLOCK_DETAILS, camera::CORE_CAMERA_DETAILS, chunk::CORE_CHUNK_DETAILS}};

pub const CORE_PLAYER_DETAILS: HardcodedModEntry = HardcodedModEntry {
    mod_id: IdStr::try_new_const(MOD_ID_PLAYER).unwrap(),
    source_id: SOURCE,
    mod_version: SemVer::V1,
    api_version: CURRENT_API_VER,
    license: LICENSE,
    name: "Prismatic Core: Player",
    author: AUTHORS,
    credit: CREDIT,
    description: Some("Adds playable characters to the game."),
    icon: ICON,
    dependencies: &[
        // Default players will spawn with a camera attached if present.
        CORE_CAMERA_DETAILS.as_hardcoded_dependency(false),
        // TODO: both of these are needed for block interactions & collision, move these into their own mods in future.
        // Required for block interactions/collision.
        CORE_BLOCK_DETAILS.as_hardcoded_dependency(true),
        // Required for block interactions/collision.
        CORE_CHUNK_DETAILS.as_hardcoded_dependency(true),
    ],
    location: MOD_ID_PLAYER,
};

pub fn on_load(_context: &ModLoaderContext, _loading_mod: &LoadingMod, _bevy_app: &mut BevyApp) -> anyhow::Result<()> {
    Ok(())
}