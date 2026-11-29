;; Smooth 3D value noise for effects: nearby points get similar values, distant ones don't.
;;
;; An effect sees one LED at a time, so a pattern that should be coherent across the tree
;; has to come from a field over space. Sampled at an LED's normalized position, this one
;; gives LEDs that are close in the room similar values, however far apart they are on the
;; string. It's firmament.noise from the Python streamer, step for step, so effects match.

(fn lattice [x y z seed]
  "A pseudorandom value, 0 to 1, for a lattice point."
  (let [h (band (+ (* x 374761393) (* y 668265263) (* z 1274126177) (* seed 2246822519))
                0xFFFFFFFF)
        h (band (* (bxor h (rshift h 13)) 3266489917) 0xFFFFFFFF)]
    (/ (bxor h (rshift h 16)) 0xFFFFFFFF)))

;; Smoothstep, so the blend has no kinks at lattice planes.
(fn fade [t]
  (* t t (- 3 (* 2 t))))

(fn lerp [a b t]
  (+ a (* (- b a) t)))

(fn value [x y z seed]
  "Random values at the integer lattice, blended smoothly between them."
  (let [x0 (math.floor x)
        y0 (math.floor y)
        z0 (math.floor z)
        fx (fade (- x x0))
        fy (fade (- y y0))
        fz (fade (- z z0))
        at (fn [i j k] (lattice (+ x0 i) (+ y0 j) (+ z0 k) seed))]
    (lerp (lerp (lerp (at 0 0 0) (at 1 0 0) fx) (lerp (at 0 1 0) (at 1 1 0) fx) fy)
          (lerp (lerp (at 0 0 1) (at 1 0 1) fx) (lerp (at 0 1 1) (at 1 1 1) fx) fy)
          fz)))

(fn noise [x y z ?options]
  "The noise at (x, y, z), 0 to 1, with features about one unit across.

Each extra octave in `{:octaves n}` adds detail at half the size and half the weight. The
same point and `{:seed n}` always give the same value."
  (let [octaves (or (?. ?options :octaves) 1)
        seed (or (?. ?options :seed) 0)]
    (var total 0.0)
    (var weight 1.0)
    (var scale 1.0)
    (for [octave 0 (- octaves 1)]
      (set total (+ total (* weight (value (* x scale) (* y scale) (* z scale) (+ seed octave)))))
      (set weight (/ weight 2))
      (set scale (* scale 2)))
    (/ total (- 2 (/ 2 (^ 2 octaves))))))

{: noise}
