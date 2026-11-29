;; Pseudorandom numbers from whole numbers: the same arguments always give the same value,
;; so an effect's random choices repeat at the same moment every time it plays.

(fn mix [h]
  (let [h (band (* (bxor h (rshift h 16)) 0x45D9F3B) 0xFFFFFFFF)
        h (band (* (bxor h (rshift h 16)) 0x45D9F3B) 0xFFFFFFFF)]
    (bxor h (rshift h 16))))

(fn random [...]
  "A value from 0 up to 1 for the whole numbers given."
  (var h 0)
  (for [i 1 (select :# ...)]
    (set h (mix (band (+ h (select i ...) 0x9E3779B9) 0xFFFFFFFF))))
  (/ h 0x100000000))

(fn uniform [lo hi ...]
  "A value from `lo` up to `hi` for the whole numbers given."
  (+ lo (* (- hi lo) (random ...))))

{: random : uniform}
