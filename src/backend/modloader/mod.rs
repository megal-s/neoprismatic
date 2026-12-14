use std::{fmt::Display, fs::{self, File}, io::ErrorKind, path::PathBuf, sync::Arc};

use bevy_app::{App as BevyApp, AppLabel, SubApps};
use hashbrown::{HashMap, HashSet, hash_map::Entry};
use serde::{Deserialize, Serialize};
use serde_with::SerializeDisplay;

use crate::{backend::{ecs::{extract::run_schedule_in_render_world_with_extract, render::{InitializeAssets, RenderAppLabel}}, modloader::{ecs::{LoadedModEntries, ModLoadingCompleted, SharedLoadedModEntries}, entry::{ModDependency, ModEntry, ModLookupKey, VersionlessModLookupKey}}}, core_mods::{self, HARDCODED_MODS}};

pub mod entry;
pub mod ecs;

#[derive(Debug)]
pub struct ModLoader {
    pub mod_full_lookup: HashMap<ModLookupKey, usize>,
    pub mod_partial_lookup: HashMap<VersionlessModLookupKey, SharedLookupResult<usize>>,
    pub indexed_mods: Vec<ModEntry>,

    pub enabled_mods: Vec<usize>,
    pub loaded_mods: Vec<usize>,

    pub root_dir: PathBuf,
}

impl ModLoader {
    pub fn new(root_dir: PathBuf) -> ModLoader {
        // Ensure mods/modpacks directories exist.
        let mods_dir = root_dir.join("mods");
        if let Err(err) = match fs::create_dir(&mods_dir) {
            Ok(_) => Self::regenerate_hardcoded_mods(mods_dir),
            Err(err) if err.kind() == ErrorKind::AlreadyExists => Self::regenerate_hardcoded_mods(mods_dir),
            Err(err) => Err(err.into()),
        } {
            eprintln!("[ModLoader] Failed to regenerate hardcoded mod entries due to error: {err:?}");
        }
        let _ = fs::create_dir(root_dir.join("modpacks"));
        // Ensure enabled modlist exists, create modlist with core mods if it doesnt.
        let _ = File::create_new(root_dir.join("enabled.toml"));

        ModLoader {
            mod_full_lookup: HashMap::new(),
            mod_partial_lookup: HashMap::new(),
            indexed_mods: Vec::new(),

            enabled_mods: Vec::new(),
            loaded_mods: Vec::new(),

            root_dir,
        }
    }

    /// Regenerates all hardcoded mod files.
    pub fn regenerate_hardcoded_mods(mods_dir: PathBuf) -> anyhow::Result<()> {
        println!("[ModLoader] Regenerating hardcoded mods");
        for hardcoded_entry in HARDCODED_MODS {
            let entry_dir = mods_dir.join(hardcoded_entry.location);
            if let Err(err) = fs::create_dir(&entry_dir) && err.kind() != ErrorKind::AlreadyExists {
                return Err(err.into());
            }
            fs::write(entry_dir.join("details.toml"), toml::to_string_pretty(&ModEntry::from(hardcoded_entry))?)?;
        }
        Ok(())
    }

    /// Indexes all mods present in `root/mods/`, reading their details.toml file.
    pub fn index_mods(&mut self) -> anyhow::Result<()> {
        // TODO: protect against cyclic dependencies by preventing mods from being enabled in the case there are any.
        
        let mods_dir = self.root_dir.join("mods");
        let mods_folder = match fs::read_dir(&mods_dir) {
            Ok(folder) => folder,
            Err(err) if err.kind() == ErrorKind::NotFound => {
                let _ = fs::create_dir(mods_dir);

                self.mod_full_lookup = HashMap::new();
                self.mod_partial_lookup = HashMap::new();
                self.indexed_mods = Vec::new();
                return Ok(());
            },
            Err(err) => return Err(err.into()),
        };

        let mut full_id_lookup: HashMap<ModLookupKey, usize> = HashMap::new();
        let mut partial_id_lookup: HashMap<VersionlessModLookupKey, SharedLookupResult<usize>> = HashMap::new();
        let mut indexed_mods = Vec::new();

        let mut hardcoded_entry_file_names = HashSet::with_capacity(HARDCODED_MODS.len());
        for hardcoded_entry in HARDCODED_MODS {
            unsafe { hardcoded_entry_file_names.insert_unique_unchecked(hardcoded_entry.location.to_string()) };

            let mut entry = ModEntry::from(hardcoded_entry);
            entry.location = mods_dir.join(entry.location);

            let index = indexed_mods.len();
            unsafe { full_id_lookup.insert_unique_unchecked(entry.lookup_key(), index); }
            match partial_id_lookup.entry(entry.versionless_lookup_key()) {
                Entry::Occupied(mut occupied_entry) => { occupied_entry.get_mut().push(index); },
                Entry::Vacant(vacant_entry) => { vacant_entry.insert(SharedLookupResult::Single(index)); },
            };
            indexed_mods.push(entry);
        }

        for maybe_entry in mods_folder {
            let entry = maybe_entry?;
            if !entry.file_type()?.is_dir() {
                continue;
            }

            // Skip hardcoded entries.
            if let Some(folder_name) = entry.file_name().to_str() && hardcoded_entry_file_names.contains(folder_name) {
                continue;
            }

            let mod_path = entry.path();
            let mut mod_entry: ModEntry = match fs::read_to_string(mod_path.join("details.toml")) {
                Ok(details_toml) => {
                    match toml::from_str(&details_toml) {
                        Ok(me) => me,
                        Err(err) => {
                            match mod_path.file_name().and_then(|s| s.to_str()) {
                                Some(folder_name) => eprintln!("[ModLoader] Failed to index mod in \"mods/{folder_name}\" due to invalid details.toml: {err}"),
                                None => eprintln!("[ModLoader] Failed to index mod due to invalid details.toml: {err}"),
                            }
                            continue;
                        },
                    }
                },
                Err(err) => {
                    match mod_path.file_name().and_then(|s| s.to_str()) {
                        Some(folder_name) => eprintln!("[ModLoader] Failed to index mod in \"mods/{folder_name}\" due to missing details.toml: {err}"),
                        None => eprintln!("[ModLoader] Failed to index mod due to missing details.toml: {err}"),
                    }
                    continue;
                },
            };
            mod_entry.location = mod_path;

            match full_id_lookup.try_insert(mod_entry.lookup_key(), indexed_mods.len()) {
                Ok(index) => {
                    match partial_id_lookup.entry(mod_entry.versionless_lookup_key()) {
                        Entry::Occupied(mut occupied_entry) => { occupied_entry.get_mut().push(*index); },
                        Entry::Vacant(vacant_entry) => { vacant_entry.insert(SharedLookupResult::Single(*index)); },
                    };
                    indexed_mods.push(mod_entry);
                },
                Err(err) => {
                    let entry = indexed_mods.get(*err.entry.get()).ok_or(anyhow::anyhow!("full_id_lookup contains index that points to invalid/missing entry within indexed_mods"))?;
                    if !entry.hardcoded {
                        match mod_entry.location.file_name().and_then(|s| s.to_str()) {
                            Some(folder_name) => eprintln!("[ModLoader] Skipping duplicate mod {{ mod_id: \"{}\", source_id \"{}\", mod_version \"{}\" }} from \"mods/{folder_name}\"", mod_entry.mod_id, mod_entry.source_id, mod_entry.mod_version),
                            None => eprintln!("[ModLoader] Skipping duplicate mod {{ mod_id: \"{}\", source_id \"{}\", mod_version \"{}\" }}", mod_entry.mod_id, mod_entry.source_id, mod_entry.mod_version),
                        }
                    }
                },
            }
        }

        self.mod_full_lookup = full_id_lookup;
        self.mod_partial_lookup = partial_id_lookup;
        self.indexed_mods = indexed_mods;

        Ok(())
    }

    /// Enables all mods listed in enabled.toml.
    pub fn read_enabled_toml(&mut self) -> anyhow::Result<(Vec<ModLookupKey>, Vec<toml::de::Error>)> {
        let mut missing = Vec::new();
        
        let enabled_toml_path = self.root_dir.join("enabled.toml");
        let modlist: FlexibleModList = match fs::read_to_string(&enabled_toml_path) {
            Ok(file) => toml::from_str(&file)?,
            Err(err) if err.kind() == ErrorKind::NotFound => { 
                let _ = File::create_new(enabled_toml_path);
                return Ok((Vec::new(), Vec::new()));
            },
            Err(err) => { return Err(err.into()) },
        };
        
        self.enabled_mods.clear();
        let mut errors = Vec::new();
        for maybe_mod_lookup_key in modlist.mods {
            let mod_lookup_key = match maybe_mod_lookup_key.try_into::<ModLookupKey>() {
                Ok(mod_lookup_key) => mod_lookup_key,
                Err(err) => {
                    errors.push(err);
                    continue;
                },
            };
            
            match self.mod_full_lookup.get(&mod_lookup_key) {
                Some(index) => self.enabled_mods.push(*index),
                None => missing.push(mod_lookup_key),
            }
        }

        Ok((missing, errors))
    }

    /// Reloads all mods marked as enabled.
    pub fn load_mods(&mut self, bevy_app: &mut BevyApp) -> Result<(), ModLoadError> {
        if self.enabled_mods.is_empty() {
            println!("[ModLoader] Game with no content coming right up!");
            return Ok(());
        }

        let mut version_lookup: HashMap<VersionlessModLookupKey, SharedLookupResult<SemVer>> = HashMap::new();
        let mut loading_mods = Vec::new();
        let mut hardcoded_count = 0;
        for index in &self.enabled_mods {
            match self.indexed_mods.get(*index) {
                Some(entry) => {
                    match version_lookup.entry(entry.versionless_lookup_key()) {
                        Entry::Occupied(mut occupied_entry) => occupied_entry.get_mut().push(entry.mod_version),
                        Entry::Vacant(vacant_entry) => { vacant_entry.insert(SharedLookupResult::Single(entry.mod_version)); },
                    }
                    loading_mods.push(LoadingMod {
                        index: *index,
                        entry: entry.clone(),
                    });
                    hardcoded_count += entry.hardcoded as usize;
                },
                None => return Err(ModLoadError::MissingEnabledMod),
            }
        }

        let mut dependency_errors: HashMap<usize, (ModLookupKey, Vec<DependencyError>)> = HashMap::new();
        for loading_mod in &loading_mods {
            for dependency in loading_mod.entry.dependencies.iter().filter(|d| d.required) {
                match version_lookup.get(&dependency.versionless_lookup_key()) {
                    Some(loaded_version) if !loaded_version.any(|v| dependency.mod_version.is_compatible(*v)) => {
                        dependency_errors.entry(loading_mod.index).or_insert((loading_mod.entry.lookup_key(), Vec::new())).1.push(DependencyError::Version(dependency.clone(), loaded_version.clone()))
                    },
                    None => dependency_errors.entry(loading_mod.index).or_insert((loading_mod.entry.lookup_key(), Vec::new())).1.push(DependencyError::Missing(dependency.clone())),
                    _ => {},
                }
            }
        }
        if !dependency_errors.is_empty() {
            return Err(ModLoadError::DependencyErrors(dependency_errors));
        }

        // Sort so hardcoded mods are first.
        loading_mods.sort_by_key(|a| std::cmp::Reverse(a.entry.hardcoded));
        let mut context = ModLoaderContext {
            current_stage: 0,
            full_loading_mod_lookup: HashMap::with_capacity(self.enabled_mods.len()),
            partial_loading_mod_lookup: HashMap::with_capacity(version_lookup.len()),
            loading_mods,
        };

        for (i, loading_mod) in context.loading_mods.iter().enumerate() {
            unsafe { context.full_loading_mod_lookup.insert_unique_unchecked(loading_mod.entry.lookup_key(), i) };
            match context.partial_loading_mod_lookup.entry(loading_mod.entry.versionless_lookup_key()) {
                Entry::Occupied(mut occupied_entry) => occupied_entry.get_mut().push(i),
                Entry::Vacant(vacant_entry) => { vacant_entry.insert(SharedLookupResult::Single(i)); },
            };
        }

        let mut errors = HashMap::new();
        for loading_mod in (0..hardcoded_count).map(|i| context.loading_mods.get(i).unwrap()) {
            if let Err(err) = core_mods::on_load_early(&context, loading_mod, bevy_app) {
                errors.insert(loading_mod.index, (loading_mod.entry.lookup_key(), err));
            }
        }
        if !errors.is_empty() {
            return Err(ModLoadError::InitError(0, errors));
        }
        // TODO: load non hardcoded here

        for loading_mod in (0..hardcoded_count).map(|i| context.loading_mods.get(i).unwrap()) {
            if let Err(err) = core_mods::on_load(&context, loading_mod, bevy_app) {
                errors.insert(loading_mod.index, (loading_mod.entry.lookup_key(), err));
            }
        }
        if !errors.is_empty() {
            return Err(ModLoadError::InitError(1, errors));
        }
        // TODO: load non hardcoded here

        for loading_mod in (0..hardcoded_count).map(|i| context.loading_mods.get(i).unwrap()) {
            if let Err(err) = core_mods::on_load_late(&context, loading_mod, bevy_app) {
                errors.insert(loading_mod.index, (loading_mod.entry.lookup_key(), err));
            }
        }
        if !errors.is_empty() {
            return Err(ModLoadError::InitError(2, errors));
        }
        // TODO: load non hardcoded here

        self.loaded_mods = context.loading_mods.iter().map(|loading| loading.index).collect();
        let mut loaded_mod_entries = LoadedModEntries { 
            full_lookup: HashMap::with_capacity(self.loaded_mods.len()), 
            partial_lookup: HashMap::new(), 
            entries: context.loading_mods.into_iter().map(|loading| loading.entry).collect(), 
        };
        loaded_mod_entries.entries.iter().enumerate().for_each(|(index, entry)| {
            loaded_mod_entries.full_lookup.insert(entry.lookup_key(), index);
            match loaded_mod_entries.partial_lookup.entry(entry.versionless_lookup_key()) {
                Entry::Occupied(mut occupied_entry) => occupied_entry.get_mut().push(index),
                Entry::Vacant(vacant_entry) => { vacant_entry.insert(SharedLookupResult::Single(index)); },
            }
        });
        let shared_loaded_mod_entries = SharedLoadedModEntries(Arc::new(loaded_mod_entries));

        let SubApps { main, sub_apps } = bevy_app.sub_apps_mut();
        main.insert_resource(shared_loaded_mod_entries.clone());
        main.world_mut().run_schedule(ModLoadingCompleted);
        match sub_apps.get_mut(&RenderAppLabel.intern()) {
            Some(render_app) => {
                render_app.insert_resource(shared_loaded_mod_entries);
                run_schedule_in_render_world_with_extract(main.world_mut(), render_app.world_mut(), ModLoadingCompleted);

                main.world_mut().run_schedule(InitializeAssets);
                run_schedule_in_render_world_with_extract(main.world_mut(), render_app.world_mut(), InitializeAssets);
            },
            None => {
                main.world_mut().run_schedule(InitializeAssets);
            },
        }
        
        Ok(())
    }
}

#[derive(Debug)]
pub struct ModLoaderContext {
    pub current_stage: u32,

    pub full_loading_mod_lookup: HashMap<ModLookupKey, usize>,
    pub partial_loading_mod_lookup: HashMap<VersionlessModLookupKey, SharedLookupResult<usize>>,
    pub loading_mods: Vec<LoadingMod>,
}

#[derive(Debug)]
pub struct LoadingMod {
    /// Index of the mod within the modloader.
    index: usize,
    /// Entry tied to this mod.
    pub entry: ModEntry,
}

/// TODO: add output with thiserror
#[derive(Debug)]
pub enum ModLoadError {
    MissingEnabledMod,
    DependencyErrors(HashMap<usize, (ModLookupKey, Vec<DependencyError>)>),
    InitError(u32, HashMap<usize, (ModLookupKey, anyhow::Error)>),
}

#[derive(Debug)]
pub enum DependencyError {
    Missing(ModDependency),
    Version(ModDependency, SharedLookupResult<SemVer>),
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct ModList {
    // TODO: allow mod list to specify explicit load order.
    #[serde(default)] 
    pub mods: Vec<ModLookupKey>
}

#[derive(Deserialize, Clone, Debug)]
pub struct FlexibleModList {
    #[serde(default)]
    pub mods: Vec<toml::Value>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum SharedLookupResult<T> {
    Single(T),
    SharedId(Vec<T>),
}

impl<T> SharedLookupResult<T> {
    /// Pushes a value, converting this to `SharedId` if it was previously `Single`.
    pub fn push(&mut self, value: T) where T: Copy {
        match self {
            Self::Single(first) => *self = Self::SharedId(vec![*first, value]),
            Self::SharedId(items) => items.push(value),
        }
    }

    /// True if any values return true.
    pub fn any<F: Fn(&T) -> bool>(&self, condition: F) -> bool
    where T: Copy {
        match self {
            Self::Single(value) => condition(value),
            Self::SharedId(items) => items.iter().any(condition),
        }
    }

    /// Maps values held by this result.
    pub fn map<U, F: FnMut(&T) -> U>(&self, mut func: F) -> SharedLookupResult<U> {
        match self {
            Self::Single(value) => SharedLookupResult::Single(func(value)),
            Self::SharedId(items) => SharedLookupResult::SharedId(items.iter().map(func).collect()),
        }
    }

    /// Filters and maps values held by this result.
    /// 
    /// In the case that no values remain this will return None.
    pub fn filter_map<U, F: FnMut(&T) -> Option<U>>(&self, mut func: F) -> Option<SharedLookupResult<U>> {
        match self {
            Self::Single(value) => Some(SharedLookupResult::Single(func(value)?)),
            Self::SharedId(items) => {
                let filtered: Vec<U> = items.iter().filter_map(func).collect();
                match filtered.len() {
                    0 => None,
                    // TODO: there's probably a better way of getting the first element out of this vector.
                    1 => Some(SharedLookupResult::Single(filtered.into_iter().next().unwrap())),
                    _ => Some(SharedLookupResult::SharedId(filtered)),
                }
            },
        }
    }
}

#[derive(SerializeDisplay, Deserialize, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Debug)]
#[serde(try_from = "String")]
pub struct SemVer(pub u32, pub u32, pub u32);

impl SemVer {
    /// 0.0.0
    pub const V0: Self = Self(0, 0, 0);
    /// 1.0.0
    pub const V1: Self = Self(1, 0, 0);
    /// 2.0.0
    pub const V2: Self = Self(2, 0, 0);
}

impl SemVer {
    /// `other` is compatible if it has an equal **major** version and either:
    /// - A greater **minor** version with any **patch** number.
    /// - An equal **minor** version with an equal or greater **patch** number.
    pub fn is_compatible(self, other: Self) -> bool {
        self.0 == other.0 && (self.1 < other.1 || (self.1 == other.1 && self.2 <= other.2)) 
    }
}

impl Display for SemVer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

impl TryFrom<String> for SemVer {
    type Error = anyhow::Error;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        let str_parts = value.split('.').collect::<Vec<_>>();
        if str_parts.len() != 3 {
            return Err(anyhow::anyhow!("SemVer must only have 3 parts"));
        }
        let mut num_parts = [0, 0, 0];
        for (i, part) in str_parts.iter().enumerate() {
            num_parts[i] = part.parse::<u32>()?;
        }
        Ok(SemVer(num_parts[0], num_parts[1], num_parts[2]))
    }
}