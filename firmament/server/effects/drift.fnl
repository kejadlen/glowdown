;; Lava lamp: soft blobs of color drift and merge through the tree.
;;
;; Two noise fields drift past each other through the tree's volume, and where their average
;; runs high, an LED glows. Because the field is over space, a blob is a cluster of LEDs that
;; are close in the room, whichever strands they're on, and an LED mapped to the wrong place
;; lights apart from the blob it should belong to.

(local {: noise} (require :lib.noise))
(local {: hsv->rgb : mix} (require :lib.color))

(local scale 2.0) ; Noise features per unit; the map's largest span is 2.
(local drift [[0.04 0.10 0.02] [-0.03 -0.06 0.05]]) ; Each field's motion, in units a second.
(local threshold 0.58) ; Where a blob's edge falls in the field; about a third of the tree glows.
(local softness 0.08) ; How wide that edge is.
(local hue 0.02) ; The blobs' hue at the start, 0 to 1: orange.
(local hue-range 0.12) ; How far the hue strays from one blob to another.
(local hue-cycle-seconds 90.0) ; One trip of the base hue around the color wheel.
(local background [18 0 36])

(fn smoothstep [lo hi x]
  (let [t (math.min 1.0 (math.max 0.0 (/ (- x lo) (- hi lo))))]
    (* t t (- 3 (* 2 t)))))

(fn color [led t]
  (let [[a b] (icollect [i [dx dy dz] (ipairs drift)]
                (noise (+ (* led.nx scale) (* dx t))
                       (+ (* led.ny scale) (* dy t))
                       (+ (* led.nz scale) (* dz t))
                       {:octaves 2 :seed (* 7 (- i 1))}))
        ;; Averaging narrows the spread, so stretch it back around the middle.
        v (+ 0.5 (* (- (/ (+ a b) 2) 0.5) 2.5))
        glow (smoothstep (- threshold softness) (+ threshold softness) v)
        h (% (+ hue (* hue-range (- a 0.5) 2) (/ t hue-cycle-seconds)) 1.0)
        (r g b) (hsv->rgb h 1.0 1.0)]
    (mix background [(* 255 r) (* 255 g) (* 255 b)] glow)))

{: color}
