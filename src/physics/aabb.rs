use glam::Vec3A;

/// Axis aligned bounding box.
#[doc(alias = "BoundingBox", alias = "Hitbox")]
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct AABB {
    /// Minimum bound.
    pub min: Vec3A,
    /// Maximum bound.
    pub max: Vec3A,
}

impl AABB {
    /// Unit AABB.
    pub const UNIT: Self = Self {
        min: Vec3A::ZERO,
        max: Vec3A::ONE,
    };

    /// Creates a new AABB.
    pub fn new(min: Vec3A, max: Vec3A) -> Self {
        Self {
            min,
            max,
        }
    }

    /// Creates a new AABB where `min = center - half_size` and `max = center + half_size`.
    pub fn new_from_extents(center: Vec3A, half_size: Vec3A) -> Self {
        Self {
            min: center - half_size,
            max: center + half_size,
        }
    }

    /// Returns the extents of this AABB.
    pub fn extents(self) -> Vec3A {
        self.max - self.min
    }

    /// Returns the center of this AABB.
    pub fn center(self) -> Vec3A {
        (self.min + self.max) / 2.
    }

    /// Returns this AABB with the given min bound.
    pub fn with_min(self, min: Vec3A) -> Self {
        Self {
            min,
            max: self.max,
        }
    }

    /// Returns this AABB with the given max bound.
    pub fn with_max(self, max: Vec3A) -> Self {
        Self {
            min: self.min,
            max,
        }
    }

    /// Returns this AABB with the given offset applied to its min and max bounds.
    pub fn offset(self, offset: Vec3A) -> Self {
        Self {
            min: self.min + offset,
            max: self.max + offset,
        }
    }

    /// Returns this AABB with its min and max bounds decreased and increased by the given half size respectively.
    pub fn expand(self, half_size: Vec3A) -> Self {
        Self {
            min: self.min - half_size,
            max: self.max + half_size,
        }
    }

    /// Returns this AABB with its min and max bounds increased and decreased by the given half size respectively.
    pub fn shrink(self, half_size: Vec3A) -> Self {
        self.expand(-half_size)
    }

    /// Returns true if this intersects `other` on all axes.
    pub fn intersects(self, other: Self) -> bool {
        self.min.cmple(other.max).all() && self.max.cmpge(other.min).all()
    }
}