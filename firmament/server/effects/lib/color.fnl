;; Color helpers for effects.

(fn hsv->rgb [h s v]
  "Python's colorsys.hsv_to_rgb, step for step, so frames match the Python streamer's."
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

(fn mix [from to share]
  "The color `share` of the way from `from` to `to`, each a sequence of red, green, and blue."
  (let [[r1 g1 b1] from
        [r2 g2 b2] to]
    (values (+ r1 (* (- r2 r1) share)) (+ g1 (* (- g2 g1) share)) (+ b1 (* (- b2 b1) share)))))

{: hsv->rgb : mix}
