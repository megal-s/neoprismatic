use crate::{backend::{identifier::IdStr, modloader::{SemVer, entry::HardcodedModEntry}}, core_mods::{AUTHORS, CREDIT, CURRENT_API_VER, ICON, LICENSE, SOURCE}};

pub const CORE_CHUNKS_DETAILS: HardcodedModEntry = HardcodedModEntry {
    mod_id: IdStr::try_new_const("prismatic_core_chunks").unwrap(),
    source_id: SOURCE,
    mod_version: SemVer::V1,
    api_version: CURRENT_API_VER,
    license: LICENSE,
    name: "Prismatic Core: Chunks",
    author: AUTHORS,
    credit: CREDIT,
    description: Some("Adds chunk block functionality to the game."),
    icon: ICON,
    dependencies: &[],
    location: "prismatic_core_chunks",
};