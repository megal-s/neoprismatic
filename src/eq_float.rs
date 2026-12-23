//! Wrapper type for floating point numbers that makes them `Eq` and `Hash` by treating all values as equal.

use std::hash::{Hash, Hasher};

use glam::{DVec2, DVec3, DVec4, Vec2, Vec3, Vec3A, Vec4};
use neoprismatic_proc_macro::{Deref, DerefMut};

use crate::physics::aabb::AABB;

/// Floating point type that implements `Eq` and `Hash` by treating all NaN values as equal.
#[repr(transparent)]
#[derive(Clone, Default, Debug, Deref, DerefMut)]
pub struct EqFloat<T>(pub T);

impl<T: Copy> Copy for EqFloat<T> {}

impl<T> From<T> for EqFloat<T> {
    fn from(value: T) -> Self {
        Self(value)
    }
}

macro_rules! impl_float {
    ($target:ty, $nan_bits:literal) => {
        impl PartialEq for EqFloat<$target> {
            fn eq(&self, other: &Self) -> bool {
                self.is_nan() && other.is_nan() || self.0 == other.0
            }
        }

        impl Hash for EqFloat<$target> {
            fn hash<H: Hasher>(&self, state: &mut H) {
                let bits = if self.0.is_nan() {
                    $nan_bits
                }
                else {
                    (self.0 + 0.).to_bits()
                };
                bits.hash(state);
            }
        }

        impl Eq for EqFloat<$target> {}
    };
}

macro_rules! impl_wrapper {
    ($target:ty, $($field:ident),+) => {
        impl PartialEq for EqFloat<$target> {
            fn eq(&self, other: &Self) -> bool {
                $(EqFloat(self.$field) == EqFloat(other.$field)) && +
            }
        }

        impl Hash for EqFloat<$target> {
            fn hash<H: Hasher>(&self, state: &mut H) {
                $(EqFloat(self.$field).hash(state));+;
            }
        }

        impl Eq for EqFloat<$target> {}
    };
}

// Floating point
impl_float!(f32, 0x7fc00000);
impl_float!(f64, 0x7ff8000000000000);

// Vectors
impl_wrapper!(Vec2, x, y);
impl_wrapper!(Vec3, x, y, z);
impl_wrapper!(Vec3A, x, y, z);
impl_wrapper!(Vec4, x, y, z, w);
impl_wrapper!(DVec2, x, y);
impl_wrapper!(DVec3, x, y, z);
impl_wrapper!(DVec4, x, y, z, w);

impl_wrapper!(AABB, min, max);