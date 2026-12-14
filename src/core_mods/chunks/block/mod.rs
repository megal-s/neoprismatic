use bevy_ecs::{component::Component, entity::Entity};
use neoprismatic_proc_macro::{Deref, DerefMut};

use crate::{backend::identifier::NamespacedString, core_mods::chunks::block::render::BlockModelLookup};

pub mod render;

/// Wrapper type used to indicate an entity is used as a specific block's state.
/// 
/// This should be used for per block modifications, though .
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Deref)]
pub struct BlockStateEntity(pub Entity);

/// Wrapper type used to indicate an entity is used as a block base.
/// 
/// Unlike [`BlockBaseEntity`] this should NOT be shared between chunks.
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Deref)]
pub struct BlockBaseEntity(pub Entity);

#[derive(Debug)]
pub struct BlockEntry {
    pub state_entity: Option<BlockStateEntity>,
    pub base_entity: BlockBaseEntity,
}

/// Marker component that indicates a block is used as a block base.
/// 
/// Mutating components an entity with this component will likely share those changes to all other blocks using this base. 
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