;; Snowbank: snow falls over the tree and piles up from the base, then melts away.
;;
;; The flakes are snow's. A bank rises under them as they fall, lumpy on top where it drifts
;; higher on one side, holds, melts back down, and clears for a beat before the next fall,
;; which drifts differently. The bank's top is a bright crust over packed snow that dims with
;; depth, so an LED with a bad height sits lit above the crust or dark below it.

(local snow (require :snow))
(local {: noise} (require :lib.noise))
(local {: mix} (require :lib.color))

;; Seconds in each part of a cycle, which fits one of shuffle's 30 s turns.
(local build 18.0)
(local hold 4.0)
(local melt 6.0)
(local clear 2.0)
(local deepest 0.5) ; How high the bank piles, as a share of the tree's height.
(local drifts 0.08) ; How far the drifts rise and dip around that, as a share of the height.
(local drift-scale 1.5) ; Drifts per unit across; the map's largest span is 2.
(local crust 0.04) ; The depth of the soft bright crust, as a share of the height.
(local packed 0.3) ; Snow this deep, as a share of the height, is at its dimmest.
(local crust-color [230 235 255])
(local packed-color [60 70 110])

(local cycle (+ build hold melt clear))
;; Empty, even the highest drift is below the lowest LED.
(local low (- (+ drifts crust)))

(fn level [s]
  "How high the bank's middle is, `s` seconds into a cycle, as a share of the tree's height.

It slows into the hold and pulls away gently, where the crust is on the tree."
  (let [share (if (< s build) (math.sin (/ (* (/ math.pi 2) s) build))
                  (< s (+ build hold)) 1.0
                  (< s (+ build hold melt)) (math.cos (/ (* (/ math.pi 2) (- s build hold)) melt))
                  0.0)]
    (+ low (* (- deepest low) share))))

(fn color [led t]
  (let [s (% t cycle)
        ;; Python's t // cycle, which floor(t / cycle) can overshoot by one on a boundary.
        n (math.floor (/ (- t s) cycle))
        ;; The drifts vary around the tree but not up it, so the crust is one line around it.
        lump (- (* 2 (noise (* led.nx drift-scale) (* led.nz drift-scale) 0.0 {:seed n})) 1)
        depth (- (+ (level s) (* drifts lump)) led.h)]
    (if (<= depth 0)
        (snow.color led t)
        (let [bank [(mix crust-color packed-color (math.min 1.0 (/ depth packed)))]]
          (if (< depth crust)
              (let [x (/ depth crust)]
                (mix [(snow.color led t)] bank (* x x (- 3 (* 2 x)))))
              (table.unpack bank))))))

{: color}
