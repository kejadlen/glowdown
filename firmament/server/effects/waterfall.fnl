;; Waterfall: water pours down the tree in bright slugs that speed up as they fall, and
;; churns into foam at the base.
;;
;; Water leaves the top in uneven slugs, different around the tree, and falls under gravity,
;; so a slug stretches as it speeds up and the gaps between them open wider toward the base.
;; Each LED works out when the water passing it left the top and lights by how much left
;; then. Near the base the water breaks into foam that churns in place and flares white as
;; each slug lands. An LED with a bad height catches a slug out of turn, and one with a bad
;; angle out of its column.

(local {: noise} (require :lib.noise))
(local {: mix} (require :lib.color))

(local pour 0.4) ; How fast water leaves the top, in tree heights a second.
(local gravity 0.9) ; How fast it speeds up, in tree heights a second squared.
(local slugs 2.5) ; Slugs leaving the top each second, about.
(local columns 2.0) ; How fast the water changes around the tree; higher makes narrower columns.
(local contrast 3.0) ; Stretches the noise away from its middle, so slugs have edges and gaps.
(local foam-height 0.3) ; How high the foam reaches, as a share of the tree's height.
(local churn 1.2) ; How fast the foam's pattern changes, in features a second.
(local foam-scale 4.0) ; Foam features per unit across; the map's largest span is 2.
(local rock [2 6 20])
(local water [30 100 200])
(local spray [220 240 255])

(fn fallen [depth]
  "Seconds water takes to fall `depth` tree heights from the top: depth = pour τ + gravity τ² / 2."
  (/ (- (math.sqrt (+ (* pour pour) (* 2 gravity depth))) pour) gravity))

(fn stretched [v]
  "Noise `v` pushed away from its middle by `contrast`, 0 to 1."
  (math.min 1.0 (math.max 0.0 (+ 0.5 (* (- v 0.5) contrast)))))

(fn slug [led t depth]
  "How much water is passing `depth` tree heights below the top in `led`'s column, 0 to 1."
  (let [left (- t (fallen depth))]
    (stretched (noise (* columns (math.cos led.theta)) (* slugs left)
                      (* columns (math.sin led.theta))))))

(fn foam [led t]
  "How white the foam is at `led`, 0 to 1: churning, and flaring as each slug lands."
  (if (>= led.h foam-height)
      0.0
      (let [churning (stretched (noise (* foam-scale led.nx) (* foam-scale led.nz) (* churn t)
                                       {:octaves 2}))
            landing (slug led t 1.0)]
        (* (- 1 (/ led.h foam-height))
           (math.min 1.0 (+ 0.1 (* 0.45 churning) (* 0.6 landing)))))))

(fn shade [level]
  "Water deepens from dark rock to blue, then whitens to spray where it's thickest."
  (if (< level 0.6)
      [(mix rock water (/ level 0.6))]
      [(mix water spray (/ (- level 0.6) 0.4))]))

(fn color [led t]
  ;; An extrapolated LED can sit above the top, where the water hasn't left yet.
  (mix (shade (slug led t (math.max 0.0 (- 1 led.h)))) spray (foam led t)))

{: color}
