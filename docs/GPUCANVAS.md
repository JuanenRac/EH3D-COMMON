# The canvas on the graphics card (`eh3d-gpucanvas`)

A 2D canvas drawn with wgpu for the drawings of the programs of the suite. It does not know any program: a program turns its document into a `Canvas` and keeps its own selection, texts and tools.

## The drawing

`Canvas::new(origin)` takes the things in the order in which they are drawn, with their places in millimetres, y up: `line` (round ends), `polyline`, `disc`, `ring` and `triangle`. A width or a radius is given in millimetres with the smallest one on the screen in logical points, so a thin track stays visible when the whole board is shown. The places are kept as `f32` around the origin, so give the middle of the drawing.

Texts are not part of the canvas: the program writes them over it.

## Drawing it

`Renderer::new(device, format)` makes the pipeline for a target format. `upload` sends a drawing (only when the drawing changes), `set_view` says what part is shown (`View`: centre, points per millimetre, size in points, pixels per point) and `draw` draws it into a render pass whose viewport is the area of the view. In a program with egui these three calls are the `prepare` and `paint` of an `egui_wgpu` callback.

A pan or a zoom changes only the view: nothing is cut in triangles again on the processor. The whole drawing is one instanced call of 40 bytes for each thing; what does not fit in the largest buffer of the device is left out and `upload` returns how many.

## Without a window

`offscreen::Offscreen` takes the fastest adapter of the computer, or the software one (WARP on Windows, Mesa on Linux). `render` returns the picture and `frame_times` the milliseconds of a frame for each view. The times hold the draw of the canvas and the wait for the card, not the panels or texts of a window nor the wait for the screen.

The tests draw off screen and read the pixels. Without an adapter they say so and end; with `EH3D_GPU_REQUIRED=1`, as in the CI, that is a failure.

## In a browser

The crate builds for `wasm32-unknown-unknown` with WebGPU and WebGL2 (`cargo clippy -p eh3d-gpucanvas --target wasm32-unknown-unknown`, run by the CI). No program in a browser uses it yet, and it has not been tried in one.
