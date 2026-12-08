# Documents

| Document | What it covers |
| --- | --- |
| [account.md](account.md) | The two scripts rule by rule, the address, opening an account, the frame of every transaction. |
| [types.md](types.md) | The interface between the framework and an account type: what a type may rely on, what it owes, how to build and test one. **Start here to write a type.** |
| [tokens.md](tokens.md) | How an account holds and moves KCC-20 tokens: the two owner forms, a transfer inside a transaction of the account, what the framework gives and what a type must add, measurements. |
| [security.md](security.md) | The trust statement, each property with the test that shows it, assumptions, and what is not verified. |
| [open-questions.md](open-questions.md) | What is undecided or unsolved. |

## Figures

| Figure | Shows |
| --- | --- |
| [images/account.svg](images/account.svg) | The account, its controller and its holdings, and who requires whom. |
| [images/transaction.svg](images/transaction.svg) | One transaction and which script checks what. |
| [images/types.svg](images/types.svg) | An account moving from one type to another. |
| [images/tokens.svg](images/tokens.svg) | One transaction that moves KAS and KCC-20 tokens, and which script checks what. |

The figures are plain hand-laid-out SVG with their own background, so
they read the same in light and dark themes.
