//! Ecs types/functions tied directly to the modloader.

use std::sync::Arc;

use bevy_ecs::{resource::Resource, schedule::ScheduleLabel};
use hashbrown::HashMap;
use neoprismatic_proc_macro::Deref;

use crate::backend::modloader::{SharedLookupResult, entry::{ModDependency, ModEntry, ModLookupKey, VersionlessModLookupKey}};

/// Schedule run after all mods load stages have been called.
/// 
/// This will be called on the main world, then the render world.<br>
/// When this is run on the render world, all system params normally exclusive to [`Extract`](crate::backend::ecs::extract::Extract) will be available.
#[derive(ScheduleLabel, Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct ModLoadingCompleted;

/// Resource for looking up loaded mods from the ecs world.
#[derive(Resource, Clone, Default, Debug, Deref)]
#[component(immutable)]
pub struct SharedLoadedModEntries(pub Arc<LoadedModEntries>);

/// Entries of all mods currently loaded.
#[derive(Clone, Default, Debug)]
pub struct LoadedModEntries {
    pub full_lookup: HashMap<ModLookupKey, usize>,
    pub partial_lookup: HashMap<VersionlessModLookupKey, SharedLookupResult<usize>>,
    pub entries: Vec<ModEntry>,
}

impl LoadedModEntries {
    /// Returns the [`ModEntry`] associated with the given lookup key.
    pub fn lookup(&self, key: &ModLookupKey) -> Option<&ModEntry> {
        self.entries.get(*self.full_lookup.get(key)?)
    }

    /// Returns all [`ModEntry`]s associated with the given versionless lookup key.
    pub fn lookup_versionless(&self, key: &VersionlessModLookupKey) -> Option<SharedLookupResult<&ModEntry>> {
        Some(self.partial_lookup.get(key)?.filter_map(|index| self.entries.get(*index)))?
    }

    /// Returns true if a compatible version of the given dependency is loaded.
    pub fn is_dependency_loaded(&self, dependency: &ModDependency) -> bool {
        let Some(shared) = self.lookup_versionless(&dependency.versionless_lookup_key()) else {
            return false;
        };
        match shared {
            SharedLookupResult::Single(entry) => dependency.mod_version.is_compatible(entry.mod_version),
            SharedLookupResult::SharedId(items) => items.iter().any(|entry| dependency.mod_version.is_compatible(entry.mod_version)),
        }
    }

    /// Returns the highest compatible loaded version of the given dependency.
    pub fn get_newest_compatible_dependency(&self, dependency: &ModDependency) -> Option<&ModEntry> {
        match self.lookup_versionless(&dependency.versionless_lookup_key())? {
            SharedLookupResult::Single(entry) => if dependency.mod_version.is_compatible(entry.mod_version) { Some(entry) } else { None },
            SharedLookupResult::SharedId(items) => {
                let mut highest: Option<&ModEntry> = None;
                for entry in items {
                    if dependency.mod_version.is_compatible(entry.mod_version) && highest.is_none_or(|hv| hv.mod_version < entry.mod_version) {
                        highest = Some(entry);
                    }
                }
                highest
            },
        }
    }
}