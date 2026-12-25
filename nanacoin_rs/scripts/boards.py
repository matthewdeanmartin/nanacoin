"""The NanaCoin banks. Every build, deploy, provision and probe step reads
its board from here, so one board's image, certificate, bundle or hostname can
never be used for the other.

The checks themselves are miniframework's boardsafe (tools/boardsafe); this
file is NanaCoin's registry for them. Replacing a physical board is a
deliberate edit to `mac` below.
"""
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[1]
FRAMEWORK_TOOLS = ROOT.parents[1] / 'microcontroller' / 'miniframework' / 'tools' / 'boardsafe' / 'src'
if str(FRAMEWORK_TOOLS) not in sys.path:
    sys.path.insert(0, str(FRAMEWORK_TOOLS))

from boardsafe.boards import Board, pick  # noqa: E402

BOARDS = {
    'p4': Board(
        # No board: e8:f6:0a:e3:6f:a2, once meant for this, is the mastomini server.
        id='p4', name='Meshnology ESP32-P4-WIFI6 (new household)', app='nanacoin', chip='esp32p4',
        target='riscv32imafc-esp-espidf', flash_size='32MB', bootloader_offset=0x2000,
        hostname='nanacoin-p4.local', mac='', target_dir='C:/tmp/ncr-p4',
        binary='nanacoin-esp32', sdkconfig='boards/p4/sdkconfig.defaults', partitions='boards/p4/partitions.csv',
        web_dir='.embuild/web-p4', cert='nanacoin-p4-ca-signed', ca='certs/home-ca.crt',
        root=ROOT, before='default_reset'),
    's3': Board(
        id='s3', name='ESP32-S3-N16R8 (first bank)', app='nanacoin', chip='esp32s3',
        target='xtensa-esp32s3-espidf', flash_size='16MB', bootloader_offset=0x0,
        hostname='nanacoin.local', mac='ac:a7:04:2c:2c:04', target_dir='C:/tmp/ncr',
        binary='nanacoin-esp32', sdkconfig='sdkconfig.defaults', partitions='partitions.csv',
        older_partitions=('partitions-v1.csv',),
        web_dir='.embuild/web', cert='nanacoin-ca-signed', ca='certs/home-ca.crt',
        root=ROOT, before='default_reset'),
    's2': Board(
        # No board: 80:65:99:f0:1c:9c, once this one, now runs housemetrics.
        id='s2', name='ESP32-S2 Mini (second bank)', app='nanacoin', chip='esp32s2',
        target='xtensa-esp32s2-espidf', flash_size='4MB', bootloader_offset=0x1000,
        hostname='nanacoin-s2.local', mac='', target_dir='C:/tmp/ncr-s2',
        binary='nanacoin-esp32', sdkconfig='boards/s2/sdkconfig.defaults',
        partitions='boards/s2/partitions.csv', web_dir='.embuild/web-s2',
        cert='nanacoin-s2-ca-signed', ca='certs/home-ca.crt', root=ROOT,
        # The S2 has no bridge chip: an operator puts it in ROM download mode.
        before='no_reset'),
}


def board(name):
    """Look up a board; there is deliberately no default."""
    return pick(BOARDS, name)


if __name__ == '__main__':
    # Shell helper: python scripts/boards.py s2 target
    if len(sys.argv) != 3:
        raise SystemExit('Usage: python scripts/boards.py <s3|s2|p4> <field>')
    value = getattr(board(sys.argv[1]), sys.argv[2])
    print(value() if callable(value) else value)
