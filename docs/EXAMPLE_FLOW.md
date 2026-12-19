# One project, five programs: an example

`crates/project/tests/flow_example.rs` is a complete example of the container: one `.eh3d` file that the board program (PCB), the case program (CAD), the printing program (3DP), the laser program (LASER) and the milling program (CNC) write one after another, each in its own branch. The data is made up and the test is the document: it runs every time the tests run.

| Step | Program | What it does with the file |
|---|---|---|
| 1 | PCB | Makes the file, imports a board file of another program (`BranchKit::import`): the original stays byte for byte under `origin/` with its report of what was read and what was not, and writes `board.json` and `outline.json`. |
| 2 | CAD | Takes `outline.json` from `pcb` (`BranchKit::take`): a copy under `taken/pcb/` and a dependency that remembers the state of its source. Then writes `case.json`. |
| 3 | 3DP | Takes `case.json` from `cad` and writes `print.json`. |
| 4 | LASER | Takes the outline of the board from `pcb` and writes `cut.json`. |
| 5 | CNC | Takes `case.json` from `cad` and writes `part.json`. |

Then the board changes (a bigger outline). Opening the file shows `OUT OF DATE` for what took from `pcb` (CAD and LASER) and not for 3DP or CNC, which took from the case. When CAD takes the new outline, it is up to date, and what took the old case from it (3DP and CNC) is the next to say so. Nobody rewrites the branch of another program: the notice is all the file does, and the person decides what to redo.

What the example does not show: the `manufacturing` branch with its `.eh3dproj` package (`manufacturing_update`), signatures (`sign_branch`) and the encryption of a branch (`encrypt_branch`, record 0005); each has its own tests in `crates/project/tests`.

Not done: no real program of the suite writes its branch with these kits yet except where its own repository says so; this example only shows that the container supports the flow.
