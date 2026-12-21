# pdfcer-layers

Optional content (layers, ISO 32000-1 §8.11) for pdfcer: a read-only reader
for `/OCProperties` and the edit verbs behind `EditSession`'s layer methods.
`pdfcer-core` re-exports the reader as `pdfcer_core::layers` and the edit
values as `pdfcer_core::edit::Layer*`; `pdfcer-attach` keeps its old
`layers`, `layer_edit` and `verbs::layer_*` paths.

## Public surface

- Reader, generic over `ObjectGraph`: `read_layers`, `read_layers_with`
  (`LayerScan`), `list_layers`; result types `Layers`, `Layer`, `LayerSource`,
  `OrderNode`, `LayerDiagnostics`, `LayerIntent`, `LayerOutputState`.
- `layer_edit`: the value types a layer edit takes and reports (`LayerEdit`,
  `LayerContentPolicy`, `HiddenLayerPolicy`, and the `*Outcome` structs).
- `verbs`: `layer_props::{set_layer_properties, add_layer}`,
  `layer_delete::{delete_layer, flatten_layers, merge_layers}`,
  `layer_folder::{add_layer_folder, rename_layer_folder, delete_layer_folder,
  move_layer_node}`, and `layer_order::{dotted_path, layer_node, dict_mut}`;
  every verb refuses with `LayerEditError`.

Everything else is `pub(crate)`.

## Untrusted input

The reader and the verbs never panic: no `unwrap`/`expect`/indexing on
input, checked arithmetic, and bounded work (4096 layers, an order tree of
8192 nodes and depth 32, 8192 resource nodes). A reference cycle or a
truncated tree yields an empty or partial `Layers` with the cause in
`LayerDiagnostics`.

## Dependencies

`pdfcer-model` (object graph, optional-content helpers, page tree),
`pdfcer-fonts` (PDF text-string decoding of layer names) and `pdfcer-session`
(the `SessionHost` trait and `apply::commit` the verbs stage through; the
verbs cannot be written against `ObjectGraph` alone because they stage and
undo-log object writes). Never `pdfcer-core`. No GUI or network dependency;
builds for wasm32.

Part of [pdfcer](https://github.com/KenM76/pdfcer), an MIT-licensed PDF engine
and command-line tool. The API is not yet stable (0.x). Licence: MIT.
