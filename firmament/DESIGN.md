# firmament design

Draft, 2026-11-14; revised 2026-11-30. Mostly a plan; [Plan](#plan) records
what's built and checked so far.

## Principle: the laptop plays, the phone records, the laptop solves

- **Laptop plays.** A small script loops the ID pattern to WLED over DDP. The
  phone has no part in LED control.
- **Phone records.** The iPhone app saves frames, per-frame ARKit poses and
  intrinsics, and depth. It doesn't need to know what the LEDs are doing.
- **Laptop solves.** The solver runs offline on the recordings.

The pattern clocks itself: each cycle starts with all-on and all-off sync
frames that are visible in the images, so the solver finds bit boundaries from
the frames themselves. That removes Wi-Fi jitter and DDP latency from the sync
problem, and keeps the phone app small. The solver can also be improved and
re-run without re-walking the tree, and sample sessions can live in the repo
as test data.

## Parameters (the first target)

| Parameter | Value | Notes |
| --- | --- | --- |
| LED count | up to 500 | a few hundred expected; the full tree is ten strands of 50 |
| ID code | 12 bits, weight 6 | 924 codes >= 500; see [`SPEC.md`](SPEC.md#id-code) |
| Spacing along a strand | ~0.10 m | 50 LEDs per 5 m; max consecutive distance |
| Strand boundaries | every 50th LED | scope the suspect rule; set by `solve --strand-length` |
| WLED outputs | 2 x 250 | to confirm: indices continue across both outputs |
| Tree | ~2.29 m tall, ~0.58 m base radius | approximate; `solve` fits the cone from the placed LEDs |

## Decisions

- **Solver language: Python** (NumPy, OpenCV, SciPy). The problem is small
  (500 points, a few dozen stations); revisit only if it's slow.
- **Streamer language: Rust, effects in Fennel.** The streamer is a Rust
  server (`firmament/server`), so it can run unattended as a Home Assistant
  light, over MQTT. It replaced a Python `firmament stream`, keeping its
  `color(led, t)` contract and live reloading. Effect files are Fennel,
  compiled by a vendored Fennel and run in an embedded Lua 5.4.
- **Continuous capture, not stations.** The plan was to hold still for two
  cycles at each station, but the first run decoded while walking:
  `firmament solve` follows each LED through a cycle with the poses and depth.
  The station-based session format in [`SPEC.md`](SPEC.md#capture-session) is
  unused while Stray Scanner records.
- **Map with the room lit.** The first run decoded in daylight, so mapping
  doesn't need a dark room, and ARKit tracking in the dark stops being a risk.
- **Unseen LEDs get approximate positions.** Any LED the solver can't place,
  whether hidden by the walls or a branch, or never decoded, is interpolated
  along its strand between its seen neighbors. Approximate is fine for these,
  and outputs mark them with 0 views. Linear interpolation, evenly spaced by
  index, with the line through the last two seen LEDs continued past the
  string's two ends, is the fallback. When the placed LEDs form a cone, each
  interpolated LED also moves onto the cone's surface, keeping the height
  and angle the line gave it; see [Cone prior](#cone-prior-2026-11-27).
- **Develop on a single strand.** Development and testing run on one strand,
  not necessarily on the tree, so nothing may assume ten strands or a cone.
  The pattern player takes any LED count, and the solver takes the LED count
  and strand length as flags and fits a cone only when the LEDs form one.
- **Front arc only.** The tree stays in a corner, so captures cover an arc in
  front of it, not a full circle. LEDs facing the walls are never seen, which
  makes interpolation part of v1 rather than polish.
- **Capture app: Stray Scanner for now.** It records everything the solver
  needs (see [Recorder](#2-recorder-iphone-swift)). Write a native Swift app
  (a Mac with Xcode is on hand) only if Stray Scanner falls short, for example
  if exposure needs locking.

## Pipeline

### 1. Pattern player (laptop, Python)

- Streams frames to WLED over DDP. 500 LEDs is about 1.5 KB per frame.
- One cycle, looped forever:
  1. all on (sync, and each LED's "on" brightness)
  2. all off (sync, and the background)
  3. 12 bits of a constant-weight code, plain white on/off
- Each slot lasts 150 ms, about 4.5 camera frames at 30 fps, so a 14-slot
  cycle is 2.1 s. [`SPEC.md`](SPEC.md#pattern) has the exact pattern.
- Low brightness, to limit blooming and stay well inside the 10A supply.
- Debug modes: light a single index, or a single strand. Use these to answer
  whether WLED indices continue across the two 250-pixel outputs (light LED
  250 and see which strand it's on).
- Optionally logs its own timeline, for debugging only; the solver must not
  depend on it.

### 2. Recorder (iPhone, Swift)

- ARKit world-tracking session, gravity-aligned, with scene depth enabled.
- Lock exposure if the capture device allows it **(unverified)**; otherwise
  lower LED brightness.
- Per frame: timestamp, camera transform, intrinsics, image size, tracking
  state. Images as frames or a video.
- A button marks station start and end, so the solver knows when the camera
  was meant to be still.
- Cover the arc in front of the corner from many heights, including above and
  below, and as far around each side as the walls allow.

For now, [Stray Scanner](https://github.com/strayrobots/scanner) (MIT) stands
in. Per its `docs/format.md`, it records an HEVC video, an `odometry.csv` with
a pose and intrinsics for every frame, and LiDAR depth. Its docs don't state
the pose convention or the tracking state. A recording shows the camera axes
are OpenCV's (x right, y down, z forward), not ARKit's, in a gravity-aligned
world with y up. Depth is a 256 x 192 PNG in millimeters, and the video is
1920 x 1440 at a nominal 60 fps, with about 53 fps actually recorded.
Intrinsics change slightly every frame, so `camera_matrix.csv` (the last
frame's) isn't enough. No tracking state is recorded.

### 3. Solver (laptop, Python)

1. **Detect** blobs per frame: difference against the all-off frame,
   threshold, connected components.
2. **Sync**: find the all-on/all-off frames, then slice each station into bit
   slots.
3. **Decode** IDs per blob: call each LED's 6 brightest data slots ones,
   reject codes that aren't in the table, and use repeated cycles to reject
   bad decodes.
4. **Triangulate** each LED from all views with known poses, robustly (reject
   by reprojection error, take the median).
5. **Refine** with bundle adjustment (see below).
6. **Clean up** with priors:
   - String continuity within strands (~0.10 m).
   - Approximate cone fit from LiDAR or the point cloud, with LEDs near its
     surface.
   - Interpolate LEDs that were never seen along their strand.
7. **Score** every LED: number of views, reprojection error, prior agreement.

`firmament solve` does detect, sync, and decode. In place of triangulation, it
places each LED from one frame's depth in each cycle and takes the median
across cycles. It drops placed LEDs more than 0.5 m from both placed
neighbors, fits a cone to the rest, and interpolates unplaced LEDs along
their strand and onto that cone. It does no refinement or scoring yet.

#### Bundle adjustment

ARKit poses drift by millimeters to a centimeter or two over a walk-around, so
lines of sight from different views don't quite meet, and that error goes into
the LED positions. Bundle adjustment treats both the camera poses and the LED
positions as unknowns, and searches for the combination that minimizes
reprojection error: the pixel distance between where each LED projects into
each image and where it was actually seen.

- The problem is heavily overdetermined (each LED seen from many stations,
  each station seeing hundreds of LEDs), so a drifted pose can't hide.
- It's nonlinear least squares; SciPy's `least_squares` handles this size.
- It starts from ARKit's poses and the first triangulation.
- Keep it anchored: hold gravity and metric scale from ARKit so the solution
  can't slide, rotate, or rescale freely.
- It's a refinement, not a requirement. Raw ARKit poses are probably good
  enough for effects like vertical sweeps.

### 4. Outputs

- **Canonical:** [`leds.csv`](SPEC.md#led-positions), with index, x, y, z
  (meters, y up), views (0 for interpolated LEDs), suspect and extrapolated
  flags, and the fitted cone. A confidence score is still to do.
- **Exporters:** WLED 2D ledmap (built: the tree unwrapped around its axis),
  xLights 3D custom model, Pixelblaze map, Blender-friendly CSV.

### 5. Viewer

A 3D plot of the points, colored by confidence, so bad ones are easy to spot.
Later, a web or native app for exploring the map, with interpolated LEDs shown
apart from seen ones. For now, `firmament preview` shows the map in
Rerun's viewer, with each kind of guess in its own color and entity: seen,
interpolated, extrapolated past a strand's end, and suspect. Nothing is
scored yet.

### 6. Streamer

A small service that computes a color per LED from (x, y, z) each frame and
sends DDP frames to WLED. Effects: vertical sweeps, rotating colors, rising
flames. Built as `firmament-server stream`, which plays Fennel effect files
and also shows them in a 3D preview, and `firmament-server serve`, which
plays them as Home Assistant says over MQTT. It's a light with on and off,
brightness, and an effect for each built-in effect and each file in a
folder. Off stops the DDP frames, so WLED's own state shows again, and the
light's last state comes back after a restart from its retained state
message.

## Capture session layout

[`SPEC.md`](SPEC.md#capture-session) defines it: per-station directories of
JPEG frames and a `poses.jsonl`, with the LED count, strand length, and
optional cone in a separate `lights.json`. Nothing writes or reads it yet:
`solve` reads Stray Scanner recordings, and a synthetic generator that writes
whole sessions is still to do.

## Testing

- **Synthetic first.** Generate known LED positions, on a cone and as a loose
  single strand, render them through simulated cameras with realistic noise,
  drift, blooming, and occlusion, and check the solver recovers them. No tree
  needed.
- **Real baseline.** Map the same tree with MariMapper and compare.

## Risks

- Bright backgrounds. `solve` rejects a lit spot when the area around it is
  bright, so an LED in front of a window or a lamp can go unplaced.
- Exposure blooming the LEDs.
- LEDs facing away from the camera biasing detections.
- LEDs facing the walls never being seen. Each wrap of a strand passes behind
  the tree, so every strand has gaps to fill from the priors.
- Light reflecting off the walls. A reflection blinks the same code as its
  LED, so it decodes as that LED. A glossy reflection moves between views and
  fails triangulation, but a diffuse glow is a fixed spot on the wall and
  triangulates fine. Reject it by blob size and by distance from the cone.
  Shiny ornaments and tinsel reflect the same way.
- Drift over the walk.
- Rolling shutter splitting a bit transition across one frame (holding each
  slot for 3+ frames, and discarding transition frames, should cover it).

## Open questions

- Do WLED indices continue across the two 250-pixel outputs? (Answered by the
  pattern player's debug mode.)
- Can exposure be locked during an ARKit session?
- Whether LiDAR meaningfully improves the cone prior or visibility checks.
  It already helps decoding: one pixel, its depth, and the pose give an LED
  a position from a single view, and projecting that position into the
  other frames follows the LED through all 14 slots while the camera moves.
  Positions from separate cycles agreed within about 2 cm. On a strand
  along a beam, the depth is the beam's; on the tree, it may be a branch
  behind the LED.

## Plan

In order. Steps 1, 2 and 4 need no phone or tree; 3 and 5 do.

1. **Spec.** Pin down the code scheme, slot timing, and session format. These
   are the contract between capture, synthetic data, and solver. Drafted in
   [`SPEC.md`](SPEC.md).
2. **Pattern player.** DDP loop with debug modes; check it on the tree. Built,
   and checked by eye on a single 50-LED strand (2026-11-22). Whether indices
   continue across the two outputs is still open.
3. **Tracking spike.** An existing recorder app on the phone, with the pattern
   player running. Does tracking hold? Done (2026-11-22): Stray Scanner, one
   50-LED strand on a beam, daylight, a 10.8 s walk with no stations. Poses
   and depth reproject matched scene features within 1 to 9 px across cycles,
   and the decoder, now `firmament solve`, read 34 of the 50 IDs, with
   neighbors about 0.10 m apart. Mapping happens with the room lit, so a dim
   room needs no test.
4. **Solver:** detect, sync, decode, triangulate. Built through decode as
   `firmament solve`, with each LED placed from depth instead of
   triangulated, and tested against synthetic frames. Triangulation and a
   synthetic generator that writes whole recordings are still to do.
5. **Real data.** Record the tree and run the solver. Done (2026-11-27):
   `data/4963c64bd2`, 400 LEDs on 8 strands, placed 223 and interpolated
   177. The interpolated LEDs show where the linear prior falls short; see
   [Cone prior](#cone-prior-2026-11-27).
6. **WLED ledmap.** Built (2026-11-29) as `firmament ledmap`, a 2D map
   unwrapped around the axis rather than the height order first planned, so
   WLED's 2D effects wrap around the tree. Not yet loaded on the tree.
7. Priors and bundle adjustment. The cone prior is built
   ([below](#cone-prior-2026-11-27)); bundle adjustment is still to do.
8. Viewer and exporters.
9. Streamer with a first 3D effect. Built as `firmament-server`, which
   streams the effects in [`server/effects/`](server/effects/) from the
   command line or as a Home Assistant light.

A v1 for this season would stop at step 6, plus a rough 3D map from raw ARKit
poses, with unseen LEDs linearly interpolated along their strand.

## Cone prior (2026-11-27)

Step 7's first half, started after the first tree capture and built the same
day. The problem it solves, the decisions, and what the fit had to become.

### What the tree capture showed

In `data/4963c64bd2`, 177 of 400 LEDs are interpolated, and many sit far
from the tree. Linear interpolation by index is behaving as designed; the
straight line between two placed LEDs is just the wrong shape. Two causes,
with different fixes:

- **Hidden runs.** Most gaps hold 6 to 8 LEDs between placed anchors 0.5 to
  1.1 m apart. That is the strand passing behind the tree, and the chord
  between its anchors cuts through the interior rather than around the back.
  The cone prior fixes these.
- **Bad placements.** Six single-LED gaps (81, 188, 224, 273, 372, 390) have
  placed neighbors 0.5 to 1.4 m apart with one LED between them, which is
  impossible at 0.10 m spacing. One placement in each pair is wrong, a
  reflection or a depth reading off a branch. The cone prior moves the
  interpolated LED but leaves the bad anchor in place to distort its
  neighbors, so these need a way to reject a placement.

### Decisions

- **Fit the cone from the placed LEDs,** not from `lights.json`. The tree's
  real height and radius differ from the spec's numbers, and the LEDs are
  the ground truth for where the surface is. `lights.json`'s `cone` stays a
  sanity check on the fit.
- **Closed-form fit, in two stages.** The axis (x, z) comes from a
  least-squares circle through placed LEDs at similar heights, averaged
  across height bands. With the axis fixed, each LED gives one (height,
  radius) sample, and a least-squares line through them gives the apex,
  where radius reaches 0, and the slope. No optimizer to initialize or to
  converge wrongly.
- **Snap, keeping height and angle.** An interpolated LED keeps its height
  and its angle around the axis, and takes the cone's radius at that height.
  For a hidden run, the chord's angle sweeps around the back as its LEDs
  are spaced by index, so the snap lands each one on the surface.
- **Drop suspects, and say so.** A placed LED more than 0.5 m from both
  placed neighbors loses its placement before the fit and is interpolated
  like an unseen LED; `leds.csv` marks it `suspect`, and the preview shows
  suspects in their own group. The first design only flagged them, on the
  grounds that placed LEDs should stay where the solver put them, but a
  flagged LED still bent the cone for every other LED, and on the real
  capture the rule caught 9 LEDs, 4 of them wall reflections nobody had
  spotted by eye.
- **Reject list, not overrides.** `solve --reject FILE` takes a text file
  of LED indices, one per line, with `#` comments. A rejected LED is treated
  as unseen: it loses its placement and is interpolated onto the cone from
  its neighbors. There is no way to type a position, by choice: a rejected
  LED re-interpolated from good neighbors is closer to the truth than a
  hand-typed coordinate. The list is a flag, not a file `solve` picks up on
  its own, so a stray file can't silently change a result. It catches what
  the suspect rule can't: LED 80 in the first capture sits 0.77 m from LED
  82 but 0.34 m from LED 78, so a rule that needs both neighbors far spares
  it.
- **The string is continuous; only its two ends are ends.** The strands
  are wired end to end, so strand `n`'s last LED is 0.1 m from strand
  `n + 1`'s first, and a hidden LED at a strand's edge has a placed
  neighbor on the far side. The first build treated `strand_length` as a
  wall and extrapolated 36 LEDs from one anchor each, 2.4 m into the room
  in the worst case, until the numbers showed the gaps across every
  boundary were as tight as any interior gap. Interpolation now anchors
  from the whole string, and `strand_length` only scopes the suspect rule
  and the `light` command. The two ends of the string have one anchor
  each, so they keep the line through their two nearest placed LEDs, off
  the cone, and `leds.csv` marks them `extrapolated`: 3 LEDs on the first
  capture, running out toward the controller.
- **`theta` comes from the cone.** `effect_leds` measures theta around the
  cone's own axis, through its apex and the center of its base, instead of
  the bounding box's center. Theta increases clockwise as seen from above,
  looking down from the apex.

### Order

Each step is a commit that builds and passes checks on its own. All six
landed on 2026-11-27.

1. **Container dev shell.** `.ramekin/Dockerfile` with Python 3.13 and uv
   so the container can run `uv run pytest`.
2. **`cone.py` and its tests.** `Cone` with `fit` and `snap`, tested on
   synthetic points on a known cone, under noise, and with points that
   don't form a cone at all (which must raise, not return a bad fit).
3. **`solve` uses the cone.** Fit after placing, snap the interpolated LEDs,
   and write `suspect`. Fall back to linear interpolation when the fit
   raises, and say so, so a single-strand capture still works.
4. **`--reject`.** Drop rejected indices before the fit, so one bad
   placement can't bend the cone for everyone.
5. **`theta` from the cone.** `effect_leds` reads the cone's axis; the
   positions file carries it.
6. **Preview and docs.** Suspects and extrapolated LEDs in their own
   groups, and SPEC.md and this file brought up to date.

On the real capture (`data/4963c64bd2`), `solve` drops the 9 suspects,
fits a cone with its axis through (−0.04, −2.15), apex at y = 1.11, and
slope 0.20, and extrapolates 3 LEDs past the string's end. The fit sits well
inside its limits: axis spread 0.036 against 0.15 allowed, radial residual
0.21 against 0.35. `scripts/cone_margins.py` prints those margins for any
positions file.

### What the fit had to become

The two-stage fit is as agreed, but "doesn't form a cone" needed three
separate tests, because each non-cone fails a different one, and the first
design's per-band circle residual failed on a real tree:

- A cone's height bands each span a range of radii, so even perfect
  points sit up to slope × band height / 2 off their band's circle, about
  5 cm on a tree. A residual test can't tell that from noise.
- The axis each band finds should agree with the others. Spread over 15%
  of the base radius catches a narrow arc, whose circle slides along its
  bisector, and a tilted cone, whose axis moves with height. 150° of arc
  holds every time, 120° most of the time, and 90° never.
- With the axis fixed, 90% of the points should lie within 35% of the mean
  radius of the (height, radius) line. The real tree's LEDs sit about 5 cm
  off a clean cone, which is 21% of its mean radius; a sphere, a blob, or
  a squashed cone is far outside.
- The slope must be negative: a cylinder's apex is at infinity.
