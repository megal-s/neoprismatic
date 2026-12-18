//! Types and systems used to represent 3D transformations.

use bevy_ecs::{change_detection::DetectChanges, component::Component, entity::Entity, query::{Changed, Or, With, Without}, schedule::SystemSet, system::{Populated, Query}, world::{Mut, Ref}};
use glam::{Affine3A, Quat, Vec3};
use neoprismatic_proc_macro::{Deref, DerefMut};

use crate::replicate_components;

#[derive(SystemSet, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TransformSystems {
    /// Applies [`TranslationAttachment`]s to [`Transform`]s.
    ApplyTranslationAttachements,
    /// Computes [`AffineTransform`]s.
    ComputeAffineTransforms,
}

/// 3D transformation component.
#[derive(Component, Clone, Copy, PartialEq, Default, Debug)]
pub struct Transform {
    pub translation: Vec3,
    pub rotation: Quat,
}

impl Transform {
    /// Creates a new transform.
    pub fn new(translation: Vec3, rotation: Quat) -> Self {
        Self {
            translation,
            rotation,
        }
    }

    /// Creates a new transform with the given translation.
    pub fn new_from_translation(translation: Vec3) -> Self {
        Self { translation, ..Default::default() }
    }

    /// Creates a new transform with the given rotation.
    pub fn new_from_rotation(rotation: Quat) -> Self {
        Self { rotation, ..Default::default() }
    }

    /// Returns this with the given translation.
    pub fn with_translation(self, translation: Vec3) -> Self {
        Self { translation, ..self }
    }

    /// Returns this with the given rotation.
    pub fn with_rotation(self, rotation: Quat) -> Self {
        Self { rotation, ..self }
    }

    /// Returns a unit vector pointing along the local X axis.
    pub fn local_x(&self) -> Vec3 {
        self.rotation * Vec3::X
    }

    /// Returns a unit vector pointing along the local Y axis.
    pub fn local_y(&self) -> Vec3 {
        self.rotation * Vec3::Y
    }

    /// Returns a unit vector pointing along the local Z axis.
    pub fn local_z(&self) -> Vec3 {
        self.rotation * Vec3::Z
    }

    /// Returns a unit vector pointing left relative to this transform.
    /// 
    /// Equivalent to [`-local_x`](Self::local_x).
    pub fn left(&self) -> Vec3 {
        -self.local_x()
    }

    /// Returns a unit vector pointing right relative to this transform.
    /// 
    /// Equivalent to [`local_x`](Self::local_x).
    pub fn right(&self) -> Vec3 {
        self.local_x()
    }

    /// Returns a unit vector pointing up relative to this transform.
    /// 
    /// Equivalent to [`local_y`](Self::local_y).
    pub fn up(&self) -> Vec3 {
        self.local_y()
    }

    /// Returns a unit vector pointing down relative to this transform.
    /// 
    /// Equivalent to [`-local_y`](Self::local_y).
    pub fn down(&self) -> Vec3 {
        -self.local_y()
    }

    /// Returns a unit vector pointing forward relative to this transform.
    /// 
    /// Equivalent to [`-local_z`](Self::local_z).
    pub fn forward(&self) -> Vec3 {
        -self.local_z()
    }

    /// Returns a unit vector pointing back relative to this transform.
    /// 
    /// Equivalent to [`local_z`](Self::local_z).
    pub fn back(&self) -> Vec3 {
        self.local_z()
    }

    /// Converts this into an affine transform.
    pub fn into_affine(self) -> AffineTransform {
        AffineTransform(Affine3A::from_rotation_translation(self.rotation, self.translation))
    }
}

impl From<AffineTransform> for Transform {
    fn from(value: AffineTransform) -> Self {
        value.into_transform()
    }
}

/// 3D affine transformation component.
/// 
/// Consider using [`ComputeAffineTransformOnChange`] if this will be derived from a [`Transform`] on the same entity.
#[derive(Component, Clone, Copy, PartialEq, Default, Debug, Deref, DerefMut)]
pub struct AffineTransform(pub Affine3A);

impl AffineTransform {
    /// Extracts this's `translation`, `rotation` to create a standard transform.
    /// 
    /// Because [`Transform`] does not support scale, it will be lost in the conversion.
    pub fn into_transform(self) -> Transform {
        let (_, r, t) = self.to_scale_rotation_translation();
        Transform { translation: t, rotation: r }
    }
}

impl From<Transform> for AffineTransform {
    fn from(value: Transform) -> Self {
        value.into_affine()
    }
}

/// Marker component that indicates an entity should have it's [`AffineTransform`] recomputed when it's [`Transform`] changes.
#[derive(Component, Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
#[require(Transform, AffineTransform)]
pub struct ComputeAffineTransformOnChange;

/// Entities which are copying this' translation.
#[derive(Component, Clone, PartialEq, Eq, Default, Debug, Deref)]
#[relationship_target(relationship = TranslationAttachment)]
pub struct TranslationAttachments(Vec<Entity>);

/// Causes this' [`Transform`] to copy the target entity's translation.
#[derive(Component, Clone, PartialEq, Debug, Deref)]
#[require(Transform, TranslationAttachmentOffset)]
#[relationship(relationship_target = TranslationAttachments)]
pub struct TranslationAttachment(pub Entity);

/// The offset applied when [`TranslationAttachment`] copies a translation.
#[derive(Component, Clone, Copy, PartialEq, Default, Debug, Deref)]
pub struct TranslationAttachmentOffset(Vec3);

/// Moves entities with [`TranslationAttachment`]s to their targets.
#[expect(clippy::type_complexity)]
pub fn apply_translation_attachments(
    roots: Populated<&TranslationAttachments, Without<TranslationAttachment>>,
    nodes: Query<(Option<&TranslationAttachments>, Ref<TranslationAttachment>, Ref<TranslationAttachmentOffset>)>,
    mut transforms: Query<Mut<Transform>, Or<(With<TranslationAttachment>, With<TranslationAttachments>)>>,
) {
    roots.into_iter().for_each(|root| {
        let mut queue = (**root).clone();
        let mut next = queue.pop();

        while let Some(node) = next {
            let Ok((maybe_attachments, parent, offset)) = nodes.get(node) else {
                next = queue.pop();
                continue;
            };

            let (parent_translation, parent_transform_changed) = match transforms.get(**parent) {
                Ok(transform) => (transform.translation, transform.is_changed()),
                Err(err) => {
                    eprintln!("TranslationAttachment on {node} failed to get transform of parent with entity {} due to error: {err}", **parent);
                    if let Some(attachments) = maybe_attachments {
                        queue.extend((**attachments).clone());
                    }

                    next = queue.pop();
                    continue;
                },
            };

            if parent_transform_changed || parent.is_changed() || offset.is_changed() {
                match transforms.get_mut(node) {
                    Ok(mut transform) => {
                        transform.translation = parent_translation + **offset;
                    },
                    Err(err) => {
                        eprintln!("TranslationAttachment on {node} failed to get transform of owning entity due to error: {err}");
                    },
                }
            }

            if let Some(attachments) = maybe_attachments {
                queue.extend((**attachments).clone());
            }

            next = queue.pop();
        }
    });
}

/// Computes [`AffineTransform`]s for all entities with changed [`Transform`] components.
/// 
/// Entities must also have a [`ComputeAffineTransformOnChange`] component for this to apply.
#[expect(clippy::type_complexity)]
pub fn compute_transform_affines(mut transforms: Populated<(&Transform, &mut AffineTransform), (With<ComputeAffineTransformOnChange>, Changed<Transform>)>) {
    transforms.par_iter_mut().for_each(|(transform, mut affine_transform)| *affine_transform = transform.into_affine());
}

replicate_components! {
    /// Replicates [`Transform`] components to the render world.
    (clone_on_changed) pub fn replicate_transforms(component: Transform)
}

replicate_components! {
    /// Replicates [`AffineTransform`] components to the render world.
    (clone_on_changed) pub fn replicate_affine_transforms(component: AffineTransform)
}