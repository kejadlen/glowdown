;; Filling up: light pours down the tree from the apex, froths at the base, then recedes.
;;
;; The light's edge is a surface through the tree, rocked by a slosh and roughened by waves
;; from a noise field that drifts across it, so the waterline rolls unevenly around the tree
;; and the foam swells on the crests. It holds a moment at the far end while the foam froths.
;; Behind it, LEDs shimmer from bright near the edge to deep blue far from it, so a misplaced
;; LED sits lit past the line or dark short of it. Set from-top to false to fill from the base
;; like water.

(local {: noise} (require :lib.noise))
(local {: mix} (require :lib.color))

(local from-top true) ; Pour down from the apex; false fills up from the base.
;; Seconds in each part of a cycle.
(local fill 6.0)
(local full 2.0)
(local drain 3.5)
(local empty 1.0)
(local slosh 0.05) ; How far the surface tilts, as a share of the tree's height per unit across.
(local slosh-seconds 1.7) ; One rock back and forth.
(local turn-seconds 11.0) ; The direction of the slosh goes once around the axis.
(local waves 0.09) ; How far a crest or trough strays from the surface, as a share of the height.
(local wave-scale 2.5) ; Waves per unit across; the map's largest span is 2.
(local wave-drift [0.25 0.15]) ; How fast the waves move across the surface, in units a second.
(local churn 0.6) ; How fast the waves change shape as they drift.
(local foam 0.05) ; The width of the foam band at the surface, as a share of the tree's height.
(local crest-foam 1.0) ; How much wider the foam gets at the top of a crest.
(local froth-swell 1.0) ; While full, how much wider the foam swells where it froths up.
(local froth-scale 5.0) ; Froth patches per unit; finer than the waves.
(local froth-speed 2.5) ; How fast the froth boils, in units of its field a second.
(local froth-ramp 0.4) ; Seconds the froth takes to build at the start of the hold and settle at the end.
(local shimmer 0.35) ; How much the water's brightness ripples, as a share of its color.
(local shimmer-scale 3.0)
;; The water stays well below the foam's brightness, so the waterline stands out from it.
(local shallow [0 60 190])
(local deep [0 15 70])
(local deepest 0.6) ; Water this deep, as a share of the tree's height, is at its darkest.
(local foam-color [255 255 255])
(local air [2 2 6])

(local cycle (+ fill full drain empty))
;; Empty, the surface clears the tree, for a dark beat between cycles. Full, it holds at the
;; far end, so the tree is never all water with no waterline to watch.
(local low (- (+ slosh waves (* 2 foam (+ 1 crest-foam)))))
(local high 1.0)

(fn level [t]
  "How far the surface has come along the axis, as a share of the tree's height.

It slows into the hold at the far end and pulls away gently, where the waterline is still on
the tree, and moves quickly through the empty end, where nothing shows."
  (let [s (% t cycle)
        share (if (< s fill) (math.sin (/ (* (/ math.pi 2) s) fill))
                  (< s (+ fill full)) 1.0
                  (< s (+ fill full drain)) (math.cos (/ (* (/ math.pi 2) (- s fill full)) drain))
                  0.0)]
    (+ low (* (- high low) share))))

(fn froth [t]
  "How hard the foam froths, 0 outside the hold to 1 through the middle of it."
  (let [s (- (% t cycle) fill)]
    (if (not (and (< 0 s) (< s full)))
        0.0
        (let [x (math.min 1.0 (/ s froth-ramp) (/ (- full s) froth-ramp))]
          (* x x (- 3 (* 2 x)))))))

(fn wave [led t]
  "How far the waves lift the surface over `led`, -1 at a trough to 1 at a crest.

The waves vary across the surface but not along the axis, so every LED in a column sees the
same crest, and the waterline rolls around the tree as they drift."
  (let [[dx dz] wave-drift
        v (noise (+ (* led.nx wave-scale) (* dx t))
                 (+ (* led.nz wave-scale) (* dz t))
                 (* churn t)
                 {:octaves 2})]
    ;; Two octaves bunch the noise around its middle, so stretch it back out to -1 to 1.
    (math.max -1.0 (math.min 1.0 (* (- v 0.5) 4)))))

(fn depth [led t crest]
  "How far `led` is behind the surface, as a share of the tree's height; negative is past it."
  (let [tilt (* slosh (math.sin (/ (* 2 math.pi t) slosh-seconds)))
        turn (/ (* 2 math.pi t) turn-seconds)
        surface (+ (level t) (* tilt (+ (* led.nx (math.cos turn)) (* led.nz (math.sin turn)))))]
    (- (+ surface (* waves crest)) (if from-top (- 1 led.h) led.h))))

(fn color [led t]
  (let [crest (wave led t)
        d (depth led t crest)
        base (if (> d 0)
                 (let [(r g b) (mix shallow deep (math.min 1.0 (/ d deepest)))
                       s shimmer-scale
                       ripple (noise (* led.nx s) (+ (* led.ny s) t) (* led.nz s) {:seed 3})
                       k (+ 1 (* shimmer (- ripple 0.5) 2))]
                   [(* r k) (* g k) (* b k)])
                 air)
        f (froth t)
        (width strength)
        (if (> f 0)
            (let [s froth-scale
                  n (noise (* led.nx s) (* led.ny s) (+ (* led.nz s) (* froth-speed t)) {:seed 5})
                  bubbles (math.max 0.0 (math.min 1.0 (+ (* (- n 0.5) 3) 0.5)))
                  width (* foam (+ 1 (* crest-foam (math.max 0.0 crest))))]
              ;; Frothing patches swell up the tree, and the foam between them breaks up.
              (values (* width (+ 1 (* froth-swell f bubbles))) (- 1 (* 0.8 f (- 1 bubbles)))))
            (values (* foam (+ 1 (* crest-foam (math.max 0.0 crest)))) 1.0))]
    (mix base foam-color (* strength (math.exp (- (^ (/ d width) 2)))))))

{: color}
