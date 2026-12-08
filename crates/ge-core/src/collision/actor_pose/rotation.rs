//! Independently expressed rotation modes, retaining their rounded intermediate
//! products and fused final combinations. Matrices use column-major storage.
use super::trig::{nmsub, sin_cos};
use anyhow::{Result, ensure};

fn quaternion([x, y, z, w]: [f32; 4]) -> [f32; 16] {
    let xx = x + x;
    let yy = y + y;
    let zz = z + z;
    let z2 = z * zz;
    let zw = w * zz;
    let yw = yy * w;
    let xw = xx * w;
    let xz = x * zz;
    let yz = y * zz;
    let y2 = y * yy;
    let xy = x * yy;
    let a = x.mul_add(xx, z2);
    let b = x.mul_add(xx, y2);
    [
        (y2 + z2).mul_add(-1., 1.),
        (xy + zw).mul_add(1., 0.),
        xz - yw,
        0.,
        nmsub(xy - zw, -1., 0.),
        nmsub(a, 1., 1.),
        yz + xw,
        0.,
        xz + yw,
        yz - xw,
        b.mul_add(-1., 1.),
        0f32.mul_add(1., 0.),
        0.,
        0.,
        0.,
        1.,
    ]
}

pub(super) fn matrix(rotation: [f32; 4], mode: u8) -> Result<[f32; 16]> {
    let result = if mode == 1 {
        ensure!(
            rotation.into_iter().all(f32::is_finite),
            "nonfinite actor axis-angle"
        );
        let half = 0.5 * rotation[3];
        let (s, c) = sin_cos(half)?;
        quaternion([rotation[0] * s, rotation[1] * s, rotation[2] * s, c])
    } else if !(2..=7).contains(&mode) {
        ensure!(
            rotation.into_iter().all(f32::is_finite),
            "nonfinite actor quaternion"
        );
        quaternion(rotation)
    } else {
        // Euler modes do not consume the fourth rotation lane.
        let (sx, cx) = sin_cos(rotation[0])?;
        let (sy, cy) = sin_cos(rotation[1])?;
        let (sz, cz) = sin_cos(rotation[2])?;
        match mode {
            2 => {
                let a = sx * sy;
                let b = cx * -sy;
                [
                    cy.mul_add(cz, 0. * sz),
                    a.mul_add(cz, cx * sz),
                    b.mul_add(cz, sx * sz),
                    (0. * -sy).mul_add(cz, 0. * sz),
                    nmsub(cy, sz, 0. * cz),
                    nmsub(a, sz, cx * cz),
                    nmsub(b, sz, sx * cz),
                    nmsub(0. * -sy, sz, 0. * cz),
                    sy,
                    -sx * cy,
                    cx * cy,
                    0. * cy,
                    0.,
                    0.,
                    0.,
                    1.,
                ]
            }
            3 => {
                let a = cx * sz;
                let b = sx * sz;
                [
                    cz.mul_add(cy, 0. * -sy),
                    a.mul_add(cy, -sx * -sy),
                    b.mul_add(cy, cx * -sy),
                    (0. * sz).mul_add(cy, 0. * -sy),
                    -sz,
                    cx * cz,
                    sx * cz,
                    0. * cz,
                    nmsub(cz, -sy, 0. * cy),
                    nmsub(a, -sy, -sx * cy),
                    nmsub(b, -sy, cx * cy),
                    nmsub(0. * sz, -sy, 0. * cy),
                    0.,
                    0.,
                    0.,
                    1.,
                ]
            }
            4 => {
                let a = sy * sx;
                let b = cy * sx;
                [
                    a.mul_add(sz, cy * cz),
                    cx.mul_add(sz, 0. * cz),
                    b.mul_add(sz, -sy * cz),
                    (0. * sx).mul_add(sz, 0. * cz),
                    nmsub(cy, sz, a * cz),
                    nmsub(0., sz, cx * cz),
                    nmsub(-sy, sz, b * cz),
                    nmsub(0., sz, (0. * sx) * cz),
                    sy * cx,
                    -sx,
                    cy * cx,
                    0. * cx,
                    0.,
                    0.,
                    0.,
                    1.,
                ]
            }
            5 => {
                let a = -cy * sz;
                let b = -sy * -sz;
                [
                    cy * cz,
                    sz,
                    -sy * cz,
                    0. * cz,
                    a.mul_add(cx, sy * sx),
                    cz.mul_add(cx, 0. * sx),
                    b.mul_add(cx, cy * sx),
                    (0. * -sz).mul_add(cx, 0. * sx),
                    nmsub(a, sx, sy * cx),
                    nmsub(cz, sx, 0. * cx),
                    nmsub(b, sx, cy * cx),
                    nmsub(0. * -sz, sx, 0. * cx),
                    0.,
                    0.,
                    0.,
                    1.,
                ]
            }
            6 => {
                let a = sz * sx;
                let b = cz * -sx;
                [
                    a.mul_add(-sy, cz * cy),
                    b.mul_add(-sy, sz * cy),
                    cx.mul_add(-sy, 0. * cy),
                    (0. * cx).mul_add(-sy, 0. * cy),
                    -sz * cx,
                    cz * cx,
                    sx,
                    0. * sx,
                    nmsub(cz, -sy, a * cy),
                    nmsub(sz, -sy, b * cy),
                    nmsub(0., -sy, cx * cy),
                    nmsub(0., -sy, (0. * cx) * cy),
                    0.,
                    0.,
                    0.,
                    1.,
                ]
            }
            7 => {
                let a = cz * sy;
                let b = sz * sy;
                [
                    cz * cy,
                    sz * cy,
                    -sy,
                    0. * -sy,
                    nmsub(a, -sx, -sz * cx),
                    nmsub(b, -sx, cz * cx),
                    nmsub(cy, -sx, 0. * cx),
                    nmsub(0. * cy, -sx, 0. * cx),
                    a.mul_add(cx, -sz * -sx),
                    b.mul_add(cx, cz * -sx),
                    cy.mul_add(cx, 0. * -sx),
                    (0. * cy).mul_add(cx, 0. * -sx),
                    0.,
                    0.,
                    0.,
                    1.,
                ]
            }
            _ => unreachable!(),
        }
    };
    ensure!(
        result.into_iter().all(f32::is_finite),
        "actor rotation matrix overflow"
    );
    Ok(result)
}
