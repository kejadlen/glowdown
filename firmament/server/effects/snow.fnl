;; Snow: flakes drift down over the tree, swaying as they fall.
;;
;; Each flake is an angle around the axis and a height, falling from above the tree to below
;; it and swaying from side to side, then starting over somewhere new. As with the fireflies,
;; an LED is measured against a flake at the LED's own distance from the axis, so flakes fall
;; over the tree's surface, and one LED lighting out of turn in a falling column shows a bad
;; height.

(local {: mix} (require :lib.color))
(local {: random : uniform} (require :lib.random))

(local count 20)
(local glow-radius 0.06) ; The radius of a flake's glow, about an LED's spacing; the map's largest span is 2.
(local fall [5.0 8.0]) ; The fastest and slowest a flake falls the tree's height, in seconds.
(local sway 0.35) ; How far a flake sways around the axis, in radians.
(local sway-seconds [2.0 3.5]) ; The shortest and longest sway back and forth.
;; Where a flake starts and ends in ny, just past the tree.
(local top 1.1)
(local bottom -1.1)
(local flake [200 220 255])
(local night [0 2 10])

;; Each flake's fall time, sway period, and where in its fall it starts.
(local flakes
  (fcollect [i 0 (- count 1)]
    (let [[fastest slowest] fall
          [shortest longest] sway-seconds]
      {:fall (uniform fastest slowest i 0)
       :sway (uniform shortest longest i 1)
       :start (random i 2)})))

(fn position [i t]
  "Flake `i`'s angle around the axis and height in ny."
  (let [{:fall falling :sway swaying : start} (. flakes (+ i 1))
        progress (+ (/ t falling) start)
        falls (math.floor progress)
        along (- progress falls)
        ;; Each fall starts at a new angle, the same one every time that fall comes around.
        theta (+ (uniform (- math.pi) math.pi i falls 3)
                 (* sway (math.sin (/ (* 2 math.pi t) swaying))))]
    [theta (+ top (* (- bottom top) along))]))

(fn glow [led [theta ny]]
  (if (> (math.abs (- led.ny ny)) (* 3 glow-radius))
      0.0
      (let [rho (math.sqrt (+ (* led.nx led.nx) (* led.nz led.nz)))
            ;; The chord between the LED and the flake's angle, at the LED's distance from the axis.
            chord (* 2 rho (math.sin (/ (- led.theta theta) 2)))]
        (math.exp (/ (- (+ (* chord chord) (^ (- led.ny ny) 2))) (* glow-radius glow-radius))))))

;; Every LED in a frame shares the flakes' positions, so work them out once a frame.
(var positions-at nil)
(var positions [])

(fn color [led t]
  (when (not= t positions-at)
    (set positions (fcollect [i 0 (- count 1)] (position i t)))
    (set positions-at t))
  (var total 0.0)
  (each [_ p (ipairs positions)]
    (set total (+ total (glow led p))))
  (mix night flake (math.min 1.0 total)))

{: color}
