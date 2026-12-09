# pdfcer-samples

Packed PDF image samples (ISO 32000-2 §8.9.3): reading and writing a sample
at any bit depth, measuring and correcting the skew of a scan by projection
profile, and resampling with PIL's separable convolution (bicubic, Lanczos,
area average) while keeping the bit depth. No dependencies. Used by
`pdfcer-core` (as `pdfcer_core::deskew`, and by its image upscale and
optimizer) and `pdfcer-ocr`.

Part of [pdfcer](https://github.com/KenM76/pdfcer), an MIT-licensed PDF engine
and command-line tool. The version follows the pdfcer workspace and the API is
not yet stable (0.x).

No GUI or network dependency; builds for wasm32.

Licence: MIT.
