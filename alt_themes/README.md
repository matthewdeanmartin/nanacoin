# Six ways home

Six separate Angular applications, plus a static comparison gallery. These are interaction experiments, not interchangeable CSS themes. Nothing imports the evolving `nanacoin_ui` application.

[Explore the published gallery](https://matthewdeanmartin.github.io/nanacoin/alt_themes/).
The Pages workflow tests and builds both projects on pushes to `main` affecting
`alt_themes/`, `nanacoin_ui/`, or the workflow itself. It publishes this gallery
at `/nanacoin/alt_themes/` alongside the main demo at `/nanacoin/`.

## Run

From `alt_themes`:

```sh
npm ci
npm run start:pocket
# Or start:gazette, start:workshop, start:orbit, start:terminal, start:bazaar
```

Each development command serves that application at http://127.0.0.1:4200. To run multiple at once, append `-- --port 4201` (and so on).

To compare all six:

```sh
npm run build
python -m http.server 4300 --directory dist --bind 127.0.0.1
```

Open http://127.0.0.1:4300. The gallery links to all six. `dist/<theme>/` is also independently deployable to any static host. Relative base URLs support deployment below a repository subpath. Each theme has its own Angular entry point, component, HTML, and stylesheet. The build script puts deployable files at the theme root; Angular's original `browser/` output is also retained. The gallery link in an independently deployed theme leads to its host's parent directory; it is intended for the combined deployment.

## The experiments

| App | Starting point | Distinct interaction |
| --- | --- | --- |
| Pocket | Who do you want to pay? | Dedicated phone layout, recipient → number pad → review, bottom navigation, bottom-sheet dialogs. Desktop intentionally presents a pocket-sized app rather than stretching it. |
| The Gazette | What's happening at home? | Newspaper front page, editorial columns, classifieds, personal account statement. |
| Workshop | What can we get done? | Searchable opportunity board with open offers and settled deals in separate lanes. On narrow screens the lanes scroll horizontally. This is a deal pipeline, not a chore-completion tracker. |
| Orbit | Who is this exchange with? | Circular family selector, person-specific listings, shared transaction history, direct payment to that person. |
| Terminal | What do I want to do? | Command interpreter, dense market book, receipts, account metrics. Ctrl/⌘ K focuses the command line. |
| Bazaar | What would make my day? | Product browsing, intent categories, search, session-only favorites, seller listing creation. |

## Core functionality

All six support switching demo people, viewing balances and receipts, sending coins, buying sell listings, offering on requests, accepting offers as the owner, and posting buy/sell listings. A review dialog or review step precedes payment. Failed transactions surface the ledger's error and preserve balances. Purchasing your own listing, insufficient funds, and repeat settlement are rejected by the copied ledger.

Try a complete workflow: as Sam, offer to help on a request. Switch to the request's owner using **Explore as**, open **Offers**, and accept. Switch back to Sam to see the payment. In Workshop the offer moves from *In conversation* to *Deal done*. In Terminal, try `help`, `balance`, `market`, `history`, `send ivy`, `as mom`, `offers`, `new`, or `clear`. Commands never silently send money; `send` opens a reviewable payment form.

## Frozen demo boundary

`frozen/` contains verbatim copies of the existing demo ledger, seed, lending/lotto/commerce modules and their small dependency closure from `nanacoin_ui/src/app`, captured October 25, 2026. `demo/demo.ts` is the original public-demo variant. They preserve the original seeded people, listings, history, decimal precision and accounting rules. `shared/state.ts` is a small Angular adapter calling that copied ledger directly; these apps do not use live API endpoints or the main app's auth/storage. `shared/kit.ts` contains common transactional dialogs and receipt/listing primitives, while each app owns its navigation, layout and workflow.

The six demos share this **local frozen snapshot**, not a live dependency on the main app. Build outputs are separate. In-memory changes do not cross tabs/themes or survive reload. No storage migrations, production compatibility layer, external fonts, or external image requests are needed. Abstract market illustrations are decorative; actual prices, people, listings and history come from the demo seed.

Scope intentionally excludes administration, lending, lottery, currency exchange, real authentication, and full chore fulfillment. History displays the latest 100 account entries. Favorites are local UI state and reset on reload. A theme's reset clears its ledger; a page reload clears all UI state as well.

## Verification

```sh
npm test
npm run build
```

The focused transaction check exercises exact fractional transfers, invalid/overdrawn payments, self-payment rejection, offer ownership, two-person settlement, purchase, duplicate submission rejection, balanced postings and reset. Every build uses Angular strict template checking. `package-lock.json` freezes the toolchain for reproducible installs.
