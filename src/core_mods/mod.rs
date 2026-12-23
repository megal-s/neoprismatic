use crate::{backend::{identifier::IdStr, modloader::{LoadingMod, ModLoaderContext, SemVer, entry::{HardcodedModEntry, HardcodedModLookupKey}}}, core_mods::{block::CORE_BLOCK_DETAILS, camera::CORE_CAMERA_DETAILS, chunk::CORE_CHUNK_DETAILS, debug::DEBUG_DETAILS, level::CORE_LEVEL_DETAILS, npc::CORE_NPC_DETAILS, player::CORE_PLAYER_DETAILS}};

use bevy_app::App as BevyApp;

pub mod block;
pub mod camera;
pub mod chunk;
pub mod debug;
pub mod level;
pub mod npc;
pub mod player;

/// Current version of the modding api.
pub const CURRENT_API_VER: SemVer = SemVer::V0;
/// Source used for official/hardcoded mods.
pub const SOURCE: &str = "dev.megal";
// TODO: decide on a default license
/// License used for official/hardcoded mods.
pub const LICENSE: Option<&'static str> = Some("placeholder/undecided");
/// Author(s) involved in creating the official/hardcoded mods.
pub const AUTHORS: Option<&'static str> = Some("Megal");
/// Credit shared across all official/hardcoded mods.
pub const CREDIT: Option<&'static str> = None;
/// Icon filename used used for official/hardcoded mods.
pub const ICON: Option<&'static str> = Some("icon.png");

pub const MOD_ID_CORE: &str = "prismatic_core";

pub const MOD_ID_BLOCK: &str = "prismatic_core_block";
pub const MOD_ID_CAMERA: &str = "prismatic_core_camera";
pub const MOD_ID_CHUNK: &str = "prismatic_core_chunk";
pub const MOD_ID_LEVEL: &str = "prismatic_core_level";
pub const MOD_ID_NPC: &str = "prismatic_core_npc";
pub const MOD_ID_PLAYER: &str = "prismatic_core_player";

pub const MOD_ID_DEBUG: &str = "debug";

/// All hardcoded mods.
pub const HARDCODED_MODS: [HardcodedModEntry<'static>; 8] = [
    CORE_DETAILS,

    CORE_BLOCK_DETAILS,
    CORE_CAMERA_DETAILS,
    CORE_CHUNK_DETAILS,
    CORE_LEVEL_DETAILS,
    CORE_NPC_DETAILS,
    CORE_PLAYER_DETAILS,

    DEBUG_DETAILS,
];

/// Default "vanilla" experience.
pub const VANILLA_MODS: [HardcodedModLookupKey<'static>; 7] = [
    CORE_DETAILS.as_hardcoded_lookup_key(),

    CORE_BLOCK_DETAILS.as_hardcoded_lookup_key(),
    CORE_CAMERA_DETAILS.as_hardcoded_lookup_key(),
    CORE_CHUNK_DETAILS.as_hardcoded_lookup_key(),
    CORE_LEVEL_DETAILS.as_hardcoded_lookup_key(),
    CORE_NPC_DETAILS.as_hardcoded_lookup_key(),
    CORE_PLAYER_DETAILS.as_hardcoded_lookup_key(),
];

/// Bare minimum mods to still have a playable experience.
pub const MINIMAL_MODS: [HardcodedModLookupKey<'static>; 7] = [
    CORE_DETAILS.as_hardcoded_lookup_key(),

    CORE_BLOCK_DETAILS.as_hardcoded_lookup_key(),
    CORE_CAMERA_DETAILS.as_hardcoded_lookup_key(),
    CORE_CHUNK_DETAILS.as_hardcoded_lookup_key(),
    CORE_LEVEL_DETAILS.as_hardcoded_lookup_key(),
    CORE_NPC_DETAILS.as_hardcoded_lookup_key(),
    CORE_PLAYER_DETAILS.as_hardcoded_lookup_key(),
];

pub const CORE_DETAILS: HardcodedModEntry = HardcodedModEntry {
    mod_id: IdStr::try_new_const(MOD_ID_CORE).unwrap(),
    source_id: SOURCE,
    // Update this if *any* of the core mods are updated.
    mod_version: SemVer::V1,
    api_version: CURRENT_API_VER,
    license: LICENSE,
    name: "Prismatic Core",
    author: AUTHORS,
    credit: CREDIT,
    description: Some("Collection of all core prismatic modules for ease of use."),
    icon: ICON,
    // Do not include debug mod.
    dependencies: &[
        CORE_CAMERA_DETAILS.as_hardcoded_dependency(true),
        CORE_CHUNK_DETAILS.as_hardcoded_dependency(true),
        CORE_PLAYER_DETAILS.as_hardcoded_dependency(true),
    ],
    location: MOD_ID_CORE,
};

/// Called before any mods have run `on_load`.
pub fn on_load_early(_context: &ModLoaderContext, loading_mod: &LoadingMod, _bevy_app: &mut BevyApp) -> anyhow::Result<()> {
    // Validate source and api version.
    if loading_mod.entry.source_id != SOURCE {
        return Err(anyhow::anyhow!("invalid core mod source, expected {SOURCE} but found {}", loading_mod.entry.source_id));
    }
    if loading_mod.entry.api_version != CURRENT_API_VER {
        return Err(anyhow::anyhow!("invalid coremod api version, expected current api version {CURRENT_API_VER} but found {}", loading_mod.entry.api_version));
    }
    
    #[expect(clippy::match_single_binding, reason = "unfinished")]
    match loading_mod.entry.lookup_key().mod_id.as_str() {
        // MOD_ID_CORE => { Ok(()) },
        _ => Ok(())
    }
}

/// Called when this mod is loaded.
pub fn on_load(context: &ModLoaderContext, loading_mod: &LoadingMod, bevy_app: &mut BevyApp) -> anyhow::Result<()> {
    match loading_mod.entry.lookup_key().mod_id.as_str() {
        MOD_ID_BLOCK => block::on_load(context, loading_mod, bevy_app),
        MOD_ID_CAMERA => camera::on_load(context, loading_mod, bevy_app),
        MOD_ID_CHUNK => chunk::on_load(context, loading_mod, bevy_app),
        MOD_ID_LEVEL => level::on_load(context, loading_mod, bevy_app),
        MOD_ID_NPC => npc::on_load(context, loading_mod, bevy_app),
        MOD_ID_PLAYER => player::on_load(context, loading_mod, bevy_app),

        MOD_ID_DEBUG => debug::on_load(context, loading_mod, bevy_app),
        _ => Ok(())
    }
}

/// Called after all mods have run `on_load`.
pub fn on_load_late(_context: &ModLoaderContext, loading_mod: &LoadingMod, _bevy_app: &mut BevyApp) -> anyhow::Result<()> {
    #[expect(clippy::match_single_binding, reason = "unfinished")]
    match loading_mod.entry.lookup_key().mod_id.as_str() {
        // MOD_ID_CORE => { Ok(()) },
        _ => Ok(())
    }
}

/// Called before any mods have run `on_unload`. 
pub fn pre_unload(_context: &ModLoaderContext, loading_mod: &LoadingMod, _bevy_app: &mut BevyApp) -> anyhow::Result<()> {
    #[expect(clippy::match_single_binding, reason = "unfinished")]
    match loading_mod.entry.lookup_key().mod_id.as_str() {
        // MOD_ID_CORE => { Ok(()) },
        _ => Ok(())
    }
}

/// Function to handle unloading all core mods.
pub fn on_unload(_context: &ModLoaderContext, loading_mod: &LoadingMod, _bevy_app: &mut BevyApp) -> anyhow::Result<()> {
    #[expect(clippy::match_single_binding, reason = "unfinished")]
    match loading_mod.entry.lookup_key().mod_id.as_str() {
        // MOD_ID_CORE => { Ok(()) },
        _ => Ok(())
    }
}