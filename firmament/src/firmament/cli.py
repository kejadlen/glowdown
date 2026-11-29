"""Command-line entry point: `firmament play`, `light`, `preview`, `solve`, and `ledmap`."""

import argparse
import json
import sys
import time
from collections.abc import Callable
from itertools import count
from pathlib import Path
from typing import TextIO

from firmament.codes import MAX_LEDS
from firmament.ddp import PORT, DdpSender
from firmament.ledmap import GAP, MAX_DRIFT, MAX_SIDE, fit, ledmap
from firmament.pattern import (
    ALL_OFF,
    MIN_LEDS,
    SLOT_COUNT,
    SLOT_SECONDS,
    index_frame,
    slot_frame,
    strand_frame,
)
from firmament.positions import read_leds, write_leds

# Resend a static debug frame well inside WLED's 2.5 s realtime timeout.
LIGHT_RESEND_SECONDS = 1.0

type Send = Callable[[bytes], None]
type FrameForTick = Callable[[int], bytes]
type OnTick = Callable[[int], None]
type OnRebase = Callable[[float], None]
type Clock = Callable[[], float]
type Sleep = Callable[[float], None]
type ParseInt = Callable[[str], int]


def run(
    send: Send,
    frame_for_tick: FrameForTick,
    period: float,
    *,
    on_tick: OnTick = lambda _: None,
    on_rebase: OnRebase = lambda _: None,
    clock: Clock = time.monotonic,
    sleep: Sleep = time.sleep,
    limit: int | None = None,
) -> None:
    """Send one frame per `period` seconds, until interrupted or `limit` ticks."""
    next_at = clock()
    ticks = count() if limit is None else range(limit)
    for k in ticks:
        send(frame_for_tick(k))
        on_tick(k)
        next_at += period
        lag = clock() - next_at
        if lag <= 0:
            sleep(-lag)
        elif lag > period / 2:
            # Catching up would leave the next frame too short (for the pattern, too short to
            # decode), so start a fresh schedule.
            on_rebase(lag)
            next_at = clock()


def main(argv: list[str] | None = None) -> int:
    parser = _parser()
    args = parser.parse_args(argv)
    if args.command == "preview":
        return _preview(parser, args)
    if args.command == "solve":
        return _solve(parser, args)
    if args.command == "ledmap":
        return _ledmap(parser, args)
    try:
        frames = _frames(args)
    except ValueError as e:
        parser.error(str(e))

    try:
        sender = DdpSender(args.host, args.port)
    except OSError as e:
        print(f"firmament: can't find {args.host}: {e}", file=sys.stderr)
        return 1

    with sender:
        print(
            f"firmament: {_activity(args)} on {args.host} ({sender.ip}); press Ctrl-C to stop",
            file=sys.stderr,
        )
        try:
            if args.command == "play":
                _play(frames, sender, args.log)
            else:
                _light(frames[0], sender)
        except KeyboardInterrupt:
            pass
        except OSError as e:
            print(f"firmament: can't send to {args.host}: {e}", file=sys.stderr)
            return 1
        _turn_off(sender, slot_frame(ALL_OFF, args.leds, args.level))
    return 0


def _preview(parser: argparse.ArgumentParser, args: argparse.Namespace) -> int:
    try:
        leds, cone = read_leds(args.map)
    except OSError as e:
        parser.error(f"can't read {args.map}: {e.strerror}")
    except ValueError as e:
        parser.error(str(e))

    # Imported here so play and light don't pay for loading Rerun.
    from firmament.preview import Preview, groups

    counts = {name: len(indices) for name, indices in groups(leds).items() if indices}
    print(
        f"firmament: showing {len(leds)} LEDs ({_counts(counts)}); hover over a dot for its "
        "index; press Ctrl-C to stop",
        file=sys.stderr,
    )
    Preview(leds, cone, labels=args.labels, occlude=args.occlude)
    try:
        while True:
            time.sleep(1)
    except KeyboardInterrupt:
        print("firmament: stopped", file=sys.stderr)
    return 0


def _counts(counts: dict[str, int]) -> str:
    return ", ".join(f"{n} {name}" for name, n in counts.items())


def _solve(parser: argparse.ArgumentParser, args: argparse.Namespace) -> int:
    if not args.capture.is_dir():
        parser.error(f"can't find the capture directory {args.capture}")
    out = args.out if args.out is not None else args.capture / "leds.csv"
    # Imported here so the other commands don't pay for loading OpenCV.
    from firmament.solve import SUSPECT_DISTANCE, read_reject, read_stray, solve

    reject = set()
    if args.reject is not None:
        try:
            reject = read_reject(args.reject, args.leds)
        except OSError as e:
            parser.error(f"can't read {args.reject}: {e.strerror}")
        except ValueError as e:
            parser.error(str(e))
        label = "LED" if len(reject) == 1 else "LEDs"
        print(f"firmament: rejecting {len(reject)} {label} from {args.reject}", file=sys.stderr)

    print(f"firmament: reading {args.capture}", file=sys.stderr)
    try:
        solution = solve(read_stray(args.capture), args.leds, args.strand_length, reject)
    except ValueError as e:
        print(f"firmament: {e}", file=sys.stderr)
        return 1

    placed = sum(1 for led in solution.leds if led.views > 0)
    print(
        f"firmament: found {solution.cycles} cycles ({solution.slot_seconds * 1000:.0f} ms "
        f"slots): {solution.decodes} decodes placed {placed} of {args.leds} LEDs, "
        f"{solution.rejects} rejected",
        file=sys.stderr,
    )
    if solution.suspects:
        print(
            f"firmament: dropped {len(solution.suspects)} placements as more than "
            f"{SUSPECT_DISTANCE:g} m from both placed neighbors "
            f"(LEDs {', '.join(map(str, solution.suspects))}); they were interpolated instead",
            file=sys.stderr,
        )
    if solution.cone is not None:
        print(
            f"firmament: fit a {solution.cone}; interpolated LEDs snapped onto it", file=sys.stderr
        )
    else:
        print(
            "firmament: the placed LEDs don't form a cone; interpolating along straight lines",
            file=sys.stderr,
        )
    extrapolated = sum(led.extrapolated for led in solution.leds)
    if extrapolated:
        print(
            f"firmament: {extrapolated} LEDs past the string's last placed LED were extrapolated "
            "in a straight line, off the cone",
            file=sys.stderr,
        )
    try:
        write_leds(out, solution.leds, solution.cone)
    except OSError as e:
        print(f"firmament: can't write {out}: {e.strerror}", file=sys.stderr)
        return 1
    print(f"firmament: wrote {out}", file=sys.stderr)
    return 0


def _ledmap(parser: argparse.ArgumentParser, args: argparse.Namespace) -> int:
    try:
        leds, cone = read_leds(args.map)
    except OSError as e:
        parser.error(f"can't read {args.map}: {e.strerror}")
    except ValueError as e:
        parser.error(str(e))
    if (args.width is None) != (args.height is None):
        parser.error("give --width and --height together, or neither")
    out = args.out if args.out is not None else args.map.parent / "ledmap.json"

    try:
        if args.width is None:
            grid = fit(leds, cone)
        else:
            grid = ledmap(leds, cone, args.width, args.height)
    except ValueError as e:
        print(f"firmament: {e}", file=sys.stderr)
        return 1

    placed = sum(cell != GAP for cell in grid.cells)
    print(
        f"firmament: unwrapped {placed} LEDs onto a {grid.width}x{grid.height} grid; "
        f"{grid.moved} moved off their own cell, at most {grid.farthest:.1f} cells",
        file=sys.stderr,
    )
    left_out = len(leds) - placed
    if left_out:
        label = "LED, which never lights" if left_out == 1 else "LEDs, which never light"
        print(f"firmament: left out {left_out} extrapolated {label}", file=sys.stderr)
    try:
        out.write_text(grid.json(), encoding="utf-8")
    except OSError as e:
        print(f"firmament: can't write {out}: {e.strerror}", file=sys.stderr)
        return 1
    print(f"firmament: wrote {out}", file=sys.stderr)
    return 0


def _turn_off(sender: DdpSender, off: bytes) -> None:
    try:
        sender.send(off)
    except OSError:
        # WLED goes back to its own effect after its realtime timeout anyway.
        print("firmament: stopped, but couldn't turn the LEDs off", file=sys.stderr)
    else:
        print("firmament: stopped and turned the LEDs off", file=sys.stderr)


def _activity(args: argparse.Namespace) -> str:
    if args.command == "play":
        cycle = SLOT_COUNT * SLOT_SECONDS
        return f"playing the ID pattern ({args.leds} LEDs, {cycle:.1f} s per cycle)"
    if args.index is not None:
        return f"lighting LED {args.index}"
    first = args.strand * args.strand_length
    last = min(first + args.strand_length, args.leds) - 1
    return f"lighting strand {args.strand} (LEDs {first} to {last})"


def _frames(args: argparse.Namespace) -> list[bytes]:
    if args.command == "play":
        return [slot_frame(slot, args.leds, args.level) for slot in range(SLOT_COUNT)]
    if args.index is not None:
        return [index_frame(args.index, args.leds, args.level)]
    return [strand_frame(args.strand, args.strand_length, args.leds, args.level)]


def _play(frames: list[bytes], sender: DdpSender, log: TextIO | None) -> None:
    def on_tick(k: int) -> None:
        if log:
            log.write(json.dumps({"t": time.time(), "slot": k % SLOT_COUNT}) + "\n")

    def on_rebase(lag: float) -> None:
        print(
            f"firmament: fell {lag * 1000:.0f} ms behind; restarting slot timing", file=sys.stderr
        )

    try:
        run(
            sender.send,
            lambda k: frames[k % SLOT_COUNT],
            SLOT_SECONDS,
            on_tick=on_tick,
            on_rebase=on_rebase,
        )
    finally:
        if log:
            log.close()


def _light(frame: bytes, sender: DdpSender) -> None:
    while True:
        sender.send(frame)
        time.sleep(LIGHT_RESEND_SECONDS)


def _parser() -> argparse.ArgumentParser:
    common = argparse.ArgumentParser(add_help=False)
    common.add_argument("--host", required=True, help="WLED hostname or IP address")
    common.add_argument("--port", type=int, default=PORT, help=f"DDP port (default {PORT})")
    common.add_argument(
        "--leds",
        type=_ranged(MIN_LEDS, MAX_LEDS),
        required=True,
        help=f"number of LEDs, {MIN_LEDS} to {MAX_LEDS}",
    )
    common.add_argument(
        "--level",
        type=_ranged(0, 255),
        default=32,
        help="brightness of a lit LED, 0 to 255 (default 32)",
    )

    parser = argparse.ArgumentParser(prog="firmament")
    commands = parser.add_subparsers(dest="command", required=True)

    play_command = commands.add_parser("play", parents=[common], help="loop the ID pattern")
    play_command.add_argument(
        "--log",
        type=_writable_file,
        help="write each slot sent to this JSON Lines file, for debugging",
    )

    light = commands.add_parser("light", parents=[common], help="light one LED or one strand")
    target = light.add_mutually_exclusive_group(required=True)
    target.add_argument("--index", type=_ranged(0, MAX_LEDS - 1), help="LED index to light")
    target.add_argument(
        "--strand", type=_ranged(0, MAX_LEDS - 1), help="strand number to light, from 0"
    )
    light.add_argument(
        "--strand-length",
        type=_ranged(1, MAX_LEDS),
        default=50,
        help="LEDs per strand (default 50)",
    )

    preview = commands.add_parser("preview", help="show a positions file in Rerun's viewer")
    preview.add_argument("map", type=Path, help="LED positions file (leds.csv, see SPEC.md)")
    preview.add_argument(
        "--labels",
        action="store_true",
        help="label every dot with its index on screen, not just on hover",
    )
    preview.add_argument(
        "--occlude",
        action="store_true",
        help="draw a solid cone inside the tree so the LEDs behind it are hidden",
    )

    solve = commands.add_parser("solve", help="find LED positions from a Stray Scanner capture")
    solve.add_argument("capture", type=Path, help="Stray Scanner capture directory")
    solve.add_argument(
        "--leds",
        type=_ranged(MIN_LEDS, MAX_LEDS),
        required=True,
        help=f"number of LEDs the pattern was played on, {MIN_LEDS} to {MAX_LEDS}",
    )
    solve.add_argument(
        "--strand-length",
        type=_ranged(1, MAX_LEDS),
        default=50,
        help="LEDs per strand, for deciding which LEDs are neighbors (default 50)",
    )
    solve.add_argument(
        "--out", type=Path, help="positions file to write (default leds.csv in the capture)"
    )
    solve.add_argument(
        "--reject",
        type=Path,
        metavar="FILE",
        help="LED indices to drop before placing, one per line with # comments; each is "
        "interpolated from its neighbors instead",
    )

    ledmap_command = commands.add_parser(
        "ledmap", help="unwrap a positions file into a WLED 2D ledmap"
    )
    ledmap_command.add_argument("map", type=Path, help="LED positions file (leds.csv, see SPEC.md)")
    ledmap_command.add_argument(
        "--width",
        type=_ranged(1, MAX_SIDE),
        help=f"columns around the tree, 1 to {MAX_SIDE}, with --height (default: the "
        f"coarsest grid that puts each LED within {MAX_DRIFT:g} cells of its spot)",
    )
    ledmap_command.add_argument(
        "--height", type=_ranged(1, MAX_SIDE), help=f"rows up the tree, 1 to {MAX_SIDE}"
    )
    ledmap_command.add_argument(
        "--out", type=Path, help="ledmap to write (default ledmap.json beside the positions file)"
    )
    return parser


def _ranged(low: int, high: int) -> ParseInt:
    def parse(text: str) -> int:
        try:
            value = int(text)
        except ValueError:
            raise argparse.ArgumentTypeError(f"{text!r} isn't a whole number") from None
        if not low <= value <= high:
            raise argparse.ArgumentTypeError(f"{value} is outside {low} to {high}")
        return value

    return parse


def _writable_file(path: str) -> TextIO:
    try:
        return open(path, "w", encoding="utf-8")
    except OSError as e:
        raise argparse.ArgumentTypeError(f"can't write {path}: {e.strerror}") from None


if __name__ == "__main__":
    sys.exit(main())
