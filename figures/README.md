# Figures

Pictures that set the original Theo (Python) beside the same application rewritten under `last`. They are meant for explaining the method, and for a paper. Each is one self-contained page: open it in a browser. All follow the browser's light or dark setting.

| File | What it shows | Made by |
|---|---|---|
| `theo-all-modules.html` | **Every low-level piece and every connection**, both drawn the same way: pieces round a circle, one line per connection. Left, the original's 116 files and 464 imports. Right, the new design's 25 parts and the 34 wires between them. Point at a name to see only its connections. | `viewer/all_modules.py` |
| `theo-compare.html` | **The same seven groups, side by side.** The original's files are grouped under the four boxes of the new design, plus three groups for what the new design keeps outside (the library's lookups; storage, web server and log; the AI gateway). Left, every import between two groups, with how many. Right, the new design's connections between the same groups. | `viewer/same_scope.py`, then `viewer/compare.py` |
| `theo-original-by-package.html` | The original as its own folders arrange it, in the same viewer the new design uses. Open a box to go in. | `viewer/extract_py.py`, then `viewer/build.py` |
| `../systems/theo/generated/view.html` | **The new design as a person reads it:** one box at a time, each with its purpose, its wires and their reasons, and its promises with the tests behind them. This is the picture to set against the left half of `theo-all-modules.html`. | `tool/pow.py view systems/theo` |

`figures/make.sh` rebuilds all of them.

## The numbers, and what they do and do not say

| | Original | New design |
|---|---|---|
| Low-level pieces | 116 files | 25 parts |
| Connections between them | 464 imports | 34 wires |
| Loops among them | 351 | 2 |
| Among the seven groups: connected pairs (of 21) | 19 | 8 |
| Among the seven groups: pairs where each depends on the other | 7 | 0 |
| Among the seven groups: loops | 13 | 2 |
| Among the four boxes inside the frame: loops | 2 | 0 |

A loop is counted ignoring the direction of arrows: connected pairs, minus pieces, plus separate clusters. A tree scores 0.

Read these with care:

- **The new design is not loop-free when flattened.** Every view a person opens is a tree. Flattened to its 25 parts there are two loops: `chats`, `directing` and `record` form a triangle; and a longer one runs from `questions` through `usage`, `costs`, `short_versions` and `record` back to `chats`. Both come from two wires joining the same pair of boxes one level up. "Every view is a tree" is a weaker promise than "the whole is a tree".
- **Drawn with the outside, the new design has two loops among the seven groups**, because `conversations` and `bible_reader` each connect to `readers`, to the AI and to the library. The rules do not count these: nothing can pass from one part to another through the library or an adapter.
- **The two sides do not cover the same ground.** The original's 116 files include 30 (about 5,200 lines) for building the library, the command lines and the book queue, which the new design does not cover; `theo-compare.html` leaves them out, `theo-all-modules.html` shows them in grey. The new design has no storage, web layer or AI adapters yet, and they will add connections when they exist.
- **Where each original file is put is a judgement**, written down in `viewer/same_scope.py`. Each web-route file is with the box it serves, which is where the original keeps its step-by-step logic. Putting the routes outside instead would make the original's four boxes look somewhat cleaner.
- **An import and a wire are not the same kind of thing.** An import lets one file call anything in another. A wire carries one named kind of message one way. The counts are comparable as "how many things must I hold in mind", not as equal units.
- Neither side draws the outside libraries or adapters each piece uses.
