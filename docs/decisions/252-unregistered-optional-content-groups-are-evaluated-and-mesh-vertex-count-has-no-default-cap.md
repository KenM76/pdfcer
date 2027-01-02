# Decision 252 — an optional-content group absent from `/OCGs` is evaluated by default; mesh vertex count has no default fixed cap

Date: 2027-01-01 (2088th filing). **Engineer's defaults, not operator rulings** (option-with-default rule); the operator was not asked and may reverse either.

## Decides

1. **(a) Unregistered group.** Marked content whose optional-content group is not listed in `/OCProperties /OCGs` is **evaluated** by default (`UnregisteredGroup::Evaluate`). PDF 1.7 evaluates it; PDF 2.0 §8.11.3.2 says it is not optional content. The standard leaves the choice open across editions, so it is a setting: `UnregisteredGroup::Ignore` via `RenderOptions::with_unregistered_group`, CLI `--unregistered-group evaluate|ignore`, settings key `unregistered_group`. Code: `Pass 1049.0`, `8d4e40bab90fb2752b6e827e7060cfdfd335c971`.
2. **(b) Mesh vertex count.** `RenderLimits::default().max_mesh_records` is `None`: no default fixed count limit. A mesh stores at most a quarter of the memory budget; past that a lattice (types 4, 5) is thinned with a note and a patch mesh (types 6, 7) is cut with a new note, and neither counts as a limit reached. The count cap stays available as a render-limit setting (`RenderLimits::max_mesh_records`; "mesh records" is one of the ten operator-settable caps). This follows the operator's standing direction that pdfcer carries no arbitrary limits; the guard comes from memory, not from a chosen number. The lattice triangle ceiling `max_mesh_triangles` (4,000,000) stays, because it bounds coverage work, not storage. Code: `Pass 1050.0`, `72375eb22790f37c2f48eadf76137c1436e42808`, `ebaa3b5a9a08b902d549068fb05a697137a3c9bb`.

## Record

- Reversal of (a) is one default change; (b) restores by setting a count.
- Not covered: `pdfcer-function`'s own decoder keeps a 1,000,000-record cap (residue of `Pass 1050.0`).
- Measured support for (b) (worker, generated 3000 x 3000 lattice, not an arena file): 14.86 s and 5,539 MB became 8.4 to 9.0 s and 512 MB, same pixels.
