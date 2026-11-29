;; A rainbow that climbs: the hue follows each LED's height and shifts with time.

(local {: hsv->rgb} (require :lib.color))

(local bands 1.5)
(local cycles-per-second 0.2)

(fn color [led t]
  (let [hue (% (- (* led.h bands) (* t cycles-per-second)) 1.0)
        (r g b) (hsv->rgb hue 1.0 1.0)]
    (values (* r 255) (* g 255) (* b 255))))

{: color}
