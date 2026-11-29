;; Fireflies: a few glints wander over the tree, each blinking on and off at its own pace.
;;
;; A firefly is an angle around the axis and a height, wandering along a smooth noise path. An
;; LED is measured against it at the LED's own distance from the axis, so the firefly hugs the
;; tree's surface wherever the LEDs are, and an LED with a wrongly mapped angle or height
;; glints out of line with its neighbors. While lit, a firefly leaves a short fading trail.

(local {: noise} (require :lib.noise))
(local {: mix} (require :lib.color))
(local {: random : uniform} (require :lib.random))

(local count 10)
;; The radius of a firefly's glow; the map's largest span is 2. About an LED's spacing, so a
;; firefly is a glint of one or two LEDs that winks out as it passes between them.
(local glow-radius 0.06)
(local wander 0.25) ; How quickly a firefly's path changes direction, in noise units a second.
(local sway 2.5) ; How far a firefly strays around the axis from its steady drift, in radians.
(local drift 0.35) ; The fastest steady drift around the axis, in radians a second.
(local height 0.85) ; Fireflies stay between -height and height in ny.
(local blink [2.5 4.5]) ; The shortest and longest blink cycle, in seconds.
(local trail 2) ; Past positions in a trail.
(local trail-step 0.08) ; Seconds between them.
(local trail-fade 0.45) ; Each step back is this much as bright as the one after it.
(local firefly [170 255 30])
(local dusk [0 3 6])

;; Each firefly's fixed traits: where it starts, how it drifts, and how it blinks.
(local traits
  (fcollect [i 0 (- count 1)]
    (let [[shortest longest] blink]
      {:start (uniform (- math.pi) math.pi i 0)
       :drift (uniform (- drift) drift i 1)
       :period (uniform shortest longest i 2)
       :phase (random i 3)})))

(fn position [i t]
  "Firefly `i`'s angle around the axis, its height in ny, and how brightly it's lit."
  (let [{: start :drift d : period : phase} (. traits (+ i 1))
        swaying (noise (* wander t) (* 10.0 i) 0.0 {:seed 21})
        rise (noise (* wander t) (* 10.0 i) 0.0 {:seed 22})]
    [(+ start (* d t) (* sway (- swaying 0.5) 2))
     (* height (math.max -1.0 (math.min 1.0 (* (- rise 0.5) 3))))
     ;; Lit for the first part of each blink cycle, swelling and fading smoothly.
     (^ (math.max 0.0 (math.sin (* 2 math.pi (+ (/ t period) phase)))) 2)]))

(fn glow [led theta ny]
  (let [rho (math.sqrt (+ (* led.nx led.nx) (* led.nz led.nz)))
        ;; The chord between the LED and the firefly's angle, at the LED's distance from the axis.
        chord (* 2 rho (math.sin (/ (- led.theta theta) 2)))]
    (math.exp (/ (- (+ (* chord chord) (^ (- led.ny ny) 2))) (* glow-radius glow-radius)))))

;; Every LED in a frame shares the fireflies' positions, so work them out once a frame.
(var positions-at nil)
(var positions [])

(fn color [led t]
  (when (not= t positions-at)
    (set positions (fcollect [i 0 (- count 1)]
                     (fcollect [step 0 trail] (position i (- t (* step trail-step))))))
    (set positions-at t))
  (var total 0.0)
  (each [_ steps (ipairs positions)]
    (var weight 1.0)
    (each [_ [theta ny lit] (ipairs steps)]
      (set total (+ total (* weight lit (glow led theta ny))))
      (set weight (* weight trail-fade))))
  (mix dusk firefly (math.min 1.0 total)))

{: color}
