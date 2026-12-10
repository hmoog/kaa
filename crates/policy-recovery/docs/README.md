# Documents

| Document | What it covers |
| --- | --- |
| [controller.md](controller.md) | The script rule by rule, with the test that shows each rule. What the compiler writes for `emits next`. A slot closed by the closed policy. Where a controller stands beside an account and without one. The order of openings. How controllers nest. How the library of whatever signs uses the controller as a policy: the two policy constructors and what each refuses, and why a policy that changes is signed for only in a plan marked as a repair. What the controller costs, with the fixture and with a key chain in the slots. **Start here.** |
| [security.md](security.md) | What is established and by which test, with the fixture in the slots and with a real signature scheme there. What the two libraries check, and what their checks do not cover. What the script leaves open: the recovery path as a master key, why no script judges a name, the controller's own ID in a slot, the account's ID in the spend slot, names that no output carries, one output in both slots, where the successor stands. Races and history. What happens to a spend controller that was replaced. Assumptions, and what is not established. |

Elsewhere in the package:

| Document | What it covers |
| --- | --- |
| [../README.md](../README.md) | What this is, the two paths, the slots, chains of recoveries, the composition with a real signature scheme and its walkthrough, the measured numbers, how to build and test, pinned versions. |
| [../tests/README.md](../tests/README.md) | The six test files, the fixture, the helpers for the tests that sign, how a refusal is checked, and what the tests do not show. |
| [../examples/README.md](../examples/README.md) | The walkthrough `chain.rs`: what it shows step by step and how to run it. |
| [../contracts/README.md](../contracts/README.md) | The contract file and its generated Silverscript. |
| [../src/README.md](../src/README.md) | The Rust crate. |

## Figures

| Figure | Shows |
| --- | --- |
| [images/paths.svg](images/paths.svg) | An account, its recovery policy and the two slots, with what each path returns. |
| [images/slots.svg](images/slots.svg) | What may stand in a slot: a sigscheme, the closed policy, another recovery policy. |
| [images/chain.svg](images/chain.svg) | Three levels, the last naming a closed policy, and the inputs of two repairs the tests run. |
| [images/repair.svg](images/repair.svg) | A repair with a key chain at every level: three levels, and the inputs of the two repairs the walkthrough runs. |

The figures are plain hand-laid-out SVG with their own background, so
they read the same in light and dark themes. A label in a figure states
a rule in words. The rules as the script spells them are in
[controller.md](controller.md).
