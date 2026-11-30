;; Shuffle: plays the other effects in a random order, crossfading from one to the next.
;;
;; The order is a shuffled deck of the playlist, dealt one effect every `dwell` seconds and
;; reshuffled when it runs out, never playing the same effect twice in a row. Each deck's
;; shuffle is seeded by its number, so any moment plays the same thing every time. Each effect
;; starts from its own beginning when it comes up. The server reloads this file when it
;; changes, but not the effects it plays; save this file to pick up a change to one of them.

(local {: mix} (require :lib.color))
(local {: random} (require :lib.random))

(local playlist [:cane :drift :fill :fire :fireflies :fireworks :heart :rainbow :ring :ripples
                 :snow :snowbank :sun :sweep :waterfall])
(local dwell 30.0) ; Seconds each effect plays, counting its fade in.
(local fade 2.0) ; Seconds the crossfade into each effect takes.

(local effects (collect [_ name (ipairs playlist)] name (. (require name) :color)))

(fn shuffled [n]
  (let [order (icollect [_ name (ipairs playlist)] name)]
    (for [i (length order) 2 -1]
      (let [j (+ 1 (math.floor (* (random n i) i)))
            swap (. order i)]
        (tset order i (. order j))
        (tset order j swap)))
    order))

(fn deck [n]
  "The order of deck `n`: the playlist shuffled, starting with something deck `n - 1` didn't end on."
  (let [order (shuffled n)
        last-before (and (> n 0) (. (shuffled (- n 1)) (length order)))]
    ;; Swapping a deck's first two never moves its last, so the shuffle alone says how the
    ;; previous deck ends, with no need to work back through every deck before it.
    (when (and (> (length order) 2) (= (. order 1) last-before))
      (let [first (. order 1)]
        (tset order 1 (. order 2))
        (tset order 2 first)))
    order))

(fn playing [t]
  "Which effect is on at time `t`, when it started, and which one it's fading in from."
  (let [;; Python's t // dwell, which floor(t / dwell) can overshoot by one on a boundary.
        slot (math.floor (/ (- t (% t dwell)) dwell))
        dealt (fn [k] (. (deck (// k (length playlist))) (+ 1 (% k (length playlist)))))]
    (values (dealt slot) (* slot dwell) (if (> slot 0) (dealt (- slot 1)) nil))))

(fn rgb [name ...]
  ;; The server checks what an effect returns, but a crossfade blends two first.
  (when (not= (select :# ...) 3)
    (error (.. name ".fnl returned " (select :# ...) " values, not r, g, b")))
  [...])

(fn color [led t]
  (let [(name start previous) (playing t)
        into (/ (- t start) fade)]
    (if (or (= previous nil) (>= into 1))
        ((. effects name) led (- t start))
        (mix (rgb previous ((. effects previous) led (+ (- t start) dwell)))
             (rgb name ((. effects name) led (- t start)))
             into))))

{: color}
