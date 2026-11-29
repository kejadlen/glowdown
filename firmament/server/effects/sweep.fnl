;; Planes sweep through the tree from several directions, lighting a band as each passes.
;;
;; Each pass is a tilted plane moving across the LEDs; an LED lights when the plane is within
;; half a band's thickness of it. A plane aligned with an axis only shows where an LED sits
;; along that axis, so every plane here is tilted across all three, and an LED mapped wrong in
;; any direction flashes out of step with its neighbors.
;;
;; The plane travels exactly as far as the LEDs extend along its normal, so every pass covers
;; every LED with no dead time, and the band is the same share of the sweep on every pass.

(local seconds-per-pass 5.0)
(local band-share 0.08) ; Thickness of the lit band, as a share of the sweep.
(local rest [12 8 24]) ; Unlit LEDs, faintly visible so the tree's shape stays.

;; Each pass: a unit normal for the plane, and the color it paints. The plane moves along its
;; normal from one end of the map to the other. Normals aren't axis-aligned, so the sweep
;; reads as a surface moving through the tree rather than a height or angle wipe.
(local passes [[[1.0 1.0 0.3] [255 40 40]] ; Rising from the front-left.
               [[-1.0 1.0 0.3] [255 150 0]] ; Rising from the front-right.
               [[0.6 0.2 1.0] [40 200 255]] ; Back to front, drifting up.
               [[-0.3 1.0 -0.8] [120 255 120]] ; Down and toward the back.
               [[1.0 -0.6 0.6] [200 80 255]]]) ; Across, descending to the front.

(fn normalized [[x y z]]
  (let [magnitude (math.sqrt (+ (* x x) (* y y) (* z z)))]
    [(/ x magnitude) (/ y magnitude) (/ z magnitude)]))

(local norms (icollect [_ [normal] (ipairs passes)] (normalized normal)))

(fn color [led t]
  (let [progress (/ t seconds-per-pass)
        along (% progress 1.0)
        index (+ 1 (% (math.floor progress) (length passes)))
        [nx ny nz] (. norms index)
        ;; The plane goes from one face of the LEDs' bounding box to the other along its normal.
        reach (+ (math.abs nx) (math.abs ny) (math.abs nz))
        at (+ (* nx led.nx) (* ny led.ny) (* nz led.nz))]
    (table.unpack (if (< (math.abs (- at (* (- (* 2 along) 1) reach))) (/ (* band-share reach) 2))
                      (. passes index 2)
                      rest))))

{: color}
