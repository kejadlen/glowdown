;; A sun circles the tree, lighting the side that faces it and leaving the far side in shadow.
;;
;; Each LED is shaded by how squarely the tree's surface there faces the sun: the dot product of
;; the surface's outward normal, found from `theta`, and the sun's direction. The lit half turns
;; with the sun, so the tree reads as a solid, and an LED whose angle is mapped wrong lights on
;; the shadow side or sits dark in the sun.

(local {: mix} (require :lib.color))

(local seconds-per-orbit 12.0)
(local elevation (math.rad 25)) ; The sun's height above the horizon.
(local slope (math.rad 15)) ; How far the tree's surface faces up; a cone's sides lean in.
(local day [255 170 60])
(local night [6 8 30])

(fn facing [led t]
  "The cosine between the surface normal at `led` and the sun, -1 to 1."
  (let [sun (/ (* 2 math.pi t) seconds-per-orbit)]
    ;; Both directions point out at an angle around the axis, tilted up; their dot product
    ;; reduces to this.
    (+ (* (math.cos slope) (math.cos elevation) (math.cos (- led.theta sun)))
       (* (math.sin slope) (math.sin elevation)))))

(fn color [led t]
  (mix night day (math.max 0.0 (facing led t))))

{: color}
