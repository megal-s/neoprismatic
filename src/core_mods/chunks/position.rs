use std::{fmt, ops::{Add, AddAssign, Div, DivAssign, Mul, MulAssign, Sub, SubAssign}};

use glam::{IVec3, UVec3, Vec3, Vec3A};
use neoprismatic_proc_macro::{Deref, DerefMut};

use crate::{core_mods::chunks::{LENGTH, LENGTH_CU, LENGTH_SQ}, num_traits::{MinMax, NegOne, One, Zero}};

macro_rules! pos_math {
    ($target:ty) => {
        impl Add for $target {
            type Output = Self;

            fn add(self, rhs: Self) -> Self::Output {
                Self(self.0 + rhs.0)
            }
        }
        impl Sub for $target {
            type Output = Self;

            fn sub(self, rhs: Self) -> Self::Output {
                Self(self.0 - rhs.0)
            }
        }
        impl Mul for $target {
            type Output = Self;

            fn mul(self, rhs: Self) -> Self::Output {
                Self(self.0 * rhs.0)
            }
        }
        impl Div for $target {
            type Output = Self;

            fn div(self, rhs: Self) -> Self::Output {
                Self(self.0 / rhs.0)
            }
        }
        impl AddAssign for $target {
            fn add_assign(&mut self, rhs: Self) {
                self.0 += rhs.0;
            }
        }
        impl SubAssign for $target {
            fn sub_assign(&mut self, rhs: Self) {
                self.0 -= rhs.0;
            }
        }
        impl MulAssign for $target {
            fn mul_assign(&mut self, rhs: Self) {
                self.0 *= rhs.0;
            }
        }
        impl DivAssign for $target {
            fn div_assign(&mut self, rhs: Self) {
                self.0 /= rhs.0;
            }
        }
    };
    ($target:ty, $rhs:ty) => {
        impl Add<$rhs> for $target {
            type Output = Self;

            fn add(self, rhs: $rhs) -> Self::Output {
                Self(self.0 + rhs)
            }
        }
        impl Sub<$rhs> for $target {
            type Output = Self;

            fn sub(self, rhs: $rhs) -> Self::Output {
                Self(self.0 - rhs)
            }
        }
        impl Mul<$rhs> for $target {
            type Output = Self;

            fn mul(self, rhs: $rhs) -> Self::Output {
                Self(self.0 * rhs)
            }
        }
        impl Div<$rhs> for $target {
            type Output = Self;

            fn div(self, rhs: $rhs) -> Self::Output {
                Self(self.0 / rhs)
            }
        }
        impl AddAssign<$rhs> for $target {
            fn add_assign(&mut self, rhs: $rhs) {
                self.0 += rhs;
            }
        }
        impl SubAssign<$rhs> for $target {
            fn sub_assign(&mut self, rhs: $rhs) {
                self.0 -= rhs;
            }
        }
        impl MulAssign<$rhs> for $target {
            fn mul_assign(&mut self, rhs: $rhs) {
                self.0 *= rhs;
            }
        }
        impl DivAssign<$rhs> for $target {
            fn div_assign(&mut self, rhs: $rhs) {
                self.0 /= rhs;
            }
        }
    }
}

/// Position of a chunk within the world.
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug, Deref, DerefMut)]
pub struct ChunkPosition(pub IVec3);

impl ChunkPosition {
    /// Returns the equivalent [`BlockPosition`].
    pub fn to_block_position(self) -> BlockPosition {
        BlockPosition::from(self)
    }
    
    /// Converts a [`BlockPosition`] vector component to a [`ChunkPosition`] vector component. 
    pub fn from_block_component(x: i32) -> i32 {
        x.div_euclid(LENGTH as i32)
    }
}

impl NegOne for ChunkPosition {
    const NEG_ONE: Self = Self(IVec3::NEG_ONE);
}

impl Zero for ChunkPosition {
    const ZERO: Self = Self(IVec3::ZERO);
}

impl One for ChunkPosition {
    const ONE: Self = Self(IVec3::ONE);
}

impl MinMax for ChunkPosition {
    const MIN: Self = Self(IVec3::MIN);
    const MAX: Self = Self(IVec3::MAX);
}

impl From<IVec3> for ChunkPosition {
    fn from(value: IVec3) -> Self {
        Self(value)
    }
}

impl From<ChunkPosition> for IVec3 {
    fn from(value: ChunkPosition) -> Self {
        value.0
    }
}

impl From<BlockPosition> for ChunkPosition {
    fn from(value: BlockPosition) -> Self {
        Self(value.div_euclid(IVec3::splat(LENGTH as i32)))
    }
}

impl fmt::Display for ChunkPosition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

pos_math!(ChunkPosition);
pos_math!(ChunkPosition, IVec3);
pos_math!(ChunkPosition, i32);

/// Position of a block within the world.
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug, Deref, DerefMut)]
pub struct BlockPosition(pub IVec3);

impl BlockPosition {
    /// Converts this into a [`ChunkPosition`].
    pub fn to_chunk_position(self) -> ChunkPosition {
        ChunkPosition::from(self)
    }
    
    /// Converts a [`ChunkPosition`] vector component to a [`BlockPosition`] vector component. 
    pub fn from_chunk_component(x: i32) -> i32 {
        x * LENGTH as i32
    }
}

impl NegOne for BlockPosition {
    const NEG_ONE: Self = Self(IVec3::NEG_ONE);
}

impl Zero for BlockPosition {
    const ZERO: Self = Self(IVec3::ZERO);
}

impl One for BlockPosition {
    const ONE: Self = Self(IVec3::ONE);
}

impl MinMax for BlockPosition {
    const MIN: Self = Self(IVec3::MIN);
    const MAX: Self = Self(IVec3::MAX);
}

impl From<IVec3> for BlockPosition {
    fn from(value: IVec3) -> Self {
        Self(value)
    }
}

impl From<BlockPosition> for IVec3 {
    fn from(value: BlockPosition) -> Self {
        value.0
    }
}

impl From<Vec3> for BlockPosition {
    fn from(value: Vec3) -> Self {
        Self(value.floor().as_ivec3())
    }
}

impl From<BlockPosition> for Vec3 {
    fn from(value: BlockPosition) -> Self {
        value.as_vec3()
    }
}

impl From<Vec3A> for BlockPosition {
    fn from(value: Vec3A) -> Self {
        Self(value.floor().as_ivec3())
    }
}

impl From<BlockPosition> for Vec3A {
    fn from(value: BlockPosition) -> Self {
        value.as_vec3a()
    }
}

impl From<ChunkPosition> for BlockPosition {
    fn from(value: ChunkPosition) -> Self {
        Self(value.0 * LENGTH as i32)
    }
}

impl From<ContainedBlockPosition> for BlockPosition {
    fn from(value: ContainedBlockPosition) -> Self {
        Self(value.0.as_ivec3())
    }
}

impl fmt::Display for BlockPosition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

pos_math!(BlockPosition);
pos_math!(BlockPosition, IVec3);
pos_math!(BlockPosition, i32);

/// Position of a block within a chunk.
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug, Deref)]
pub struct ContainedBlockPosition(UVec3);

impl ContainedBlockPosition {
    /// Max value any vector component can be (exclusive).
    /// 
    /// Also see [`LENGTH`].
    pub const COMPONENT_MAX: u32 = LENGTH as u32;
    
    /// Creates a new instance.
    /// 
    /// # Safety
    /// 
    /// All vector components must less than [`COMPONENT_MAX`](Self::COMPONENT_MAX).
    pub const unsafe fn new(position: UVec3) -> Self {
        Self(position)
    }

    /// Attempts to create a new instance, returns some if all vector components are less than [`COMPONENT_MAX`](Self::COMPONENT_MAX).
    pub const fn try_new(position: UVec3) -> Option<Self> {
        if position.x < Self::COMPONENT_MAX
        && position.y < Self::COMPONENT_MAX
        && position.z < Self::COMPONENT_MAX {
            Some(Self(position))
        }
        else { None }
    }

    /// Creates a new instance, wrapping each vector component above or equal to [`COMPONENT_MAX`](Self::COMPONENT_MAX).
    pub const fn new_wrapped(position: UVec3) -> Self {
        Self(UVec3::new(
            position.x % Self::COMPONENT_MAX, 
            position.y % Self::COMPONENT_MAX, 
            position.z % Self::COMPONENT_MAX,
        ))
    }

    /// Returns the vector this is wrapped around.
    pub const fn get(self) -> UVec3 {
        self.0
    }

    /// Returns a mutable reference to the vector this is wrapped around.
    /// 
    /// # Safety
    /// 
    /// You must ensure all vector components are less than [`COMPONENT_MAX`](Self::COMPONENT_MAX).
    pub unsafe fn get_mut(&mut self) -> &mut UVec3 {
        &mut self.0
    }
    
    /// Returns the block position this points to relative to the given chunk position.
    pub fn to_block_position_relative(self, chunk_position: ChunkPosition) -> BlockPosition {
        BlockPosition(BlockPosition::from(chunk_position.0).0 + self.0.as_ivec3())
    }

    /// Converts a [`BlockPosition`] vector component to a [`ContainedBlockPosition`] vector component, wrapping when outside the range <code>0..[COMPONENT_MAX](Self::COMPONENT_MAX)</code>. 
    pub fn from_block_component_wrapped(x: i32) -> u32 {
        let b = x % Self::COMPONENT_MAX as i32;
        (if b < 0 { b + (Self::COMPONENT_MAX as i32) } else { b }) as u32
    }
}

impl Zero for ContainedBlockPosition {
    const ZERO: Self = Self::try_new(UVec3::ZERO).unwrap();
}

impl One for ContainedBlockPosition {
    const ONE: Self = Self::try_new(UVec3::ONE).unwrap();
}

impl MinMax for ContainedBlockPosition {
    const MIN: Self = Self::ZERO;
    const MAX: Self = Self::try_new(UVec3::splat(Self::COMPONENT_MAX - 1)).unwrap();
}

impl From<BlockPosition> for ContainedBlockPosition {
    fn from(value: BlockPosition) -> Self {
        let position = UVec3::new(
            Self::from_block_component_wrapped(value.x),
            Self::from_block_component_wrapped(value.y),
            Self::from_block_component_wrapped(value.z),
        );
        // Safe as from_block_component_wrapped always returns a valid component.
        unsafe { Self::new(position) }
    }
}

impl From<UVec3> for ContainedBlockPosition {
    fn from(value: UVec3) -> Self {
        Self::new_wrapped(value)
    }
}

impl From<ContainedBlockPosition> for UVec3 {
    fn from(value: ContainedBlockPosition) -> Self {
        value.0
    }
}

impl From<ChunkBlockIndex> for ContainedBlockPosition {
    fn from(value: ChunkBlockIndex) -> Self {
        // Safe as ChunkBlockIndex is a 1D equivalent of ContainedBlockPosition and thus shouldn't exceed what it allows.
        unsafe { Self::new(value.into()) }
    }
}

impl fmt::Display for ContainedBlockPosition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Index of a block within a chunk.
/// 
/// This is functionally a packed [`ContainedBlockPosition`], though stored in `XZY` order.
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Debug, Deref)]
pub struct ChunkBlockIndex(u64);

impl ChunkBlockIndex {
    /// Maximum index this can hold (exclusive).
    /// 
    /// Also see [`LENGTH_CU`].
    pub const MAX_INDEX: u64 = LENGTH_CU as u64;

    /// Number of bits needed for each vector component of the index.
    pub const COMPONENT_BITS: u64 = (LENGTH - 1).bit_width() as u64;
    /// Bitmask the same size as [`COMPONENT_BITS`](Self::COMPONENT_BITS).
    pub const COMPONENT_MASK: u64 = (1 << Self::COMPONENT_BITS) - 1;

    /// Creates a new instance.
    /// 
    /// # Safety
    /// 
    /// Index must be less than [`MAX_INDEX`](Self::MAX_INDEX).
    pub const unsafe fn new(index: u64) -> Self {
        Self(index)
    }
    
    /// Attempts to create a new instance, returns some if index is less than [`MAX_INDEX`](Self::MAX_INDEX).
    pub const fn try_new(index: u64) -> Option<Self> {
        if index < Self::MAX_INDEX { Some(Self(index)) } else { None }
    }
    
    /// Creates a new instance, wrapping the index if equal or over [`MAX_INDEX`](Self::MAX_INDEX).
    pub const fn new_wrapped(index: u64) -> Self {
        Self(index % Self::MAX_INDEX)
    }

    /// Returns the usize this is wrapped around.
    pub const fn get(self) -> u64 {
        self.0
    }

    /// Returns a mutable reference to the usize this is wrapped around.
    /// 
    /// # Safety
    /// 
    /// You must ensure that the returned value remains less than [`MAX_INDEX`](Self::MAX_INDEX).
    pub unsafe fn get_mut(&mut self) -> &mut u64 {
        &mut self.0
    }

    /// Returns the x vector component packed into this index.
    pub fn get_x(self) -> u32 {
        (self.0 & Self::COMPONENT_MASK) as u32
    }

    /// Returns the y vector component packed into this index.
    pub fn get_y(self) -> u32 {
        ((self.0 >> (Self::COMPONENT_BITS * 2)) & Self::COMPONENT_MASK) as u32
    }

    /// Returns the z vector component packed into this index.
    pub fn get_z(self) -> u32 {
        ((self.0 >> Self::COMPONENT_BITS) & Self::COMPONENT_MASK) as u32
    }

    /// Converts a [`ContainedBlockPosition`] vector x component into a packed [`ChunkBlockIndex`] vector component.
    pub fn component_from_contained_block_component_x(x: u32) -> u64 {
        x as u64 & Self::COMPONENT_MASK
    }

    /// Converts a [`ContainedBlockPosition`] vector y component into a packed [`ChunkBlockIndex`] vector component.
    pub fn component_from_contained_block_component_y(y: u32) -> u64 {
        (y as u64 & Self::COMPONENT_MASK) * (LENGTH_SQ as u64)
    }
    
    /// Converts a [`ContainedBlockPosition`] vector z component into a packed [`ChunkBlockIndex`] vector component.
    pub fn component_from_contained_block_component_z(z: u32) -> u64 {
        (z as u64 & Self::COMPONENT_MASK) * (LENGTH as u64)
    }
}

impl Zero for ChunkBlockIndex {
    const ZERO: Self = Self::try_new(0).unwrap();
}

impl One for ChunkBlockIndex {
    const ONE: Self = Self::try_new(1).unwrap();
}

impl MinMax for ChunkBlockIndex {
    const MIN: Self = Self::ZERO;
    const MAX: Self = Self::try_new(Self::MAX_INDEX - 1).unwrap();
}

impl From<u64> for ChunkBlockIndex {
    fn from(value: u64) -> Self {
        Self::new_wrapped(value)
    }
}

impl From<ChunkBlockIndex> for u64 {
    fn from(value: ChunkBlockIndex) -> Self {
        value.0
    }
}

impl From<ContainedBlockPosition> for ChunkBlockIndex {
    fn from(value: ContainedBlockPosition) -> Self {
        let index = Self::component_from_contained_block_component_x(value.x)
            + Self::component_from_contained_block_component_y(value.y)
            + Self::component_from_contained_block_component_z(value.z);
        // Safe as component_from_contained_block_component_x/y/z always add up to at most `MAX_INDEX - 1`.
        unsafe { ChunkBlockIndex::new(index) }
    }
}

impl From<UVec3> for ChunkBlockIndex {
    fn from(value: UVec3) -> Self {
        // Will effectively saturate if above `MAX_INDEX`.
        let index = Self::component_from_contained_block_component_x(value.x)
            + Self::component_from_contained_block_component_y(value.y)
            + Self::component_from_contained_block_component_z(value.z);
        // Safe as component_from_contained_block_component_x/y/z always add up to at most `MAX_INDEX - 1`.
        unsafe { ChunkBlockIndex::new(index) }
    }
}

impl From<ChunkBlockIndex> for UVec3 {
    fn from(value: ChunkBlockIndex) -> Self {
        Self::new(
            value.get_x(), 
            value.get_y(), 
            value.get_z(),
        )
    }
}

impl fmt::Display for ChunkBlockIndex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}