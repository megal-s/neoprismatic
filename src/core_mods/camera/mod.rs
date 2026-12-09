use crate::{backend::{identifier::IdStr, modloader::{SemVer, entry::HardcodedModEntry}}, core_mods::{AUTHORS, CREDIT, CURRENT_API_VER, ICON, LICENSE, MOD_ID_CAMERA, SOURCE}};

pub const CORE_CAMERA_DETAILS: HardcodedModEntry = HardcodedModEntry {
    mod_id: IdStr::try_new_const(MOD_ID_CAMERA).unwrap(),
    source_id: SOURCE,
    mod_version: SemVer::V1,
    api_version: CURRENT_API_VER,
    license: LICENSE,
    name: "Prismatic Core: Camera",
    author: AUTHORS,
    credit: CREDIT,
    description: Some("Adds controllable and attachable cameras to the game."),
    icon: ICON,
    dependencies: &[],
    location: MOD_ID_CAMERA,
};