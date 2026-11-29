;; Rotating candy cane: diagonal red and white stripes spiral up the tree and turn.
;;
;; A stripe follows `theta` around the axis plus a climb with height, so the bands wrap the
;; tree diagonally the way a candy cane's do, and the whole pattern turns by shifting that
;; phase with time. It leans on the cone's axis: an LED whose angle is mapped wrong sits on the
;; wrong stripe, and breaks the diagonal it should continue.

(local stripes 4) ; Red bands around the tree. Even, so the pattern closes on itself going round.
(local twist 1.0) ; How far each band climbs, in turns around the axis, over the tree's height.
(local red-share 0.35) ; Of each red-and-white period, the share that's red. A cane's white is wider.
(local revolutions-per-second 0.08) ; One turn every 12.5 s.
(local red [255 24 32])
(local white [255 255 255])

(fn color [led t]
  (let [phase (- (+ (/ led.theta (* 2 math.pi)) (* twist led.h)) (* t revolutions-per-second))
        ;; Position within one red-and-white period, 0 to 1, snapped to the nearest edge first:
        ;; a whole-number twist puts the top of the tree exactly on a seam, where float error
        ;; would otherwise flip it into the next stripe.
        within (% (+ (* phase (/ stripes 2)) 1e-9) 1.0)]
    (table.unpack (if (< within red-share) red white))))

{: color}
