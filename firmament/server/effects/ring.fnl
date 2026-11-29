;; Ring: a tilted ring of light around the middle of the tree, turning like a spun coin.
;;
;; The ring is where a plane through the middle of the map cuts the tree. The plane leans tilt
;; from square to an axis, and the direction it leans circles that axis, so the ring's high
;; side runs round it. The axis itself drifts, wandering up to reach from upright, so the ring
;; never settles into one wobble. Distances use the normalized coordinates, which keep the
;; map's proportions, so the ring stays flat however the tree is shaped. With LEDs about 10 cm
;; apart, a thinner ring breaks into dashes, and a hard edge pops LEDs on and off as it turns,
;; so brightness fades smoothly away from the plane.

(local {: noise} (require :lib.noise))
(local {: mix} (require :lib.color))

(local seconds-per-turn 6.0)
(local tilt (math.rad 30))
(local reach (math.rad 45)) ; How far the axis can lean from upright.
(local wander 0.05) ; How quickly the axis drifts, in noise units a second.
;; How far from the plane an LED is still a third lit; the map's largest span is 2, so about
;; 8 cm on the tree. Thinner than this, gaps of two or three LEDs open along the front.
(local width 0.08)
(local ring [255 170 40])
(local background [4 2 12])

(fn axis [t]
  "The axis the ring turns around at time `t`, as a unit vector in nx, ny, nz."
  ;; Scaled so the axis seldom reaches reach; any more and it sits there half the time.
  (let [stray (fn [seed]
                (math.max -1.0 (math.min 1.0 (* (- (noise (* wander t) 0.0 0.0 {: seed}) 0.5) 1.5))))
        ;; Each horizontal part reaching tan(reach) keeps the axis within reach of upright
        ;; along x and z, and a little past it on the diagonals.
        x (* (math.tan reach) (stray 0))
        z (* (math.tan reach) (stray 1))
        magnitude (math.sqrt (+ (* x x) 1 (* z z)))]
    [(/ x magnitude) (/ 1 magnitude) (/ z magnitude)]))

(fn upright-to [[ax ay az] [vx vy vz]]
  "`v` turned by the smallest rotation that takes upright, (0, 1, 0), to the unit vector `a`."
  ;; Rodrigues' formula with k = up × a = (az, 0, -ax) and cos = ay. Turning the same fixed
  ;; basis by the smallest rotation keeps the ring's lean from jumping as the axis drifts.
  (let [kv (- (* az vx) (* ax vz))
        cross [(* ax vy) (- (* (- ax) vx) (* az vz)) (* az vy)]
        k [az 0.0 (- ax)]]
    (icollect [i vi (ipairs [vx vy vz])]
      (+ (* vi ay) (. cross i) (/ (* (. k i) kv) (+ 1 ay))))))

;; Every LED in a frame shares the plane, so work it out once a frame.
(var normal-at nil)
(var normal-then nil)

(fn normal [t]
  "The ring's plane at time `t`, as a unit vector in nx, ny, nz."
  (when (not= t normal-at)
    (let [lean (/ (* 2 math.pi t) seconds-per-turn)
          upright [(* (math.sin tilt) (math.sin lean))
                   (math.cos tilt)
                   (* (math.sin tilt) (math.cos lean))]]
      (set normal-then (upright-to (axis t) upright))
      (set normal-at t)))
  normal-then)

(fn color [led t]
  (let [[a b c] (normal t)
        d (+ (* a led.nx) (* b led.ny) (* c led.nz))]
    (mix background ring (math.exp (- (^ (/ d width) 2))))))

{: color}
