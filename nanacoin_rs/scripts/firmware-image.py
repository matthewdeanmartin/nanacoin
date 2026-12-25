"""Offline conversion and board/size gate. Run with a Python that has esptool 4.x.

Usage: firmware-image.py s3|s2|p4 <elf>
"""
import pathlib
import shutil
import subprocess
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from boards import BOARDS, board  # noqa: E402
from boardsafe import image as boardsafe_image  # noqa: E402


def check_image(b, image: pathlib.Path):
    """Refuse an application image that is not this board's NanaCoin build
    (chip ID, board marker, no other bank's marker, fits the app partition)."""
    return boardsafe_image.check_image(b, image, BOARDS.values())


def main():
    if len(sys.argv) != 3:
        raise SystemExit('Usage: firmware-image.py s3|s2|p4 <elf>')
    b = board(sys.argv[1])
    elf = pathlib.Path(sys.argv[2]).resolve()
    image = elf.with_suffix('.bin')
    subprocess.run([sys.executable, '-m', 'esptool', '--chip', b.chip,
                    'elf2image', '--flash_mode', 'dio', '--flash_size', b.flash_size,
                    '--output', str(image), str(elf)], check=True)
    try:
        size = check_image(b, image)
    except ValueError as error:
        raise SystemExit(str(error)) from None
    # The names boardsafe uses (make relayout).
    out = elf.parent
    builds = sorted(out.glob('build/esp-idf-sys-*/out/build'), key=lambda p: p.stat().st_mtime)
    if not builds:
        raise SystemExit('No esp-idf-sys build output beside the firmware')
    shutil.copyfile(builds[-1] / 'bootloader/bootloader.bin', out / 'bootloader.bin')
    shutil.copyfile(builds[-1] / 'partition_table/partition-table.bin', out / 'partition-table.bin')
    print(f'Board {b.id} firmware: {image} ({size} / {b.app_size()} bytes, {b.hostname}). No board accessed.')


if __name__ == '__main__':
    main()
