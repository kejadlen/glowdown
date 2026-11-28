;; A rainbow that climbs: the hue follows each LED's height and shifts with time.

(local bands 1.5)
(local cycles-per-second 0.2)

;; Python's colorsys.hsv_to_rgb, step for step, so frames match the Python streamer's.
(fn hsv->rgb [h s v]
  (if (= s 0.0)
      (values v v v)
      (let [i (math.floor (* h 6.0))
            f (- (* h 6.0) i)
            p (* v (- 1.0 s))
            q (* v (- 1.0 (* s f)))
            t (* v (- 1.0 (* s (- 1.0 f))))]
        (case (% i 6)
          0 (values v t p)
          1 (values q v p)
          2 (values p v t)
          3 (values p q v)
          4 (values t p v)
          _ (values v p q)))))

(fn color [led t]
  (let [hue (% (- (* led.h bands) (* t cycles-per-second)) 1.0)
        (r g b) (hsv->rgb hue 1.0 1.0)]
    (values (* r 255) (* g 255) (* b 255))))

{: color}
