use std::sync::{Arc, atomic::{AtomicU64, Ordering}};

use bevy_app::App as BevyApp;
use bevy_ecs::{component::Component, entity::Entity, schedule::IntoScheduleConfigs};
use neoprismatic_proc_macro::{Deref, DerefMut};

use crate::{backend::{ecs::render::{InitializeAssets, ReloadAssets, RenderAppLabel}, identifier::{IdStr, NamespacedString}, modloader::{LoadingMod, ModLoaderContext, SemVer, entry::HardcodedModEntry}}, core_mods::{AUTHORS, CREDIT, CURRENT_API_VER, ICON, LICENSE, MOD_ID_BLOCK, SOURCE, block::render::{BlockModelLookup, BlockQuadBindGroup, BlockTextureBindGroup, BlockTextureLookup, ReloadBlockAssets, SharedBlockModelLookup, SharedBlockQuadStore, read_block_models, read_mod_block_textures}}};

pub mod render;

pub const CORE_BLOCK_DETAILS: HardcodedModEntry = HardcodedModEntry {
    mod_id: IdStr::try_new_const(MOD_ID_BLOCK).unwrap(),
    source_id: SOURCE,
    mod_version: SemVer::V1,
    api_version: CURRENT_API_VER,
    license: LICENSE,
    name: "Prismatic Core: Block",
    author: AUTHORS,
    credit: CREDIT,
    description: Some("Adds block functionality to the game."),
    icon: ICON,
    dependencies: &[],
    location: MOD_ID_BLOCK,
};

pub fn on_load(_context: &ModLoaderContext, _loading_mod: &LoadingMod, bevy_app: &mut BevyApp) -> anyhow::Result<()> {
    bevy_app
        .init_resource::<SharedBlockQuadStore>()
        .init_resource::<SharedBlockModelLookup>()
        .sub_app_mut(RenderAppLabel)
            .init_resource::<BlockQuadBindGroup>()
            .init_resource::<BlockTextureLookup>()
            .init_resource::<BlockTextureBindGroup>()
            .add_systems(InitializeAssets, (
                read_mod_block_textures.in_set(ReloadBlockAssets::ReadTextures),
                read_block_models.in_set(ReloadBlockAssets::ReadModels).after(ReloadBlockAssets::ReadTextures),
            ))
            .add_systems(ReloadAssets, (
                read_mod_block_textures.in_set(ReloadBlockAssets::ReadTextures),
                read_block_models.in_set(ReloadBlockAssets::ReadModels).after(ReloadBlockAssets::ReadTextures),
            ));
    
    Ok(())
}

/// Wrapper type used to indicate an entity is used as a specific block's state.
/// 
/// This should be used for per block modifications, though this entity may still be shared between blocks.
/// 
/// The number of times this state is used within the world can be read via the [`BlockStateRefCount`] component.
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Deref)]
pub struct BlockStateEntity(pub Entity);

/// Wrapper type used to indicate an entity is used as a block base.
/// 
/// This should generally not be mutated, as doing so will modify all other blocks using the same base.
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Deref)]
pub struct BlockBaseEntity(pub Entity);

#[derive(Debug)]
pub struct BlockEntry {
    /// State of this block.
    state: Option<BlockState>,
    /// Base entity used for this block.
    /// 
    /// This should generally not be mutated, as doing so will modify all other blocks using the same base.
    pub base_entity: BlockBaseEntity,
}

impl BlockEntry {
    /// Creates a new [`BlockEntry`] with the given base and no state.
    pub fn new_with_base(base_entity: BlockBaseEntity) -> Self {
        Self {
            state: None,
            base_entity,
        }
    }

    /// Adds `amount` to this's block state reference count.
    /// 
    /// # Safety
    /// 
    /// Must be correct such that the current count plus the added amount match exactly how many uses this's [`BlockState`] has.
    pub unsafe fn add_state_ref(&self, amount: u64) {
        if let Some(state) = self.state.as_ref() {
            state.ref_count.fetch_add(amount, Ordering::SeqCst);
        }
    }

    /// Subtracts `amount` from this's block state reference count.
    /// 
    /// # Safety
    /// 
    /// Must be correct such that the current count minus the subtracted amount match exactly how many uses this's [`BlockState`] has.
    pub unsafe fn sub_state_ref(&self, amount: u64) {
        if let Some(state) = self.state.as_ref() {
            state.ref_count.fetch_sub(amount, Ordering::SeqCst);
        }
    }
}

// TODO: create method for creating a deep clone of the entity held by this state.
#[derive(Debug)]
pub struct BlockState {
    #[expect(unused, reason = "Yet to actually setup block states")]
    /// Entity with this state's data.
    entity: BlockStateEntity,
    /// Number of instances of this entity that exist.
    /// 
    /// This should also be present on the entity via [`BlockStateRefCount`].
    ref_count: Arc<AtomicU64>,
}

/// Component that tracks the number of times a blocks tied to this block state. 
#[derive(Component, Debug)]
#[component(immutable)]
pub struct BlockStateRefCount(Arc<AtomicU64>);

impl BlockStateRefCount {
    /// Returns the number of times this blockstate is used.
    pub fn read(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

/// Marker component that indicates a block is used as a block base.
#[derive(Component, Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct BlockBase;

/// Component that tells the mesher what block model to draw for this block.
#[derive(Component, Clone, PartialEq, Eq, Hash, Debug, Deref, DerefMut)]
pub struct BlockModelTarget(pub NamespacedString);

impl Default for BlockModelTarget {
    fn default() -> Self {
        Self(BlockModelLookup::GENERIC_PATH.into())
    }
}