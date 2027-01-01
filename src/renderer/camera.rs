//! Orthographic (Mode A) and Perspective (Mode B) camera matrices.

use glam::{Mat4, Vec3};

use crate::settings::AnimationMode;

#[derive(Debug, Clone, Copy)]
pub struct CameraMatrices {
    pub view_proj: Mat4,
    pub camera_pos: Vec3,
}

/// Build the camera view-projection matrix for the current mode and virtual
/// overlay aspect ratio.
pub fn build_camera(mode: AnimationMode, aspect: f32) -> CameraMatrices {
    let aspect = aspect.max(0.25);
    match mode {
        AnimationMode::ModeA => {
            let proj = Mat4::orthographic_rh(-aspect, aspect, -1.0, 1.0, -4.0, 4.0);
            let eye = Vec3::new(0.0, 0.0, 2.5);
            let view = Mat4::look_at_rh(eye, Vec3::ZERO, Vec3::Y);
            CameraMatrices {
                view_proj: proj * view,
                camera_pos: eye,
            }
        }
        AnimationMode::ModeB => {
            let fov_y = 42.0_f32.to_radians();
            let proj = Mat4::perspective_rh(fov_y, aspect, 0.1, 40.0);
            let eye = Vec3::new(0.0, 0.15, 6.5);
            let view = Mat4::look_at_rh(eye, Vec3::ZERO, Vec3::Y);
            CameraMatrices {
                view_proj: proj * view,
                camera_pos: eye,
            }
        }
    }
}
