use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::backend::{identifier::{IdStr, IdString}, modloader::SemVer};

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct ModEntry {
    /// String id used to lookup/identify this mod.
    pub mod_id: IdString,
    /// String used to uniquely identify this mod from others that may share the same id.
    pub source_id: String,
    /// Mod version.
    pub mod_version: SemVer,
    /// Api version.
    pub api_version: SemVer,
    /// License applied to this mod.
    pub license: Option<String>,
    /// Display name shown to users.
    pub name: String,
    /// Author(s) who created this mod.
    pub author: Option<String>,
    /// Additional credit.
    pub credit: Option<String>,
    /// Mod description.
    pub description: Option<String>,
    /// Path to the image displayed for this mod.
    pub icon: Option<String>,
    /// Mods that this mod requires to function.
    #[serde(default)]
    pub dependencies: Vec<ModDependency>,
    /// Actual location of this mod on the user's system.
    #[serde(skip)]
    pub location: PathBuf,
    /// Whether this mod is hardcoded.
    #[serde(skip)]
    pub hardcoded: bool,
}

impl ModEntry {
    /// Creates a lookup key that will point to this entry.
    pub fn lookup_key(&self) -> ModLookupKey {
        ModLookupKey {
            mod_id: self.mod_id.clone(),
            source_id: self.source_id.clone(),
            mod_version: self.mod_version,
        }
    }

    /// Creates a versionless lookup key that will point to this entry.
    pub fn versionless_lookup_key(&self) -> VersionlessModLookupKey {
        VersionlessModLookupKey {
            mod_id: self.mod_id.clone(),
            source_id: self.source_id.clone(),
        }
    }

    /// Creates a dependency that will point to this entry.
    pub fn as_dependency(&self, required: bool) -> ModDependency {
        ModDependency { 
            required, 
            mod_id: self.mod_id.clone(),
            source_id: self.source_id.clone(),
            mod_version: self.mod_version,
        }
    }
}

impl From<HardcodedModEntry<'_>> for ModEntry {
    fn from(value: HardcodedModEntry<'_>) -> Self {
        Self {
            mod_id: value.mod_id.to_id_string(),
            source_id: value.source_id.to_string(),
            mod_version: value.mod_version,
            api_version: value.api_version,
            license: value.license.map(str::to_string),
            name: value.name.to_string(),
            author: value.author.map(str::to_string),
            credit: value.credit.map(str::to_string),
            description: value.description.map(str::to_string),
            icon: value.icon.map(str::to_string),
            dependencies: value.dependencies.iter().map(HardcodedModDependency::as_non_hardcoded).collect(),
            location: value.location.into(),
            hardcoded: true,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Hash, Debug)]
pub struct ModDependency {
    /// Whether this dependency is required for the dependant to run. 
    pub required: bool,
    pub mod_id: IdString,
    pub source_id: String,
    /// Minimum compatible mod version.
    /// 
    /// A valid enabled mod must have an equal **major** version and either:
    /// - A greater **minor** version with any **patch** number.
    /// - An equal **minor** version with an equal or greater **patch** number.
    pub mod_version: SemVer,
}

impl ModDependency {
    /// Creates a lookup key that will point to this entry.
    pub fn lookup_key(&self) -> ModLookupKey {
        ModLookupKey {
            mod_id: self.mod_id.clone(),
            source_id: self.source_id.clone(),
            mod_version: self.mod_version,
        }
    }

    /// Creates a versionless lookup key that will point to this entry.
    pub fn versionless_lookup_key(&self) -> VersionlessModLookupKey {
        VersionlessModLookupKey {
            mod_id: self.mod_id.clone(),
            source_id: self.source_id.clone(),
        }
    }
}

impl From<HardcodedModDependency<'_>> for ModDependency {
    fn from(value: HardcodedModDependency<'_>) -> Self {
        Self {
            required: value.required,
            mod_id: value.mod_id.to_id_string(),
            source_id: value.source_id.to_string(),
            mod_version: value.mod_version,
        }
    }
}

// TODO: fmt::display impl
/// Lookup key that points to a specific version of a mod.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Hash, Debug)]
pub struct ModLookupKey {
    pub mod_id: IdString,
    pub source_id: String,
    pub mod_version: SemVer,
}

impl ModLookupKey {
    /// Creates a dependency that points to the same entry this key does.
    pub fn as_dependency(&self, required: bool) -> ModDependency {
        ModDependency { 
            required, 
            mod_id: self.mod_id.clone(),
            source_id: self.source_id.clone(),
            mod_version: self.mod_version,
        }
    }
}

impl From<ModEntry> for ModLookupKey {
    fn from(value: ModEntry) -> Self {
        Self {
            mod_id: value.mod_id,
            source_id: value.source_id,
            mod_version: value.mod_version,
        }
    }
}

impl From<HardcodedModEntry<'_>> for ModLookupKey {
    fn from(value: HardcodedModEntry<'_>) -> Self {
        Self {
            mod_id: value.mod_id.to_id_string(),
            source_id: value.source_id.to_string(),
            mod_version: value.mod_version,
        }
    }
}

impl From<HardcodedModLookupKey<'_>> for ModLookupKey {
    fn from(value: HardcodedModLookupKey<'_>) -> Self {
        Self {
            mod_id: value.mod_id.to_id_string(),
            source_id: value.source_id.to_string(),
            mod_version: value.mod_version,
        }
    }
}

impl From<ModDependency> for ModLookupKey {
    fn from(value: ModDependency) -> Self {
        Self {
            mod_id: value.mod_id,
            source_id: value.source_id,
            mod_version: value.mod_version,
        }
    }
}

impl From<HardcodedModDependency<'_>> for ModLookupKey {
    fn from(value: HardcodedModDependency<'_>) -> Self {
        Self {
            mod_id: value.mod_id.to_id_string(),
            source_id: value.source_id.to_string(),
            mod_version: value.mod_version,
        }
    }
}

// TODO: fmt::display impl
/// Lookup key that points to all versions of a mod.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct VersionlessModLookupKey {
    pub mod_id: IdString,
    pub source_id: String,
}

impl From<ModEntry> for VersionlessModLookupKey {
    fn from(value: ModEntry) -> Self {
        Self {
            mod_id: value.mod_id,
            source_id: value.source_id,
        }
    }
}

impl From<HardcodedModEntry<'_>> for VersionlessModLookupKey {
    fn from(value: HardcodedModEntry<'_>) -> Self {
        Self {
            mod_id: value.mod_id.to_id_string(),
            source_id: value.source_id.to_string(),
        }
    }
}

impl From<HardcodedModLookupKey<'_>> for VersionlessModLookupKey {
    fn from(value: HardcodedModLookupKey<'_>) -> Self {
        Self {
            mod_id: value.mod_id.to_id_string(),
            source_id: value.source_id.to_string(),
        }
    }
}

impl From<ModDependency> for VersionlessModLookupKey {
    fn from(value: ModDependency) -> Self {
        Self {
            mod_id: value.mod_id,
            source_id: value.source_id,
        }
    }
}

impl From<HardcodedModDependency<'_>> for VersionlessModLookupKey {
    fn from(value: HardcodedModDependency<'_>) -> Self {
        Self {
            mod_id: value.mod_id.to_id_string(),
            source_id: value.source_id.to_string(),
        }
    }
}

impl From<ModLookupKey> for VersionlessModLookupKey {
    fn from(value: ModLookupKey) -> Self {
        Self {
            mod_id: value.mod_id,
            source_id: value.source_id,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct HardcodedModEntry<'a> {
    /// String id used to lookup/identify this mod.
    pub mod_id: IdStr<'a>,
    /// String used to uniquely identify this mod from others that may share the same id.
    pub source_id: &'a str,
    /// Mod version.
    pub mod_version: SemVer,
    /// Api version.
    pub api_version: SemVer,
    /// License applied to this mod.
    pub license: Option<&'a str>,
    /// Display name shown to users.
    pub name: &'a str,
    /// Author(s) who created this mod.
    pub author: Option<&'a str>,
    /// Additional credit.
    pub credit: Option<&'a str>,
    /// Mod description.
    pub description: Option<&'a str>,
    /// Path to the image displayed for this mod.
    pub icon: Option<&'a str>,
    /// Mods that this mod requires to function.
    pub dependencies: &'a [HardcodedModDependency<'a>],
    /// Location of this mod on the user's system, relative to the mods folder.
    pub location: &'a str,
}

impl HardcodedModEntry<'_> {
    /// Creates a lookup key that will point to this entry.
    pub fn lookup_key(&self) -> ModLookupKey {
        ModLookupKey {
            mod_id: self.mod_id.to_id_string(),
            source_id: self.source_id.to_string(),
            mod_version: self.mod_version,
        }
    }

    /// Creates a versionless lookup key that will point to this entry.
    pub fn versionless_lookup_key(&self) -> VersionlessModLookupKey {
        VersionlessModLookupKey {
            mod_id: self.mod_id.to_id_string(),
            source_id: self.source_id.to_string(),
        }
    }
    
    /// Creates a dependency that will point to this entry.
    pub fn as_dependency(&self, required: bool) -> ModDependency {
        ModDependency { 
            required, 
            mod_id: self.mod_id.to_id_string(),
            source_id: self.source_id.to_string(),
            mod_version: self.mod_version,
        }
    }

    /// Creates a hardcoded lookup key that will point to this entry.
    pub const fn as_hardcoded_lookup_key(&self) -> HardcodedModLookupKey<'_> {
        HardcodedModLookupKey { 
            mod_id: self.mod_id,
            source_id: self.source_id,
            mod_version: self.mod_version,
        }
    }
    
    /// Creates a hardcoded dependency that will point to this entry.
    pub const fn as_hardcoded_dependency(&self, required: bool) -> HardcodedModDependency<'_> {
        HardcodedModDependency { 
            required, 
            mod_id: self.mod_id,
            source_id: self.source_id,
            mod_version: self.mod_version,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct HardcodedModDependency<'a> {
    /// Whether this dependency is required for the dependant to run. 
    pub required: bool,
    pub mod_id: IdStr<'a>,
    pub source_id: &'a str,
    pub mod_version: SemVer
}

impl HardcodedModDependency<'_> {
    pub fn as_non_hardcoded(&self) -> ModDependency {
        ModDependency { 
            required: self.required,
            mod_id: self.mod_id.to_id_string(),
            source_id: self.source_id.to_string(),
            mod_version: self.mod_version,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct HardcodedModLookupKey<'a> {
    pub mod_id: IdStr<'a>,
    pub source_id: &'a str,
    pub mod_version: SemVer,
}

impl HardcodedModLookupKey<'_> {
    /// Creates a dependency that will point to where this entry points.
    pub fn as_dependency(&self, required: bool) -> ModDependency {
        ModDependency { 
            required, 
            mod_id: self.mod_id.to_id_string(),
            source_id: self.source_id.to_string(),
            mod_version: self.mod_version,
        }
    }
    
    /// Creates a hardcoded dependency that will point to where this entry points.
    pub const fn as_hardcoded_dependency(&self, required: bool) -> HardcodedModDependency<'_> {
        HardcodedModDependency { 
            required, 
            mod_id: self.mod_id,
            source_id: self.source_id,
            mod_version: self.mod_version,
        }
    }
}

impl<'a> From<HardcodedModEntry<'a>> for HardcodedModLookupKey<'a> {
    fn from(value: HardcodedModEntry<'a>) -> Self {
        Self {
            mod_id: value.mod_id,
            source_id: value.source_id,
            mod_version: value.mod_version,
        }
    }
}

impl<'a> From<HardcodedModDependency<'a>> for HardcodedModLookupKey<'a> {
    fn from(value: HardcodedModDependency<'a>) -> Self {
        Self {
            mod_id: value.mod_id,
            source_id: value.source_id,
            mod_version: value.mod_version,
        }
    }
}