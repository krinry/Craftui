//! GPU vector path tessellation cache backed by `lyon_tessellation` (`MIT OR Apache-2.0`).

use kurbo::{BezPath, PathEl};
use lyon_tessellation::path::Path as LyonPath;
use lyon_tessellation::{
    BuffersBuilder, FillOptions, FillRule, FillTessellator, FillVertex, StrokeOptions,
    StrokeTessellator, StrokeVertex, VertexBuffers,
};
use std::collections::HashMap;

/// Tessellated triangle mesh ready for GPU vertex/index buffer upload.
#[derive(Debug, Clone, Default)]
pub struct TessellatedMesh {
    pub vertices: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
}

fn bez_to_lyon(bez: &BezPath) -> LyonPath {
    let mut builder = LyonPath::builder();
    let mut in_subpath = false;
    for el in bez.elements() {
        match *el {
            PathEl::MoveTo(p) => {
                if in_subpath {
                    builder.end(false);
                }
                builder.begin(lyon_tessellation::math::point(p.x as f32, p.y as f32));
                in_subpath = true;
            }
            PathEl::LineTo(p) => {
                if !in_subpath {
                    builder.begin(lyon_tessellation::math::point(p.x as f32, p.y as f32));
                    in_subpath = true;
                } else {
                    builder.line_to(lyon_tessellation::math::point(p.x as f32, p.y as f32));
                }
            }
            PathEl::QuadTo(c, p) => {
                if in_subpath {
                    builder.quadratic_bezier_to(
                        lyon_tessellation::math::point(c.x as f32, c.y as f32),
                        lyon_tessellation::math::point(p.x as f32, p.y as f32),
                    );
                }
            }
            PathEl::CurveTo(c1, c2, p) => {
                if in_subpath {
                    builder.cubic_bezier_to(
                        lyon_tessellation::math::point(c1.x as f32, c1.y as f32),
                        lyon_tessellation::math::point(c2.x as f32, c2.y as f32),
                        lyon_tessellation::math::point(p.x as f32, p.y as f32),
                    );
                }
            }
            PathEl::ClosePath => {
                if in_subpath {
                    builder.end(true);
                    in_subpath = false;
                }
            }
        }
    }
    if in_subpath {
        builder.end(false);
    }
    builder.build()
}

/// Tessellate a filled [`BezPath`] into GPU-ready triangles (`NonZero` or `EvenOdd` rule).
pub fn tessellate_fill_path(
    bez: &BezPath,
    even_odd: bool,
) -> craftui_core::Result<TessellatedMesh> {
    let path = bez_to_lyon(bez);
    let mut geometry: VertexBuffers<[f32; 2], u32> = VertexBuffers::new();
    let mut tess = FillTessellator::new();
    let opts = FillOptions::default().with_fill_rule(if even_odd {
        FillRule::EvenOdd
    } else {
        FillRule::NonZero
    });
    tess.tessellate_path(
        &path,
        &opts,
        &mut BuffersBuilder::new(&mut geometry, |v: FillVertex<'_>| v.position().to_array()),
    )
    .map_err(|e| craftui_core::CraftError::Render(format!("lyon fill tessellation failed: {e}")))?;
    Ok(TessellatedMesh {
        vertices: geometry.vertices,
        indices: geometry.indices,
    })
}

/// Tessellate a stroked [`BezPath`] into GPU-ready triangles.
pub fn tessellate_stroke_path(bez: &BezPath, width: f32) -> craftui_core::Result<TessellatedMesh> {
    let path = bez_to_lyon(bez);
    let mut geometry: VertexBuffers<[f32; 2], u32> = VertexBuffers::new();
    let mut tess = StrokeTessellator::new();
    let opts = StrokeOptions::default().with_line_width(width.max(0.5));
    tess.tessellate_path(
        &path,
        &opts,
        &mut BuffersBuilder::new(&mut geometry, |v: StrokeVertex<'_, '_>| {
            v.position().to_array()
        }),
    )
    .map_err(|e| {
        craftui_core::CraftError::Render(format!("lyon stroke tessellation failed: {e}"))
    })?;
    Ok(TessellatedMesh {
        vertices: geometry.vertices,
        indices: geometry.indices,
    })
}

/// Hash-keyed cache avoiding repeated CPU tessellation when transforming cached `Canvas` paths.
#[derive(Debug, Default)]
pub struct PathMeshCache {
    meshes: HashMap<u64, TessellatedMesh>,
    max_entries: usize,
}

impl PathMeshCache {
    pub fn new(max_entries: usize) -> Self {
        Self {
            meshes: HashMap::new(),
            max_entries: max_entries.max(16),
        }
    }

    pub fn get_or_insert_fill(
        &mut self,
        key: u64,
        bez: &BezPath,
        even_odd: bool,
    ) -> craftui_core::Result<&TessellatedMesh> {
        if !self.meshes.contains_key(&key) {
            if self.meshes.len() >= self.max_entries {
                self.meshes.clear();
            }
            let mesh = tessellate_fill_path(bez, even_odd)?;
            self.meshes.insert(key, mesh);
        }
        Ok(self.meshes.get(&key).expect("inserted mesh"))
    }
}
