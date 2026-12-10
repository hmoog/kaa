# Tests

What the account and the address enforce, shown by running transactions in
Rusty Kaspa's script engine with covenant rules on. That is local
execution, not acceptance by a node.

Every controller in these tests is of the **open type**
([`contracts/open.ag`](contracts/open.ag)), a fixture that checks
nothing. Anybody can spend an account that names such a controller. That
is the point: whatever still holds is enforced by the framework's two
scripts alone, and whatever does not is a type's job. Never name an
output of the open type in a real account.

[`contracts/router.ag`](contracts/router.ag) is a second fixture: a
controller that holds no key and pulls in one of two other controllers.
It verifies nothing itself, and in these tests the controllers it names
are of the open type. It shows that types compose with the framework's
two scripts as they are. It is not a shipped type.

| File | Tests | What it shows |
| --- | ---: | --- |
| [`account.rs`](account.rs) | 8 | Opening and its verification. The account is spent only beside the output it names, at the input right after it, at any input, and comes back as the one output bound to it, at any output, with its value. It takes the controller ID its witness names, never zero. An account that names itself is frozen, and the library refuses to build that move. |
| [`checks.rs`](checks.rs) | 4 | What the library refuses before anything is signed: an account not followed by the controller it names, or with no successor bound to it, two, or one bound to another input, while one at any output passes; two accounts that name one controller; an account entered at an index the transaction does not stand at; a policy that holds the input before it behind an input that changes, or behind an input that authorizes no output. Each refused layout is run too, and the script refuses it, except where the open type asks nothing. |
| [`address.rs`](address.rs) | 6 | The receive address depends on the account ID alone, and the library gives account ID zero no receive script or address. A deposit is an ordinary payment. A coin leaves only beside its account. With an open controller, anybody moves it: the trust statement. |
| [`authorized.rs`](authorized.rs) | 5 | What the script engine and the compiler guarantee about the outputs an input authorizes. The engine gives an input only the outputs bound to it under its own covenant ID, wherever they stand, and never an output without a binding, one bound to another input, or the first output of a new lineage. An output under an ID its input does not carry starts a lineage with the ID the engine derives, or the whole transaction is invalid. Every entry of every checked-in script that emits a successor requires exactly one authorized output and takes it as the successor. So a second output bound to the account or to its controller is refused wherever it stands, and a script that finds the account's successor through its binding finds it in every order of the outputs, never a decoy. |
| [`necessity.rs`](necessity.rs) | 6 | Each `require` removed from a copy of the contracts, with a transaction that then gets through. One rule has no attack, and the file says why. |
| [`generated.rs`](generated.rs) | 3 | The checked-in Silverscript is current. One actor and one entry per app. 147 and 59 bytes. |
| [`costs.rs`](costs.rs) | 2 | Witness bytes and script units of the account and of each coin, the same under every type. What moving tokens of the reference program adds. |
| [`kcc20.rs`](kcc20.rs) | 14 | KCC-20 tokens held by an account. They arrive without the account, in both owner forms. They move beside a coin or beside the account, several at once, two tokens in one transaction, and with the account away from input 0. Every attempt to move them without the account beside the controller it names is refused, and that rests on one rule of each script. The token keeps its own rules. With an open controller, anybody moves them. |
| [`router.rs`](router.rs) | 11 | A policy, a controller that names another, one level below the account. The router fixture names a spend controller and a recovery controller and asks for one of them as an input, as an account asks for its controller. The spend path changes neither the router nor the account. The recovery path replaces the names, needs no account in the transaction, and may move the account away. It does not judge the names: zero, or a name no output carries, closes the path that names it. What it costs: 388 bytes per payment. |

```sh
cargo test                       # everything, 59 tests
cargo test --test necessity      # one file
cargo test --test costs -- --nocapture   # prints what it measures
```

## The token in the token tests

`kcc20.rs` and one test of `costs.rs` need the KCC-20 reference
implementation: the submodule `upstream/kcc20-reference` (commit
`27f8403`), unmodified. They fail without it. The tests compile its source and accept the result only if every
script is the one the reference publishes.

That program is its authors' reference implementation of a draft
standard. It was not written or reviewed here, and the tests say nothing
about any deployed token. What they show is how the framework's two
scripts and such a token behave together.

[`common/mod.rs`](common/mod.rs) holds the fixtures. Every key and UTXO
in it is a public test value. `raw` builds transactions by hand, without
the Argent runtime, so that a test can build what the runtime would
refuse to. The token fixtures are a public minter of the reference
program, a key holder's transfer, and `token_spend`, which lays a
transfer out inside a transaction of an account. `try_token_spend`
returns the runtime's error instead: the runtime runs every input in the
script engine before it hands out a transaction, and names the first
input that refused.
