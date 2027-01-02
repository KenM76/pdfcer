# pdfcer-calc

Compiles a PDF type 4 (PostScript calculator) function program
(ISO 32000-1 §7.10.5) to typed register code and evaluates it for many
inputs at a time.

The caller hands over the parsed program as a tree of `Node`s.
`Program::compile` resolves every stack operation, folds constants, shares
repeated sub-expressions, drops unused ones and specialises each block on
what earlier tests already decided. `Program::run` then evaluates a batch of
inputs and reports, per input, either the outputs or that the input must be
evaluated by the reference interpreter instead (an operand-dependent error or
type change, which this crate never guesses at).

Results are equal, bit for bit, to interpreting the program one input at a
time. No dependencies, no `unsafe`, no threads.

Part of [pdfcer](https://github.com/KenM76/pdfcer). MIT licensed.
