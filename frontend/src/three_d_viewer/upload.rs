//! Uploading `three-d-asset` primitives into `three-d` GPU objects.

use three_d::core::Context as ThreeDContext;
use three_d::core::render_states::Cull;
use three_d::renderer::Mesh;
use three_d::renderer::Object;
use three_d::renderer::PhysicalMaterial;
use three_d::renderer::geometry::CpuMesh;
use three_d_asset::Geometry;
use three_d_asset::PbrMaterial;
use three_d_asset::Srgba;

use crate::three_d_viewer::clip::ClippingMaterial;

/// Uploads a single `three-d-asset` primitive into a `three-d` render object.
///
/// `clip_plane` is the packed section plane from
/// [`SectionPlane::clip_plane`](crate::three_d_viewer::section::SectionPlane::clip_plane),
/// or `None` to render the primitive whole. A `None` plane still uploads
/// through [`ClippingMaterial`], but that wrapper then reproduces the stock
/// [`PhysicalMaterial`] exactly, so an unclipped viewer keeps its old shading.
pub(crate) fn upload_primitive(
    context: &ThreeDContext,
    primitive: &three_d_asset::Primitive,
    materials: &[PbrMaterial],
    clip_plane: Option<[f32; 4]>,
    models: &mut Vec<Box<dyn Object>>,
    total_vertices: &mut usize,
    total_triangles: &mut usize,
) {
    let Geometry::Triangles(tri_mesh) = &primitive.geometry else {
        return;
    };

    let position_count = tri_mesh.positions.len();
    let cpu_mesh = CpuMesh {
        positions: tri_mesh.positions.clone(),
        indices: tri_mesh.indices.clone(),
        normals: tri_mesh.normals.clone(),
        tangents: tri_mesh.tangents.clone(),
        uvs: tri_mesh.uvs.clone(),
        colors: tri_mesh.colors.clone(),
    };

    let mut mesh = Mesh::new(context, &cpu_mesh);
    mesh.set_transformation(primitive.transformation);

    let cpu_material = primitive
        .material_index
        .and_then(|i| materials.get(i))
        .cloned()
        .unwrap_or_else(default_ifc_material);

    let mut material = PhysicalMaterial::new(context, &cpu_material);
    material.render_states.cull = Cull::None;
    models.push(Box::new(three_d::Gm::new(
        mesh,
        ClippingMaterial::new(material, clip_plane),
    )));

    let index_count = tri_mesh.indices.len().unwrap_or(0);
    *total_vertices += position_count;
    *total_triangles += triangle_count(index_count, position_count);
}

/// Returns a default material tuned for IFC-derived geometry.
///
/// Only geometry without an imported material uses this fallback. Its lighting
/// model stays at the [`PbrMaterial`] default, Blinn, which is the cheapest
/// lit model; imported GLB materials keep the Cook-Torrance model the GLTF
/// parser assigns, so textured and factor-driven surfaces shade as authored.
fn default_ifc_material() -> PbrMaterial {
    PbrMaterial {
        name: String::new(),
        albedo: Srgba::new(217, 217, 217, 255),
        metallic: 0.0,
        roughness: 0.8,
        ..Default::default()
    }
}

/// Counts triangles for a primitive given its index and vertex counts.
fn triangle_count(index_count: usize, vertex_count: usize) -> usize {
    if index_count == 0 {
        vertex_count / 3
    } else {
        index_count / 3
    }
}
