# Design

kaa adds two scripts to Kaspa, the account and the address, and leaves
everything else to modules called controllers. This document explains
each concept on its own.

## An ordinary P2SH address

A coin of an account is an ordinary UTXO at an ordinary P2SH address. It
differs from any other P2SH coin only in what its script checks:

```mermaid
flowchart LR
    subgraph today ["Today"]
        direction TB
        t1["P2SH address"] --> t2["script: a signature<br/>by key K"]
    end
    subgraph kaa ["kaa"]
        direction TB
        k1["P2SH address"] --> k2["script: the account with ID A<br/>is spent in this transaction"]
    end
```

The address script holds the account ID and nothing else, so the address
never changes. Senders pay it with any wallet. The signature check moves
out of the coin, to the controller of the account.

## The account

The account is one small covenant output. Its covenant ID is the account
ID, fixed when it is opened. It holds one value: the covenant ID of its
controller.

```mermaid
flowchart LR
    coins["coins at the address"] -- "spent only with" --> account["account A<br/>names controller C"]
    account -- "spent only with" --> controller["controller C"]
    classDef acc fill:#dbe8fb,stroke:#1d4ed8,color:#111
    classDef ctl fill:#fdf0d5,stroke:#b45309,color:#111
    class account acc
    class controller ctl
```

The account checks no signature. It requires three things:

- its controller stands at the input right after it;
- it comes back as one output, with its script and its value;
- the only thing that may change is the controller it names, and only to
  what the controller approves.

Everything else is the controller's decision.

## Receiving

A payment to the address creates a coin. It spends nothing of the
account, so payments never contend, and the coin is spendable as it is.

```mermaid
flowchart LR
    s1["payer 1"] --> address["address of account A"]
    s2["payer 2"] --> address
    s3["payer 3"] --> address
    account["account A"]
    classDef acc fill:#dbe8fb,stroke:#1d4ed8,color:#111
    class account acc
```

## Paying

A payment is one transaction. The account stands at any input with its
controller right after it. The coins it spends stand at any other
inputs. The controller checks a signature over the whole transaction.

```mermaid
flowchart LR
    subgraph inputs ["Inputs"]
        direction TB
        ia["account A"]
        ic["controller C"]
        i1["coin"]
        i2["coin"]
    end
    subgraph outputs ["Outputs"]
        direction TB
        oa["account A"]
        oc["controller C"]
        op["payment"]
        ox["change to the address"]
    end
    ia --> oa
    ic --> oc
    classDef acc fill:#dbe8fb,stroke:#1d4ed8,color:#111
    classDef ctl fill:#fdf0d5,stroke:#b45309,color:#111
    class ia,oa acc
    class ic,oc ctl
```

Each successor is the output bound to its input by Kaspa's covenant
binding, so outputs can stand in any order.

## Rotating a key

A sigscheme keeps its key in its own state. A spend can install the next
key. The controller keeps its covenant ID, so the account, its address
and its coins see no change.

```mermaid
flowchart LR
    before["controller C<br/>key K1"] -- "a spend signed by K1" --> after["controller C<br/>key K2"]
    classDef ctl fill:#fdf0d5,stroke:#b45309,color:#111
    class before,after ctl
```

## Changing the controller

The account can come to name another controller: another sigscheme, or
a policy. The current controller approves it like any other part of the
transaction. The account ID, the address and every coin stay.

```mermaid
flowchart LR
    before["account A<br/>names C1"] -- "a spend approved by C1" --> after["account A<br/>names C2"]
    classDef acc fill:#dbe8fb,stroke:#1d4ed8,color:#111
    class before,after acc
```

## Sigschemes and policies

Controllers come in two kinds.

- A **sigscheme** checks a signature. It names no other controller.
- A **policy** names other controllers and checks no signature. It is
  spent only beside the controller it names for the path taken.

```mermaid
flowchart LR
    account["account"] --> policy["policy"]
    policy --> s1["sigscheme"]
    policy --> s2["sigscheme"]
    classDef acc fill:#dbe8fb,stroke:#1d4ed8,color:#111
    classDef pol fill:#ece3fb,stroke:#6d28d9,color:#111
    classDef sig fill:#def5e5,stroke:#15803d,color:#111
    class account acc
    class policy pol
    class s1,s2 sig
```

A policy can name another policy, so rules compose. Every chain of names
ends in a sigscheme or in a policy that names nothing.

## Recovery

The recovery policy names a spend controller and a recovery controller.
Payments go through the spend controller and leave the policy as it is.
The recovery controller can install new names in the policy, for
example a fresh key after the old one is lost.

```mermaid
flowchart LR
    before["recovery policy<br/>spend: S1<br/>recovery: R"] -- "approved by R" --> after["recovery policy<br/>spend: S2<br/>recovery: R"]
    classDef pol fill:#ece3fb,stroke:#6d28d9,color:#111
    class before,after pol
```

The recovery controller can itself be a recovery policy, which gives
chains of recovery.

## Closing

The closed policy names nothing and refuses every transaction. A slot
that names it is closed. An account that names it never moves again,
and neither does what it holds.

```mermaid
flowchart LR
    account["account"] --> closed["closed policy<br/>refuses everything"]
    classDef acc fill:#dbe8fb,stroke:#1d4ed8,color:#111
    classDef pol fill:#ece3fb,stroke:#6d28d9,color:#111
    class account acc
    class closed pol
```

## Several accounts in one transaction

Each account stands right before its own controller. Their coins,
payments and successors can stand anywhere, in any order.

```mermaid
flowchart LR
    subgraph inputs ["Inputs"]
        direction TB
        a1["account A"]
        c1["controller of A"]
        a2["account B"]
        c2["controller of B"]
        coins["coins of A and B"]
    end
    classDef acc fill:#dbe8fb,stroke:#1d4ed8,color:#111
    classDef ctl fill:#fdf0d5,stroke:#b45309,color:#111
    class a1,a2 acc
    class c1,c2 ctl
```

A controller acts for one account per transaction.

## Tokens

A KCC-20 token names the account ID as its owner and moves only beside
the account, like a coin. Neither the account nor the address script
knows about tokens.

## Trust

An account is exactly as sound as the controller it names. A controller
must authenticate everything the transaction does with what the account
holds, return exactly one successor, and bind its signatures to itself.
[Writing a controller](../crates/account/docs/types.md) states these
rules in full.

## Details

| Topic | Where |
| --- | --- |
| The account and address scripts, rule by rule | [kaa-account](../crates/account/README.md) |
| One-time signatures as a sigscheme | [kaa-sigscheme-ots](../crates/sigscheme-ots/README.md) |
| Schnorr keys as sigschemes | [kaa-sigscheme-schnorr](../crates/sigscheme-schnorr/README.md), [kaa-sigscheme-schnorr-masked](../crates/sigscheme-schnorr-masked/README.md) |
| Recovery | [kaa-policy-recovery](../crates/policy-recovery/README.md) |
| Closing | [kaa-policy-closed](../crates/policy-closed/README.md) |
