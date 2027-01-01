# Procedural Whale Geometry

HoloWhale Desktop generates both its Mode A (2D anatomical side-view) and Mode B (3D volumetric mesh, skeletal wireframe, ribcage, and surface particle distribution) procedurally in Rust (`src/renderer/whale_2d.rs` and `src/renderer/whale_3d.rs`).

Using parametric anatomical curves (humpback/blue whale body profile, arched rostrum, ventral throat grooves, 16-pair articulated ribcage, vertebral column, swept pectoral flippers, and crescent caudal flukes) ensures:
- Zero third-party copyrighted 3D models.
- Zero external binary asset loading overhead.
- Compact single-executable footprint.
- Direct vertex-attribute alignment with GPU shader undulation and skeletal deformation.
