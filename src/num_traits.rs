//! Traits and types to make number types more generic.

use std::num::NonZero;

use glam::{BVec2, BVec3, BVec3A, BVec4, BVec4A, DVec2, DVec3, DVec4, I8Vec2, I8Vec3, I8Vec4, I16Vec2, I16Vec3, I16Vec4, I64Vec2, I64Vec3, I64Vec4, ISizeVec2, ISizeVec3, ISizeVec4, IVec2, IVec3, IVec4, U8Vec2, U8Vec3, U8Vec4, U16Vec2, U16Vec3, U16Vec4, U64Vec2, U64Vec3, U64Vec4, USizeVec2, USizeVec3, USizeVec4, UVec2, UVec3, UVec4, Vec2, Vec3, Vec3A, Vec4};

/// Trait containing a single constant representing 0.
pub trait Zero {
    /// Zero value.
    const ZERO: Self;
}

/// Trait containing a single constant representing 1.
pub trait One {
    /// One value.
    const ONE: Self;
}

/// Trait containing a single constant representing -1.
pub trait NegOne {
    /// Negative one value.
    const NEG_ONE: Self;
}

/// Trait containing a two constants representing the minimum and maximum values for a type.
pub trait MinMax {
    /// Minimum possible value.
    const MIN: Self;
    /// Maximum possible value.
    const MAX: Self;
}

macro_rules! impl_prim {
    ($target:ty) => {
        impl Zero for $target {
            const ZERO: Self = 0 as $target;
        }
        impl One for $target {
            const ONE: Self = 1 as $target;
        }
        impl MinMax for $target {
            const MIN: Self = <$target>::MIN;
            const MAX: Self = <$target>::MAX;
        }
    };
    (-$target:ty) => {
        impl_prim!($target);
        impl NegOne for $target {
            const NEG_ONE: Self = -1 as $target;
        }
    };
}

// Boolean
impl Zero for bool {
    /// Zero value (false).
    const ZERO: Self = false;
}

impl One for bool {
    /// One value (true).
    const ONE: Self = true;
}

impl MinMax for bool {
    const MIN: Self = false;
    const MAX: Self = true;
}

// Unsinged int
impl_prim!(u8);
impl_prim!(u16);
impl_prim!(u32);
impl_prim!(u64);
impl_prim!(u128);
impl_prim!(usize);

// Singed int
impl_prim!(-i8);
impl_prim!(-i16);
impl_prim!(-i32);
impl_prim!(-i64);
impl_prim!(-i128);
impl_prim!(-isize);

// Floating point
impl_prim!(-f32);
impl_prim!(-f64);

macro_rules! impl_nonzero {
    ($target:ty) => {
        impl One for NonZero<$target> {
            const ONE: Self = Self::new(<$target as One>::ONE).unwrap();
        }
        impl MinMax for NonZero<$target> {
            const MIN: Self = Self::new(<$target as One>::ONE).unwrap();
            const MAX: Self = Self::new(<$target as MinMax>::MAX).unwrap();
        }
    };
    (-$target:ty) => {
        impl One for NonZero<$target> {
            const ONE: Self = Self::new(<$target as One>::ONE).unwrap();
        }
        impl NegOne for NonZero<$target> {
            const NEG_ONE: Self = Self::new(<$target as NegOne>::NEG_ONE).unwrap();
        }
        impl MinMax for NonZero<$target> {
            const MIN: Self = Self::new(<$target as MinMax>::MIN).unwrap();
            const MAX: Self = Self::new(<$target as MinMax>::MAX).unwrap();
        }
    };
}

// Unsinged int
impl_nonzero!(u8);
impl_nonzero!(u16);
impl_nonzero!(u32);
impl_nonzero!(u64);
impl_nonzero!(u128);
impl_nonzero!(usize);

// Singed int
impl_nonzero!(-i8);
impl_nonzero!(-i16);
impl_nonzero!(-i32);
impl_nonzero!(-i64);
impl_nonzero!(-i128);
impl_nonzero!(-isize);

macro_rules! impl_bvec {
    ($target:ty, $($field_name:ident),+) => {
        impl Zero for $target {
            /// Vector where all components are 0 (false).
            const ZERO: Self = <$target>::FALSE;
        }
        impl One for $target {
            /// Vector where all components are 1 (true).
            const ONE: Self = <$target>::TRUE;
        }
        impl MinMax for $target {
            const MIN: Self = <$target>::FALSE;
            const MAX: Self = <$target>::TRUE;
        }
    };
}

// Boolean vectors
impl_bvec!(BVec2, x, y);
impl_bvec!(BVec3, x, y, z);
impl_bvec!(BVec3A, x, y, z);
impl_bvec!(BVec4, x, y, z, w);
impl_bvec!(BVec4A, x, y, z, w);

macro_rules! impl_vec {
    ($target:ty, $($field_name:ident: $field_type:ty),+) => {
        impl Zero for $target {
            /// Vector where all components are 0.
            const ZERO: Self = <$target>::ZERO;
        }
        impl One for $target {
            /// Vector where all components are 1.
            const ONE: Self = <$target>::ONE;
        }
        impl MinMax for $target {
            const MIN: Self = <$target>::MIN;
            const MAX: Self = <$target>::MAX;
        }
    };
    (-$target:ty, $($field_name:ident: $field_type:ty),+) => {
        impl_vec!($target, $($field_name: $field_type),+);
        impl NegOne for $target {
            const NEG_ONE: Self = <$target>::NEG_ONE;
        }
    };
}

// Unsigned vectors
impl_vec!(U8Vec2, x: u8, y: u8);
impl_vec!(U8Vec3, x: u8, y: u8, z: u8);
impl_vec!(U8Vec4, x: u8, y: u8, z: u8, w: u8);
impl_vec!(U16Vec2, x: u16, y: u16);
impl_vec!(U16Vec3, x: u16, y: u16, z: u16);
impl_vec!(U16Vec4, x: u16, y: u16, z: u16, w: u16);
impl_vec!(UVec2, x: u32, y: u32);
impl_vec!(UVec3, x: u32, y: u32, z: u32);
impl_vec!(UVec4, x: u32, y: u32, z: u32, w: u32);
impl_vec!(U64Vec2, x: u64, y: u64);
impl_vec!(U64Vec3, x: u64, y: u64, z: u64);
impl_vec!(U64Vec4, x: u64, y: u64, z: u64, w: u64);
impl_vec!(USizeVec2, x: usize, y: usize);
impl_vec!(USizeVec3, x: usize, y: usize, z: usize);
impl_vec!(USizeVec4, x: usize, y: usize, z: usize, w: usize);

// Signed vectors
impl_vec!(-I8Vec2, x: i8, y: i8);
impl_vec!(-I8Vec3, x: i8, y: i8, z: i8);
impl_vec!(-I8Vec4, x: i8, y: i8, z: i8, w: i8);
impl_vec!(-I16Vec2, x: i16, y: i16);
impl_vec!(-I16Vec3, x: i16, y: i16, z: i16);
impl_vec!(-I16Vec4, x: i16, y: i16, z: i16, w: i16);
impl_vec!(-IVec2, x: i32, y: i32);
impl_vec!(-IVec3, x: i32, y: i32, z: i32);
impl_vec!(-IVec4, x: i32, y: i32, z: i32, w: i32);
impl_vec!(-I64Vec2, x: i64, y: i64);
impl_vec!(-I64Vec3, x: i64, y: i64, z: i64);
impl_vec!(-I64Vec4, x: i64, y: i64, z: i64, w: i64);
impl_vec!(-ISizeVec2, x: isize, y: isize);
impl_vec!(-ISizeVec3, x: isize, y: isize, z: isize);
impl_vec!(-ISizeVec4, x: isize, y: isize, z: isize, w: isize);

// Floating point vectors
impl_vec!(-Vec2, x: f32, y: f32);
impl_vec!(-Vec3, x: f32, y: f32, z: f32);
impl_vec!(-Vec3A, x: f32, y: f32, z: f32);
impl_vec!(-Vec4, x: f32, y: f32, z: f32, w: f32);
impl_vec!(-DVec2, x: f64, y: f64);
impl_vec!(-DVec3, x: f64, y: f64, z: f64);
impl_vec!(-DVec4, x: f64, y: f64, z: f64, w: f64);