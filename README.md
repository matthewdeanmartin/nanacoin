# NanaCoin

A household currency you can actually run. Nana issues the money, everyone
spends it on chores and favours, and the whole thing lives on a microcontroller
stuck to the side of the fridge.

Name and idea from the [SMBC comic](https://www.smbc-comics.com/comic/nanacoin).

**NanaCoin is not cryptocurrency.** No blockchain, no mining, no consensus, no
wallets, no distributed anything. It is one small server that applies
double-entry transactions and answers questions about them — closer to a shared
spreadsheet with an honest referee than to Bitcoin.

**[Try the demo](https://matthewdeanmartin.github.io/nanacoin/)** — the real
client with a seeded household and an in-memory ledger, running entirely in
your browser. No board, no sign-up, no server.

**[Explore six alternative interfaces](https://matthewdeanmartin.github.io/nanacoin/alt_themes/)**
— independent demos with a shared frozen household ledger, from Pocket to Terminal.

## Who it is for

Families and housemates who want a play currency with real rules: pocket money
that is tracked, chores that pay, a marketplace where a sibling can sell you
their dessert. And, honestly, it is for people who want to see how far a $10
board can be pushed — the interesting engineering here is fitting a correct
ledger into a few hundred kilobytes of RAM.

Nana is the trusted authority. She issues and retires currency, reverses
mistakes, and can disable an account. Everyone else holds a balance, transfers
to each other, lists things for sale, haggles over offers, and trades coins for
(pretend) dollars at a posted exchange rate.

## How it works

There are two ways to deploy it, and neither board is required to try it — the
ledger runs on a laptop first, which is where most people should start.

### One board

The Rust firmware embeds the built Angular site as read-only flash assets and
serves it alongside the API, from the same origin. One board, one address,
nothing else to host.

```text
              ESP32-S3-N16R8
              16MB flash, 8MB PSRAM
              Rust

              https://nanacoin-rs.local/        the site
              https://nanacoin-rs.local/api/v1  the ledger and the money
                          |
                      the browser
```

### Two boards

Or split them: a second, smaller board serves the site, and the board holding
the money does nothing but hold the money.

```text
   ESP32-S2 Mini                    ESP32-S3-N16R8
   4MB flash, 2MB PSRAM             16MB flash, 8MB PSRAM
   MicroPython                      Rust
   http://nanacoin.local/           https://nanacoin-rs.local/api/v1
   serves the Angular bundle        the ledger, the API, the money
          \                                    /
           \                                  /
            `------->  the browser  <--------'
```

This is the older arrangement and still the more conservative one: keeping HTML
off the ledger board makes its memory budget easier to reason about. It is also
the only option for the TinyGo firmware, which cannot host the site — TinyGo's
ESP32-S3 target uses internal SRAM only and cannot reach the board's 8MB PSRAM,
so there is nowhere to put the bundle. That changes when
[upstream PSRAM support](https://github.com/tinygo-org/tinygo/pull/5554) lands;
see [`archive/nanacoin_go/spec/PSRAM_EPIC.md`](archive/nanacoin_go/spec/PSRAM_EPIC.md).

## Projects

See [CONTRIBUTING.md](CONTRIBUTING.md) for tests and HTML coverage reports,
[SECURITY.md](SECURITY.md) for private vulnerability reporting, and
[spec/roadmap.md](spec/roadmap.md) and [spec/PROPOSAL.md](spec/PROPOSAL.md) for plans.

| Directory | What it is |
|---|---|
| [`nanacoin_rs/`](nanacoin_rs/) | **The active implementation.** The ledger and JSON API in Rust, for desktop and ESP32-S3. |
| [`nanacoin_ui/`](nanacoin_ui/) | **The active browser UI.** One Angular client for the Rust API, firmware bundle and static demo. |
| [`archive/nanacoin_go/`](archive/nanacoin_go/) | Archived Go/TinyGo implementation, retained for reference and possible future work. Outside active builds and tests. |
| [`nanacoin_web/`](nanacoin_web/) | MicroPython static host that serves the Angular bundle from an ESP32-S2. |
| [`nanacoin_load/`](nanacoin_load/) | Load lab: Python 3.14 and Locust, with HTML reports. Answers "does the board fall over?" |

## Install

You need [Rust](https://rustup.rs/) 1.88+ and [Node](https://nodejs.org/) for
the client. Nothing else for the laptop version.

```bash
git clone https://github.com/matthewdeanmartin/nanacoin.git
cd nanacoin
```

Building firmware additionally needs the Espressif toolchain — ESP-IDF v5.5.3
and the Xtensa Rust toolchain. [`docs/basic_setup/`](docs/basic_setup/) walks
through that from unboxing, including the parts that go wrong.

## Run it

Start the API on your laptop:

```bash
cd nanacoin_rs
make run                      # http://127.0.0.1:8080
```

Then the client, in another terminal:

```bash
cd nanacoin_ui
npm ci                        # first time only
npm start                     # http://localhost:4200
```

Open <http://localhost:4200>. A fresh install has no household: the client
walks you through creating one and choosing Nana's username and PIN. From
there, add members and start issuing money.

To put it on a board instead:

```bash
cd nanacoin_rs
make firmware BOARD=s3                 # builds the Angular site into the image too
```

Flashing is a separate, deliberate step — see
[`docs/rust/workflow.md`](docs/rust/workflow.md). The result serves both the
site and the API at `https://nanacoin-rs.local/`, so the board is the whole
deployment.

## Hardware known to work

Both boards below have been flashed, run, and load-tested — these are measured,
not aspirational.

| Board | Chip | Role | Notes |
|---|---|---|---|
| ESP32-S3-N16R8 | ESP32-S3 | Ledger, API **and site** | 16MB flash, 8MB octal PSRAM, dual core. Serves HTTPS on four concurrent TLS sockets. This board alone is enough. |
| DiGiYes ESP32-S2 Mini V1.0.0 | ESP32-S2FN4R2 | Site host, two-board setup | 4MB flash, 2MB PSRAM, native USB only. Optional. |

The S3 firmware has run a mixed read/write load for an hour without a reboot,
holding a flat heap and a constant largest-free-block. The load lab in
[`nanacoin_load/`](nanacoin_load/) is how that gets checked, and
[its FINDINGS.md](nanacoin_load/FINDINGS.md) records what each board actually
did.

No soldering, no GPIO wiring, no sensors. If it needs a breadboard, it is not
this project.

## Troubleshooting

**Firefox: "CORS request did not succeed" from a web client hosted elsewhere**
(for example Mawkingbird). Firefox's Local Network Access checks each request
a public site makes to your home network; while a check is pending it can drop
a shared HTTP/2 connection and every request on it. Exempt only the board:
`about:config` → `network.lna.skip-domains` = `nanacoin-rs.local` (comma-separate
several), then restart Firefox. Pages served by the board itself are not
affected.

## Documentation

Full write-up in [`docs/`](docs/) — build it with `cd docs && make serve`.

- **[Basic Setup](docs/basic_setup/index.md)** — ESP-IDF from unboxing to
  serving a page, including the failures along the way
- **[Rust and NanaCoin](docs/rust/index.md)** — the active implementation:
  build, memory and ownership, domain and concurrency, NVS storage, diagnostics
- **[TinyGo and NanaCoin](docs/tinygo/index.md)** — the original firmware, its
  web framework, memory budgets and load testing

## Credits

Built by [Matthew Dean Martin](https://github.com/matthewdeanmartin).

The name, and the idea of a grandmother running a household economy, come from
Zach Weinersmith's [SMBC comic](https://www.smbc-comics.com/comic/nanacoin).

Standing on: [TinyGo](https://tinygo.org/), [esp-idf-svc](https://github.com/esp-rs/esp-idf-svc)
and the [esp-rs](https://github.com/esp-rs) project, [Espressif's ESP-IDF](https://github.com/espressif/esp-idf),
[MicroPython](https://micropython.org/), [Angular](https://angular.dev/) and
[Locust](https://locust.io/). The TinyGo networking stack uses
[soypat/lneto](https://github.com/soypat/lneto) and
[espradio](https://github.com/tinygo-org/espradio), with local patches in
[`archive/nanacoin_go/patches/`](archive/nanacoin_go/patches/).

MIT licensed — see [LICENSE](LICENSE).
