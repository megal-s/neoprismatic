use crate::{backend::{identifier::IdStr, modloader::{SemVer, entry::HardcodedModEntry}}, core_mods::{AUTHORS, CREDIT, CURRENT_API_VER, ICON, LICENSE, MOD_ID_PLAYER, SOURCE, camera::CORE_CAMERA_DETAILS}};

pub const CORE_PLAYER_DETAILS: HardcodedModEntry = HardcodedModEntry {
    mod_id: IdStr::try_new_const(MOD_ID_PLAYER).unwrap(),
    source_id: SOURCE,
    mod_version: SemVer::V1,
    api_version: CURRENT_API_VER,
    license: LICENSE,
    name: "Prismatic Core: Player",
    author: AUTHORS,
    credit: CREDIT,
    description: Some("Adds a playable character to the game."),
    icon: ICON,
    dependencies: &[
        CORE_CAMERA_DETAILS.as_hardcoded_dependency(false),
    ],
    location: MOD_ID_PLAYER,
};