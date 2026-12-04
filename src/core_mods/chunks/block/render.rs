use std::{ops::Range, sync::Arc};

use bevy_ecs::resource::Resource;
use glam::Vec3;
use hashbrown::HashMap;
use neoprismatic_proc_macro::Deref;

use crate::{axis::UAxisFlags, backend::identifier::{Id, IdRef}, core_mods::chunks, eq_float::EqFloat};

#[derive(Debug)]
pub struct BlockRenderData {
    /// Index pointing to a block model within [`BlockModelLookup`].
    pub block_model_index: Option<u32>,
}

#[derive(Resource, Default, Debug, Deref)]
pub struct SharedBlockQuadStore(pub Arc<BlockQuadStore>);

#[derive(Default, Clone, Debug, Deref)]
pub struct BlockQuadStore(pub Vec<BlockModelQuad>);

#[derive(Resource, Default, Debug, Deref)]
pub struct SharedBlockUVStore(pub Arc<BlockQuadStore>);

#[derive(Default, Clone, Debug, Deref)]
pub struct BlockUVStore(pub Vec<()>);

#[derive(Resource, Default, Debug, Deref)]
pub struct SharedBlockModelLookup(pub Arc<BlockModelLookup>);

#[derive(Default, Clone, Debug)]
pub struct BlockModelLookup {
    pub alias: HashMap<Id, usize>,
    pub entries: Vec<BlockModel>,
}

impl BlockModelLookup {
    pub const MISSING: IdRef<'static> = IdRef::try_new_const(chunks::MOD_ID_CHUNKS, "missing").unwrap();
    
    pub fn lookup(&self, id: &Id) -> Option<&BlockModel> {
        self.entries.get(*self.alias.get(id)?)
    }
}

#[derive(Clone, Debug)]
pub struct BlockModel {
    /// Parts to draw for this model.
    /// 
    /// Faces must be ordered as follows to render correctly;
    /// ```
    /// [
    ///     +Y, -Y, // Up,    Down
    ///     +X, -X, // East,  West
    ///     +Z, -Z, // South, North
    ///     Unaligned, // Faces not aligned on any of the 6 axes.
    /// ]
    /// ```
    pub parts: Vec<BlockModelPart>,
    /// Indices at which to advance to the next face (exclusive).
    /// 
    /// Ordered the same as [`parts`](Self::parts), though `Unaligned` faces dont have an 
    /// end index and will instead just use the length of `parts`.
    pub face_end_indices: [u16; 6],
}

impl BlockModel {
    /// Returns the start and end indices of parts to render for the given face.
    pub fn get_part_indices(&self, face: usize) -> Range<usize> {
        Range {
            start: if face == 0 { 0 } else { self.face_end_indices[face - 1] } as usize, 
            end: if face == 6 { self.parts.len() as u16 } else { self.face_end_indices[face] } as usize
        }
    }
}

#[derive(Clone, Debug)]
pub struct BlockModelPart {
    /// What layer to draw this part on.
    pub layer: BlockModelLayer,
    /// Whether to cull the backface of this part.
    pub cull_backface: bool,
    /// Index pointing to the quad used for this part within [`BlockQuadStore`].
    pub quad_index: u32,
    /// Index pointing to the uv used for this part within [`BlockUVStore`]. 
    pub uv_index: u32,
}

/// Dictates which layer models are drawn to.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Debug)]
pub enum BlockModelLayer {
    /// No transparency, transparent pixels will be ignored.
    #[default]
    Opaque,
    /// Binary transparency, transparent pixels are discarded while drawing.
    Cutout,
    /// Full transparency, transparent pixels are blended with pixels behind them.
    Transparent,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct BlockModelQuad {
    /// What axes we can greedy mesh on for this quad.
    pub greedy_mesh_axes: UAxisFlags,
    /// Vertices of this quad.
    pub vertices: [EqFloat<Vec3>; 4],
    /// Normal of this quad.
    pub normal: EqFloat<Vec3>,
}