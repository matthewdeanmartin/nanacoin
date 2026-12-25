# Install NanaCoin on a board

There is one bank today: **`BOARD=s3`**, `nanacoin.local`, an ESP32-S3 N16R8 with MAC
`ac:a7:04:2c:2c:04`. Its ledger is real. The `s2` and `p4` profiles still build but have no board;
the boards they once named now run housemetrics and mastomini. The `s2` image has outgrown that board.

[The board guide](../../microcontroller/miniframework/docs/BOARDS.md) explains the commands. What was installed before is in
[DEPLOY_LOG.md](DEPLOY_LOG.md).

## Update

In Git Bash, in `nanacoin_rs/`:

```bash
make check                              # the same gate as GitHub
make firmware BOARD=s3                  # builds the site and the image; with HTTP/2 (HTTP2=0 leaves it out)
make image-check BOARD=s3
make update BOARD=s3 PORT=COM9
make probe-board BOARD=s3 ADDRESS=192.168.1.158
```

`make undo BOARD=s3 PORT=COM9` puts the previous firmware back.

`probe-board` does the common probe and also checks that the ledger balances, and that the public
notebook and Board Health answer. Then look for yourself: open the Notebook in a private window, sign
in, and check that the members and balances are still there. Do not make a payment to prove a
deployment.

## Once: room for crash reports

Firmware from December 2026 knows a layout with three more partitions: `coredump`, and `otadata` and
`ota_1` for a second copy of the app. Everything the board already has, the ledger included, stays
where it is. The firmware runs with either layout, so update first and do this when convenient:

```bash
make relayout BOARD=s3 PORT=COM9                                  # prints the plan
make relayout BOARD=s3 PORT=COM9 CONFIRM_MAC=ac:a7:04:2c:2c:04    # does it
```

It copies the ledger and settings to `.local/board-copies/` first, and compares them at the end.
Afterwards a crash is described in the log at the next start (`/api/v1/log.txt`).

## Rules

- Never erase or provision a board that holds a ledger, and never change a partition's place or size.
- If a check refuses the board, stop. Do not edit `boards.py` to make it pass.
- Never print passwords, keys or tokens, or household transactions, in a report.
- The deployment is done when the probe of **the same board** passes, not when the write succeeds.
- Do not reset the economy, close the journal, rotate certificates or load demo data to fix or prove
  a deployment.

## When something looks wrong

| Symptom | Action |
|---|---|
| "Port is the ... board", or the MAC is not the recorded one | Wrong board. Find the right port. |
| Partition layout refused | Stop. This is not a NanaCoin bank, or not one this version knows. |
| The image lacks the marker, has the wrong chip, or is too large | Build again for the right board. Never enlarge a partition to fit. |
| Port in use | Close the serial monitor and try again. |
| The probe fails after a good write | `make boot-log BOARD=s3 PORT=COM9`, then check the address and Wi-Fi. `make undo` if needed. |
| The certificate is refused | Look at `certs/`. Never skip the check, and do not rotate certificates. |
| The ledger is unbalanced, or the household looks empty | Stop. Write nothing. Check that this is the right address, and keep the evidence. |
| The board does not start | Count the blinks (below), and read `http://<ip>:8080/` for step 5 and later. |

## The status light

On the S3, set `NANACOIN_STATUS_LED_PIN=48` (or `38`, or `off`) in the ignored `.env`. Pick the pin
from the board's documentation; firmware cannot detect a light.

| Light | Meaning |
|---|---|
| White 1.5 s, gap, short white flashes | Started. The flashes give the previous reset: 1 power on, 2 reset or USB, 3 crash, 4 watchdog, 5 brownout, 6 other |
| Pulsing blue | Waiting for Wi-Fi |
| Dim white | Wi-Fi is up, still starting |
| Cyan Morse message, three green blinks | Healthy |
| Amber | mDNS failed (use the IP address), or a recent memory or TLS error |
| Red, blinking N times | Start failed at step N; the steps are in the next table |
| Solid red | Storage failed, or the server stopped making progress |

A lit power lamp does not prove the program runs. If only that is lit, try the other USB socket or
cable.

### One blue LED (the S2 profile)

The S2 Mini's only light is a small blue LED on GPIO15 (there is no power
lamp; no light at all means no power, a charge-only cable, or download mode).

| Light | Meaning |
|---|---|
| On 1.5 s, gap, then 1–6 quick flashes | Firmware started; flashes = previous reset (1 power-on, 2 reset/USB, 3 crash, 4 watchdog, 5 brownout, 6 other) |
| Slow: 1 s on, 1 s off | Joining Wi-Fi |
| Solid on | Wi-Fi up, server starting |
| Morse rotation and three blinks | Healthy and serving (same messages as the S3's RGB light) |
| Mostly on: 1.75 s on, 0.25 s off | Serving but degraded (mDNS failed or a recent allocation/TLS error) |
| Fast, 5 per second | Server stalled or storage failed |
| **N blinks, 1.6 s dark, repeat** | Startup failed at step N. miniframework's steps: 1 system/event loop, 2 system NVS, 3 Wi-Fi driver, 4 Wi-Fi join, 5 time/mDNS, 6 app setup, 7 web server. NanaCoin's (between 6 and 7): 8 ledger partition, 9 journal storage, 10 ledger replay, 11 background tasks |

For a startup failure at step 5 or later, Wi-Fi is already up and the board
keeps it up: `curl http://<board-ip>:8080/` returns the exact error with
internal-RAM and PSRAM figures (both boards). Find the IP from the router, or
ping-sweep and look for the MAC in `arp -a`.

### Healthy messages

The current firmware rotates three administrator-editable messages from
**Household → Light**. The defaults and timing are documented in README.md.
They are saved as one bounded `ncmeta/led_phrases` setting, separate from the
financial journal. Routine application-only upgrades preserve them. Do not
change live messages or financial records merely to prove a deployment; use
the ordinary read-only boot and probe checks. Startup and faults take priority.

## A brand-new S2 or P4 bank

First record the new board's MAC in `scripts/boards.py`. This is only for a board that is **not yet a NanaCoin bank** (the S2 Mini arrived with
MicroPython). This erases the whole chip, including anything the old firmware
stored, then writes the bootloader (`0x1000` on the S2), partition table
(`0x8000`) and application (`0x10000`). It is never part of a routine upgrade.

```bash
bash scripts/provision.sh s2 "$PORT" --dry-run   # builds and checks inputs only
# BOOT+RST into download mode, find the port again, then:
bash scripts/provision.sh s2 "$PORT"
# equivalent: make provision BOARD=s2 PORT="$PORT"
```

`provision.py` refuses:

- a chip whose type or MAC is not the recorded S2 (the S3 bank is named if it
  is the S3's MAC);
- a chip that already has **any** NanaCoin bank layout, because that chip holds
  a ledger. Upgrade it with `make update` instead. `--replace-existing-bank`
  exists only for an owner's explicit decision to discard that bank's ledger;
  automation must never add it on its own;
- a bootloader, partition table or image that is not the S2 build.

After provisioning:

1. The board restarts, joins Wi-Fi and advertises `nanacoin-s2.local`.
2. Open `http://nanacoin-s2.local/trust`. Devices that already trust the
   household CA need nothing new.
3. Open `https://nanacoin-s2.local/` and create the second bank's household,
   its administrator and **its own currency name**. Do not reuse the S3's
   currency name; the two banks' coins are different currencies.
4. Run the strict probe with `--board s2`.
5. Record the board's DHCP address here for future probes.
