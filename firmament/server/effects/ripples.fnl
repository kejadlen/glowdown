;; Ripples: two drifting sources inside the tree send out rings that cross and interfere.
;;
;; Each source sends spherical crests out through the LEDs in its own color, fading with
;; distance. Where crests from both cross, the colors add toward white, and as the sources
;; drift those crossings slide through the tree in shifting moiré. Distances use the
;; normalized coordinates, which keep the map's proportions, so a ring stays round however the
;; tree is shaped, and an LED at the wrong depth sits off its ring.

(local {: noise} (require :lib.noise))

(local wavelength 0.9) ; The distance between crests; the map's largest span is 2.
(local frequency 0.25) ; Crests a second leaving each source.
;; Higher makes the crests thinner. At 8 a crest is a couple of LEDs thick, so it glides
;; through them rather than flickering between them, and holds each for about a second.
(local sharpness 8)
(local fade 1.4) ; A crest this far from its source is a third as bright.
(local wander 0.1) ; How quickly the sources drift, in noise units a second.
(local reach [0.2 0.6]) ; How far a source strays from the middle, across and up.
(local tints [[0 180 255] [255 40 160]]) ; Each source's color.
(local background [2 0 6])

;; Every LED in a frame shares the sources, so work them out once a frame.
(var sources-at nil)
(var sources-then nil)

(fn sources [t]
  "Each source's position at time `t`, in normalized coordinates."
  (when (not= t sources-at)
    (let [[across up] reach
          stray (fn [seed reach]
                  (* reach (math.max -1.0 (math.min 1.0 (* (- (noise (* wander t) 0.0 0.0 {: seed}) 0.5) 3)))))]
      (set sources-then (icollect [k (ipairs tints)]
                          (let [k (- k 1)]
                            [(stray (* 10 k) across) (stray (+ (* 10 k) 1) up) (stray (+ (* 10 k) 2) across)])))
      (set sources-at t)))
  sources-then)

(fn crest [d t]
  "How near a crest is to distance `d` from a source at time `t`: 1 on it, 0 between."
  (let [phase (- (/ d wavelength) (* frequency t))]
    (* (^ (/ (+ (math.cos (* 2 math.pi phase)) 1) 2) sharpness) (math.exp (/ (- d) fade)))))

(fn distance [[x1 y1 z1] [x2 y2 z2]]
  (math.sqrt (+ (^ (- x1 x2) 2) (^ (- y1 y2) 2) (^ (- z1 z2) 2))))

(fn color [led t]
  (let [rgb [(table.unpack background)]]
    (each [i source (ipairs (sources t))]
      (let [c (crest (distance [led.nx led.ny led.nz] source) t)]
        (each [j tint (ipairs (. tints i))]
          (tset rgb j (+ (. rgb j) (* tint c))))))
    (values (math.min 255 (. rgb 1)) (math.min 255 (. rgb 2)) (math.min 255 (. rgb 3)))))

{: color}
