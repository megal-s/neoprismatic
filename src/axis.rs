//! Axis enum types.

use std::ops::{Add, AddAssign, Sub, SubAssign};

use bytemuck::{Pod, Zeroable};
use glam::{BVec3, BVec3A, DVec3, I8Vec3, I16Vec3, I64Vec3, ISizeVec3, IVec3, U8Vec3, U16Vec3, U64Vec3, USizeVec3, UVec3, Vec3, Vec3A};

macro_rules! uaxis_into {
    (fn $func_name:ident -> $target:ty $(, $prefix:ident)?) => {
        pastey::paste! {
            impl UAxis {
                #[doc = concat!("Returns the [`", stringify!($target), "`] unit vector pointing positive along this axis")]
                pub const fn [<$func_name _pos>](self) -> $target {
                    match self {
                        Self::X => <$target>::X,
                        Self::Y => <$target>::Y,
                        Self::Z => <$target>::Z,
                    }
                }

                #[doc = concat!("Returns the [`", stringify!($target), "`] unit vector pointing negative along this axis")]
                pub const fn [<$func_name _neg>](self) -> $target {
                    match self {
                        Self::X => <$target>::[<$($prefix)? X>],
                        Self::Y => <$target>::[<$($prefix)? Y>],
                        Self::Z => <$target>::[<$($prefix)? Z>],
                    }
                }
            }
        }
    };
    (fn $func_name:ident -> $target:ty) => {
        impl UAxis {
            #[doc = concat!("Returns the [`", stringify!($target), "`] unit vector pointing along this axis")]
            pub const fn $func_name(self) -> $target {
                match self {
                    Self::X => <$target>::X,
                    Self::Y => <$target>::Y,
                    Self::Z => <$target>::Z,
                }
            }
        }

        impl From<UAxis> for $target {
            fn from(value: UAxis) -> Self {
                value.$func_name()
            }
        }
    };
}

/// 3D unsigned axis.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum UAxis {
    /// X, East & West.
    X,
    /// Y, Up & Down.
    Y,
    /// Z, North & South.
    Z,
}

impl UAxis {
    /// Returns an arary of `[X, Y, Z]`.
    pub const fn xyz() -> [Self; 3] {
        [Self::X, Self::Y, Self::Z]
    }

    /// Returns an arary of `[Y, X, Z]`.
    pub const fn yxz() -> [Self; 3] {
        [Self::Y, Self::X, Self::Z]
    }

    /// Returns this as its positively signed equivalent.
    pub const fn to_signed_pos(self) -> IAxis {
        match self {
            Self::X => IAxis::X,
            Self::Y => IAxis::Y,
            Self::Z => IAxis::Z,
        }
    }

    /// Returns this as its negatively signed equivalent.
    pub const fn to_signed_neg(self) -> IAxis {
        match self {
            Self::X => IAxis::NegX,
            Self::Y => IAxis::NegY,
            Self::Z => IAxis::NegZ,
        }
    }

    /// Returns the [`UAxisFlags`] flag corresponding to this axis.
    pub const fn to_flag(self) -> UAxisFlags {
        match self {
            Self::X => UAxisFlags::X,
            Self::Y => UAxisFlags::Y,
            Self::Z => UAxisFlags::Z,
        }
    }

    // Boolean vectors
    /// Returns a [`BVec3`] with this axis set to true. 
    pub const fn to_bvec3(self) -> BVec3 {
        match self {
            Self::X => BVec3::new(true, false, false),
            Self::Y => BVec3::new(false, true, false),
            Self::Z => BVec3::new(false, false, true),
        }
    }

    /// Returns a [`BVec3A`] with this axis set to true.
    pub const fn to_bvec3a(self) -> BVec3A {
        match self {
            Self::X => BVec3A::new(true, false, false),
            Self::Y => BVec3A::new(false, true, false),
            Self::Z => BVec3A::new(false, false, true),
        }
    }
}

// Unsigned vectors
uaxis_into!(fn to_u8vec3 -> U8Vec3);
uaxis_into!(fn to_u16vec3 -> U16Vec3);
uaxis_into!(fn to_uvec3 -> UVec3);
uaxis_into!(fn to_u64vec3 -> U64Vec3);
uaxis_into!(fn to_usizevec3 -> USizeVec3);

// Signed vectors
uaxis_into!(fn to_i8vec3 -> I8Vec3, NEG_);
uaxis_into!(fn to_i16vec3 -> I16Vec3, NEG_);
uaxis_into!(fn to_ivec3 -> IVec3, NEG_);
uaxis_into!(fn to_i64vec3 -> I64Vec3, NEG_);
uaxis_into!(fn to_isizevec3 -> ISizeVec3, NEG_);

// Floating point vectors
uaxis_into!(fn to_vec3 -> Vec3, NEG_);
uaxis_into!(fn to_vec3a -> Vec3A, NEG_);
uaxis_into!(fn to_dvec3 -> DVec3, NEG_);

impl From<UAxis> for BVec3 {
    fn from(value: UAxis) -> Self {
        value.to_bvec3()
    }
}

impl From<UAxis> for BVec3A {
    fn from(value: UAxis) -> Self {
        value.to_bvec3a()
    }
}

impl From<UAxis> for UAxisFlags {
    fn from(value: UAxis) -> Self {
        value.to_flag()
    }
}

macro_rules! iaxis_into {
    (fn $func_name:ident -> $target:ty) => {
        impl IAxis {
            #[doc = concat!("Returns the [`", stringify!($target), "`] unit vector pointing along this axis")]
            pub const fn $func_name(self) -> $target {
                match self {
                    Self::X => <$target>::X,
                    Self::NegX => <$target>::NEG_X,
                    Self::Y => <$target>::Y,
                    Self::NegY => <$target>::NEG_Y,
                    Self::Z => <$target>::Z,
                    Self::NegZ => <$target>::NEG_Z,
                }
            }
        }

        impl From<IAxis> for $target {
            fn from(value: IAxis) -> Self {
                value.$func_name()
            }
        }
    };
}

/// 3D signed axis.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum IAxis {
    /// +X, East.
    X,
    /// -X, West.
    NegX,
    /// +Y, Up.
    Y,
    /// -Y, Down.
    NegY,
    /// +Z, South.
    Z,
    /// -Z, North.
    NegZ,
}

impl IAxis {
    /// Returns an array of `[+X, -X, +Y, -Y, +Z, -Z]`.
    pub const fn xyz() -> [Self; 6] {
        [
            Self::X, Self::NegX,
            Self::Y, Self::NegY,
            Self::Z, Self::NegZ,
        ]
    }

    /// Returns an array of `[+Y, -Y, +X, -X, +Z, -Z]`.
    pub const fn yxz() -> [Self; 6] {
        [
            Self::Y, Self::NegY,
            Self::X, Self::NegX,
            Self::Z, Self::NegZ,
        ]
    }

    /// Returns the index of this variant in [`IAxis::xyz`].
    pub const fn index_xyz(self) -> usize {
        self as usize
    }

    /// Returns the index of this variant in [`IAxis::yxz`].
    pub const fn index_yxz(self) -> usize {
        match self {
            IAxis::Y =>     0,
            IAxis::NegY =>  1,
            IAxis::X =>     2,
            IAxis::NegX =>  3,
            IAxis::Z =>     4,
            IAxis::NegZ =>  5,
        }
    }
    
    /// Returns an array of `[-Z, +X, +Z, -X]` that corresponds to `[North, East, South, West]`.
    pub const fn nesw() -> [Self; 4] {
        [Self::NegZ, Self::X, Self::Z, Self::NegX]
    }

    /// Returns this as its unsigned equivalent.
    pub const fn to_unsigned(self) -> UAxis {
        match self {
            Self::X | Self::NegX => UAxis::X,
            Self::Y | Self::NegY => UAxis::Y,
            Self::Z | Self::NegZ => UAxis::Z,
        }
    }

    /// Returns true if this is positive.
    pub const fn is_pos(self) -> bool {
        match self {
            Self::X | Self::Y | Self::Z => true,
            Self::NegX | Self::NegY | Self::NegZ => false,
        }
    }

    /// Returns this as its positive counterpart.
    pub const fn as_pos(self) -> Self {
        match self {
            IAxis::NegX => Self::X,
            IAxis::NegY => Self::Y,
            IAxis::NegZ => Self::Z,
            _ => self,
        }
    }

    /// Returns this as its negative counterpart.
    pub const fn as_neg(self) -> Self {
        match self {
            IAxis::X => Self::NegX,
            IAxis::Y => Self::NegY,
            IAxis::Z => Self::NegZ,
            _ => self,
        }
    }

    /// Returns the variant corresponding to the given index on the given axis.
    /// 
    /// Index must be in range `0-3` or else `None` will be returned.
    /// 
    /// - [`UAxis::X`]: `[+Y, +X, -Y, -X]` / `[Up, East, Down, West]`
    /// - [`UAxis::Y`]: `[-Z, +X, +Z, -X]` / `[North, East, South, West]`
    /// - [`UAxis::Z`]: `[+Y, -Z, +Y, +Z]` / `[Up, North, Down, South]`
    pub const fn from_rot_index_on_axis(index: usize, axis: UAxis) -> Option<Self> {
        match (axis, index) {
            (UAxis::X, 0) => Some(Self::Y),
            (UAxis::X, 1) => Some(Self::X),
            (UAxis::X, 2) => Some(Self::NegY),
            (UAxis::X, 3) => Some(Self::NegX),

            (UAxis::Y, 0) => Some(Self::NegZ),
            (UAxis::Y, 1) => Some(Self::X),
            (UAxis::Y, 2) => Some(Self::Z),
            (UAxis::Y, 3) => Some(Self::NegX),

            (UAxis::Z, 0) => Some(Self::Y),
            (UAxis::Z, 1) => Some(Self::NegZ),
            (UAxis::Z, 2) => Some(Self::NegY),
            (UAxis::Z, 3) => Some(Self::Z),
            _ => None,
        }
    }

    /// Returns the index corresponding to the variant on the given axis.
    /// 
    /// Returns `None` if this is on the same axis as the given one.
    /// 
    /// - [`UAxis::X`]: `[+Y, +X, -Y, -X]` / `[Up, East, Down, West]`
    /// - [`UAxis::Y`]: `[-Z, +X, +Z, -X]` / `[North, East, South, West]`
    /// - [`UAxis::Z`]: `[+Y, -Z, +Y, +Z]` / `[Up, North, Down, South]`
    pub const fn to_index_on_axis(self, axis: UAxis) -> Option<usize> {
        match (axis, self) {
            (UAxis::X, Self::Y) => Some(0),
            (UAxis::X, Self::X) => Some(1),
            (UAxis::X, Self::NegY) => Some(2),
            (UAxis::X, Self::NegX) => Some(3),
            
            (UAxis::Y, Self::NegZ) => Some(0),
            (UAxis::Y, Self::X) => Some(1),
            (UAxis::Y, Self::Z) => Some(2),
            (UAxis::Y, Self::NegX) => Some(3),
            
            (UAxis::Z, Self::Y) => Some(0),
            (UAxis::Z, Self::NegZ) => Some(1),
            (UAxis::Z, Self::NegY) => Some(2),
            (UAxis::Z, Self::Z) => Some(3),
            _ => None
        }
    }

    /// Applies the given rotation, rotating this around the given axis.
    /// 
    /// If this is on the same axis as the given one, this is not rotated.
    pub fn rotate_around(self, rotation: AxisRotation, axis: UAxis) -> Self {
        match self.to_index_on_axis(axis).and_then(|index| Self::from_rot_index_on_axis((index + rotation.to_rotations() as usize) % 4, axis)) {
            Some(rotated) => rotated,
            _ => self
        }
    }

    /// Returns the [`IAxisFlags`] flag corresponding to this axis.
    pub const fn to_flag(self) -> IAxisFlags {
        match self {
            Self::X => IAxisFlags::X,
            Self::NegX => IAxisFlags::NEG_X,
            Self::Y => IAxisFlags::Y,
            Self::NegY => IAxisFlags::NEG_Y,
            Self::Z => IAxisFlags::Z,
            Self::NegZ => IAxisFlags::NEG_Z,
        }
    }
}

// Unsigned vectors
iaxis_into!(fn to_i8vec3 -> I8Vec3);
iaxis_into!(fn to_i16vec3 -> I16Vec3);
iaxis_into!(fn to_ivec3 -> IVec3);
iaxis_into!(fn to_i64vec3 -> I64Vec3);
iaxis_into!(fn to_isizevec3 -> ISizeVec3);

// Floating point vectors
iaxis_into!(fn to_vec3 -> Vec3);
iaxis_into!(fn to_vec3a -> Vec3A);
iaxis_into!(fn to_dvec3 -> DVec3);

impl From<IAxis> for IAxisFlags {
    fn from(value: IAxis) -> Self {
        value.to_flag()
    }
}

/// 2D axis aligned rotation.
#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum AxisRotation {
    /// 0 degree rotation.
    R0,
    /// 90 degree rotation.
    R90,
    /// 180 degree rotation.
    R180,
    /// 270 degree rotation.
    R270,
}

impl AxisRotation {
    /// Degrees per rotation.
    pub const DEG_F64: f64 = 90.;
    /// Degrees per rotation.
    pub const DEG: f32 = Self::DEG_F64 as f32;
    /// Radians per rotation.
    pub const RAD_F64: f64 = Self::DEG_F64.to_radians();
    /// Radians per rotation.
    pub const RAD: f32 = Self::DEG.to_radians();

    /// Returns the variant for the given index.
    /// 
    /// # Safety
    /// 
    /// `rotations` must be in range `0-3`.
    pub unsafe fn from_index(rotations: u8) -> Self {
        unsafe { std::mem::transmute(rotations) }
    }

    /// Returns this as a number of rotations.
    pub const fn to_rotations(self) -> u8 {
        self as u8
    }

    /// Returns the degrees to apply for this rotation.
    pub const fn to_degrees_f64(self) -> f64 {
        self as u64 as f64 * Self::DEG_F64
    }

    /// Returns the degrees to apply for this rotation.
    pub const fn to_degrees(self) -> f32 {
        self as u32 as f32 * Self::DEG
    }

    /// Returns the radians to apply for this rotation.
    pub const fn to_radians_f64(self) -> f64 {
        self as u64 as f64 * Self::RAD_F64
    }

    /// Returns the radians to apply for this rotation.
    pub const fn to_radians(self) -> f32 {
        self as u32 as f32 * Self::RAD
    }
}

impl Add for AxisRotation {
    type Output = Self;

    fn add(self, rhs: Self) -> Self::Output {
        unsafe { Self::from_index((self as u8 + rhs as u8) % 4) }
    }
}

impl Sub for AxisRotation {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self::Output {
        unsafe { Self::from_index((self as i8 - rhs as i8).rem_euclid(4) as u8) }
    }
}

impl AddAssign for AxisRotation {
    fn add_assign(&mut self, rhs: Self) {
        *self = *self + rhs;
    }
}

impl SubAssign for AxisRotation {
    fn sub_assign(&mut self, rhs: Self) {
        *self = *self - rhs;
    }
}

bitflags::bitflags! {
    /// 3D unsigned axes.
    #[repr(transparent)]
    #[derive(Pod, Zeroable, Clone, Copy, PartialEq, Eq, Hash, Debug)]
    pub struct UAxisFlags: u8 {
        /// X, East & West.
        const X = 1;
        /// Y, Up & Down.
        const Y = 1 << 1;
        /// Z, North & South.
        const Z = 1 << 2; 
    }
}

impl UAxisFlags {
    /// Returns this as its positively signed flag equivalent(s).
    pub const fn to_signed_pos(self) -> IAxisFlags {
        IAxisFlags::from_bits_retain(self.bits())
    }

    /// Returns this as its negatively signed flag equivalent(s).
    pub const fn to_signed_neg(self) -> IAxisFlags {
        IAxisFlags::from_bits_retain(self.bits() << 3)
    }

    /// Returns this as its positively and negatively signed flag equivalents.
    pub const fn to_signed_dual(self) -> IAxisFlags {
        IAxisFlags::from_bits_retain(self.bits() | self.bits() << 3)
    }
}

bitflags::bitflags! {
    /// 3D signed axes.
    #[repr(transparent)]
    #[derive(Pod, Zeroable, Clone, Copy, PartialEq, Eq, Hash, Debug)]
    pub struct IAxisFlags: u8 {
        /// +X, East.
        const X = 1;
        /// +Y, Up.
        const Y = 1 << 1;
        /// +Z, South.
        const Z = 1 << 2;
        /// -X, West.
        const NEG_X = 1 << 3;
        /// -Y, Down.
        const NEG_Y = 1 << 4;
        /// -Z, North.
        const NEG_Z = 1 << 5; 
    }
}

impl IAxisFlags {
    /// Returns this as its unsigned equivalent(s) by combining positive and negative flags.
    pub const fn to_unsigned(self) -> UAxisFlags {
        UAxisFlags::from_bits_retain(self.bits() & 0x7 | self.bits() >> 3)
    }

    /// Returns this as its unsigned equivalent(s) by masking to only include positive flags.
    pub const fn to_unsigned_from_pos(self) -> UAxisFlags {
        UAxisFlags::from_bits_retain(self.bits() & 0x7)
    }

    /// Returns this as its unsigned equivalent(s) by shifting to only include negative flags.
    pub const fn to_unsigned_from_neg(self) -> UAxisFlags {
        UAxisFlags::from_bits_retain(self.bits() >> 3)
    }
}