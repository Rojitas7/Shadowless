# Game-aware Core library

`library-games [offset]` returns `library total=<n> next=<offset|end>`
followed by entries of the form
`<bytes>:<mtime-secs>:<escaped-relative-path>:<mode>:<escaped-game>`.
Paths and game names use the usual percent escaping. For example,
`42:1700000000:My%20Game%2FReplay_a.mp4:replay:My%20Game` identifies
`My Game/Replay_a.mp4`. A flat clip has an empty game field. Client
`LibraryClip` exposes the relative path in `name`, the folder in `game`,
and a `LibraryMode` in `mode`.

Core classifies the basename using the capture prefixes `Recording_`
(`recording`) and `Replay_` (`replay`), case-insensitively. All other
basenames use `clip`. `library [offset]` keeps its three-field entries.
The client falls back to that command on older Core versions and derives
the metadata from the returned path.

The library scans the root and one visible folder level. `probe`, `thumb`,
`trim` (including Replace), `markers` and marker exports accept the escaped
relative path. Trim exports stay beside the source. Restore by version ID
uses the original path, including its game folder.

`game_folders` defaults off and files new saves only when Core already knows
the game. It moves the marker journal with the clip, and embedded chapters
travel in the media file. Recovery versions are bound to their original path,
so filing leaves clips with history in place and skips destinations reserved
by history. Saves also stay in place while an editor operation can update
recovery history, or if checking the store fails. There is no bulk migration.
