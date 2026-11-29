;; Heart: a heart projected onto the front of the tree, beating.
;;
;; The front is the side facing where the capture started. Each LED facing that way is placed
;; on a flat picture by its `nx` and `ny`, as seen from there, and lights red if it falls
;; inside the heart. With LEDs about a tenth of the map apart, only a big shape with no thin
;; parts reads, so the heart fills most of the tree's wide lower half, and each beat swells it
;; and brightens it.

(local center [0.0 -0.3]) ; The heart's center in nx and ny; low, where the tree is wide.
(local size 0.27) ; The heart's lobes reach about 1.2 times this from the center.
(local facing 0.2) ; An LED lights only if it faces the front at least this squarely.
(local beat-seconds 1.1) ; One lub-dub.
(local swell 0.12) ; How much bigger the heart gets on the lub.
(local thump 0.05) ; How long each thump lasts, as a share of a beat.
(local dub [0.25 0.6]) ; When the second thump lands, as a share of a beat, and how strong it is.
(local heart [255 10 40])
(local rest 0.5) ; The heart's brightness between beats.
(local background [5 0 4])

(fn pulse [t]
  "How hard the heart is beating, 0 at rest to about 1 on the lub."
  (let [p (% (/ t beat-seconds) 1.0)
        [at strength] dub]
    (+ (math.exp (- (^ (/ p thump) 2)))
       (* strength (math.exp (- (^ (/ (- p at) thump) 2)))))))

(fn inside? [u w size]
  "Whether (u, w) in nx and ny falls inside a heart `size` big around the center."
  (let [[cx cy] center
        x (/ (- u cx) size)
        y (/ (- w cy) size)]
    (<= (- (^ (- (+ (* x x) (* y y)) 1) 3) (* x x (^ y 3))) 0)))

(fn color [led t]
  (let [beat (pulse t)]
    (if (or (< (math.cos led.theta) facing)
            (not (inside? led.nx led.ny (* size (+ 1 (* swell beat))))))
        (table.unpack background)
        (let [brightness (+ rest (* (- 1 rest) (math.min 1.0 beat)))
              [r g b] heart]
          (values (* r brightness) (* g brightness) (* b brightness))))))

{: color}
