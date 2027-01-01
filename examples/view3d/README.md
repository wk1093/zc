# View3D example

A small OpenGL model viewer built on GLFW, glad and two Rust crates bridged through
[`cargo:` dependencies](../../docs/registry.md):

| Format | Loader |
|---|---|
| Wavefront `.obj` (+ `.mtl` materials) | [`tobj`](https://crates.io/crates/tobj) |
| `.stl` (ASCII and binary), COLLADA `.dae` | [`mesh-loader`](https://crates.io/crates/mesh-loader) |

```sh
zc run . -- models/materials.obj
```

## Sample models

| File | Shows |
|---|---|
| `models/materials.obj` + `.mtl` | matte, metal, plastic, rubber and translucent glass materials on a checkered floor; no stored normals |
| `models/vase.obj` + `.mtl` | a smooth lathed surface with generated normals and a gold lip |
| `models/lamp.dae` | COLLADA materials: an emissive bulb, a translucent shade and a brass base |
| `models/gear.stl` | binary STL with hard edges kept sharp |
| `models/pyramid.stl` | ASCII STL |
| `models/cube.obj` | a minimal OBJ with stored normals and no materials |

## Controls

| Input | Action |
|---|---|
| Left-drag | rotate the model (it follows the mouse however it is turned) |
| Scroll | zoom |
| `R` | reset the view |
| `Esc` | quit |

## Features

- Models are centred and scaled to fit the window, whatever their units.
- Resizing keeps proportions: the aspect ratio is updated every frame, and tall windows widen
  the field of view so the model stays in view.
- Missing or degenerate normals are generated: vertices sharing a position are welded, then
  smoothed across faces less than ~53° apart, so curved surfaces look smooth while hard edges
  stay sharp.
- Materials (ambient, diffuse, specular, emissive, shininess, opacity) are lit with
  Blinn-Phong and a three-light rig; translucent meshes are blended after opaque ones.

## Layout

| File | Contents |
|---|---|
| `src/main.z` | window setup and the render loop |
| `src/camera.z` | orbit camera: rotation, zoom, projection |
| `src/mesh.z` | loader-independent meshes and materials, normal generation, bounds |
| `src/loader.z` | picks a loader from the file extension |
| `src/loaders/obj.z`, `src/loaders/meshloader.z` | the format loaders |
| `src/gfx.z` | thin OpenGL wrappers and `GpuMesh` |
| `src/vertex.glsl`, `src/fragment.glsl` | shaders |

glTF is not supported yet: reading its vertex data requires `Primitive::reader`, whose
buffer-lookup closure returns a borrowed `&[u8]`, which the Rust bridge can't express.
