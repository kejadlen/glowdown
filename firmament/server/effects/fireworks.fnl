;; Fireworks: shells of light burst from points inside the tree and fade, a few at a time.
;;
;; Each burst picks a seeded point inside the tree, flashes white there, and sends a spherical
;; shell out through the LEDs that slows, crackles, and fades. Distances use the normalized
;; coordinates, which keep the map's proportions, so a shell stays round however the tree is
;; shaped, and an LED mapped too deep or too shallow lights out of turn as the shell passes.

(local {: random : uniform} (require :lib.random))

(local interval 0.8) ; Seconds between bursts.
(local life 2.4) ; Seconds a burst lasts, so three are in the air at once.
(local reach 0.8) ; The shell's final radius; the map's largest span is 2.
(local width 0.09) ; The shell's thickness, as the width of its falloff.
(local flash 0.15) ; Seconds the white flash at the center lasts.
(local flash-width 0.12)
(local crackle 0.45) ; Share of a burst's life after which its shell twinkles.
(local twinkles-per-second 15)
(local rest [3 2 6]) ; Unlit LEDs, faintly visible so the tree's shape stays.
(local colors [[255 170 40] [255 40 40] [40 255 90] [60 120 255] [255 60 200] [200 220 255]])

(local alive (math.ceil (/ life interval)))

(fn burst [k]
  "Burst `k`'s center and color, the same every time it's asked for."
  (let [y (uniform -0.5 0.5 k 0)
        ;; The tree narrows toward the top, so a higher burst stays closer to the axis.
        spread (/ (* 0.3 (- 1 y)) 2)
        rho (* spread (math.sqrt (random k 1)))
        phi (uniform 0 (* 2 math.pi) k 2)]
    {:center [(* rho (math.sin phi)) y (* rho (math.cos phi))]
     :tint (. colors (+ 1 (math.floor (* (random k 3) (length colors)))))}))

(fn radius [age]
  "The shell bursts out fast and slows, like a real shell's stars."
  (* reach (- 1 (^ (- 1 (/ age life)) 3))))

(fn glow [led k age center]
  "How brightly burst `k`'s shell and flash light `led`, `age` seconds after it bursts."
  (if (not (and (<= 0 age) (< age life)))
      (values 0.0 0.0)
      (let [[cx cy cz] center
            d (math.sqrt (+ (^ (- led.nx cx) 2) (^ (- led.ny cy) 2) (^ (- led.nz cz) 2)))
            p (/ age life)
            shell (* (math.exp (- (^ (/ (- d (radius age)) width) 2))) (^ (- 1 p) 2))
            twinkle (random led.index k (math.floor (* age twinkles-per-second)))]
        (values (if (and (> p crackle) (< twinkle 0.5)) (* shell 0.15) shell)
                (* (math.exp (- (^ (/ d flash-width) 2))) (math.max 0.0 (- 1 (/ age flash))))))))

;; Every LED in a frame shares the bursts in the air, so work them out once a frame.
(var bursts-at nil)
(var bursts [])

(fn color [led t]
  (let [newest (math.floor (/ t interval))]
    (when (not= newest bursts-at)
      (set bursts (fcollect [k (+ (- newest alive) 1) newest] (doto (burst k) (tset :k k))))
      (set bursts-at newest))
    (let [rgb [(table.unpack rest)]]
      (each [_ {: k : center : tint} (ipairs bursts)]
        (let [(shell flash) (glow led k (- t (* k interval)) center)]
          (each [c channel (ipairs tint)]
            (tset rgb c (+ (. rgb c) (* channel shell) (* 255 flash))))))
      (values (math.min 255 (. rgb 1)) (math.min 255 (. rgb 2)) (math.min 255 (. rgb 3))))))

{: color}
