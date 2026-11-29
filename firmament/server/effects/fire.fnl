;; Fire: flames lick up the tree, white-hot at the base and guttering out toward the top.
;;
;; A noise field stretched tall scrolls upward through the tree's volume, and each LED's heat
;; is that field less a cooling that grows with height. Heat runs through a black, red,
;; orange, and yellow palette, so a flame is a tongue of LEDs close in the room rising
;; together, and an LED mapped too high or too low flares out of step with it.

(local {: noise} (require :lib.noise))

(local scale 2.2) ; Noise features per unit across the tree; the map's largest span is 2.
(local stretch 0.35) ; Vertical features are this much the scale, so flames run tall.
(local rise 0.9) ; How fast the flames climb, in units a second.
(local swirl 0.15) ; Sideways drift, so the flames don't climb in lockstep columns.
(local contrast 2.6) ; Stretches the noise away from its middle, so flames have edges.
(local base-heat 0.3) ; Heat added at the bottom of the tree.
(local cooling 1.1) ; Heat lost from the bottom of the tree to the top.

(fn heat [led t]
  "How hot the fire is at `led`, 0 to 1."
  (let [v (noise (+ (* led.nx scale) (* swirl t))
                 (- (* led.ny scale stretch) (* rise t))
                 (* led.nz scale)
                 {:octaves 3})]
    (math.min 1.0 (math.max 0.0 (- (+ 0.5 (* (- v 0.5) contrast) base-heat) (* cooling led.h))))))

(fn palette [h]
  "The color of heat `h`: red comes up first, then green for orange and yellow, then blue."
  (values (* 255 (math.min 1.0 (* 3 h)))
          (* 255 (math.min 1.0 (math.max 0.0 (- (* 3 h) 1))))
          (* 150 (math.min 1.0 (math.max 0.0 (- (* 3 h) 2))))))

(fn color [led t]
  (palette (heat led t)))

{: color}
