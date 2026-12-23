use bevy_app::App as BevyApp;

use crate::{backend::{identifier::IdStr, modloader::{LoadingMod, ModLoaderContext, SemVer, entry::HardcodedModEntry}}, core_mods::{AUTHORS, CREDIT, CURRENT_API_VER, ICON, LICENSE, MOD_ID_NPC, SOURCE, block::CORE_BLOCK_DETAILS, chunk::CORE_CHUNK_DETAILS, level::CORE_LEVEL_DETAILS}};

pub const CORE_NPC_DETAILS: HardcodedModEntry = HardcodedModEntry {
    mod_id: IdStr::try_new_const(MOD_ID_NPC).unwrap(),
    source_id: SOURCE,
    mod_version: SemVer::V1,
    api_version: CURRENT_API_VER,
    license: LICENSE,
    name: "Prismatic Core: NPC",
    author: AUTHORS,
    credit: CREDIT,
    description: Some("Adds npcs/mobs/entities to the game."),
    icon: ICON,
    dependencies: &[
        // TODO: Block & chunk are needed for block interactions/collision, consider making these optional.
        // Required for block interactions/collision.
        CORE_BLOCK_DETAILS.as_hardcoded_dependency(true),
        // Required for block interactions/collision.
        CORE_CHUNK_DETAILS.as_hardcoded_dependency(true),
        // TODO: this is required to mark entities as belonging to a level, consider making this optional.
        // Required to allow entities to belong to a level.
        CORE_LEVEL_DETAILS.as_hardcoded_dependency(true),
    ],
    location: MOD_ID_NPC,
};

pub fn on_load(_context: &ModLoaderContext, _loading_mod: &LoadingMod, _bevy_app: &mut BevyApp) -> anyhow::Result<()> {
    Ok(())
}