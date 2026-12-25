# NanaCoin agent instructions

## The data on the boards is real

`nanacoin.local` is a working household bank with members, balances and a transaction
history (11 members and 26 transactions on December 20, 2026). Losing or corrupting that
ledger is the worst thing you can do in this repo.

- **Stored data must survive every firmware update.** Read
  [FORWARD_COMPATIBLE_DATA_CHANGES.md](nanacoin_rs/spec/FORWARD_COMPATIBLE_DATA_CHANGES.md)
  before you change anything in `journal.rs`, `journal/checkpoint.rs` or
  `journal/archive.rs`. The format is positional: a field added in the middle of a struct
  makes an old ledger unreadable.
- Append new `Command` variants and new checkpoint rows. Never insert, reorder, renumber or
  remove existing ones.
- Prove it: open a fixture written by the *previous* firmware (`tests/fixtures/`) and check
  the balances. A test that writes and reads with the new code proves nothing.
- Never reset, reseed or re-provision a board. `make provision` erases the ledger; it is for
  a brand-new board only, and only the owner runs it.
- Never flash or erase a board unless the owner asked for that in this conversation.
- Demo data, desktop state and test ledgers you created yourself are disposable.

An older version of this file said there were no users and all data was disposable. That is no
longer true. Ignore specs that still assume it.

## What must always hold

- Money is conserved. Every balance is explained by the journal.
- A retried payment happens once. Idempotency keys carry the money epoch (`m<epoch>`).
- A power cut at any moment leaves the ledger readable.

## Where things are

| Path | What |
|---|---|
| `nanacoin_rs/` | The server: ledger, API and firmware. Start with its `README.md` and `DEPLOY.md`. |
| `nanacoin_ui/` | The Angular client. Its design rules are enforced by `npm run design:check`. |
| `alt_themes/` | Alternative skins of the client. |
| `nanacoin_load/` | Load tests (Python, Locust). |
| `archive/` | The retired TinyGo version. Do not change it. |

`nanacoin_rs/src/cobol.rs` and `src/cobol/` are an optional banking kernel; normal builds leave them
out. `src/domain.rs` is the bank itself.

Installing, undoing and checking firmware: `nanacoin_rs/DEPLOY.md`.

The server uses `../microcontroller/miniframework`, so clone `microcontroller` beside this repo.

## Commands

```sh
make setup                    # install the client's packages
make test                     # client and server tests
make -C nanacoin_rs check     # the server's full gate: fmt, clippy, tests, smoke
make -C nanacoin_rs run       # API on http://127.0.0.1:8080
make -C nanacoin_rs run-bundle  # UI and API together
make -C nanacoin_rs firmware BOARD=s3  # the board image; never touches a board
```

Run `make -C nanacoin_rs check` and `make test-ui` before you call a change done. GitHub Actions
runs the same ones.

Leave commits, branches and tags to the owner unless asked. No co-author or generated-by lines.
