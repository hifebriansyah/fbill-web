# fbill: notes for agents

This is the website and the server of fbill. **It also has an Android version and an iOS version. When you change something here, do not forget to make the same change there.**

| Folder | What it is | Repo |
|---|---|---|
| `../fbill-android` | Android app (Kotlin, Jetpack Compose) | https://github.com/hifebriansyah/fbill-android |
| `../fbill-ios` | iOS app (Swift, SwiftUI) | https://github.com/hifebriansyah/fbill-ios |

- Nothing is shared by code: each project has its own copy, so every change has to be made by hand in each one.
- Keep the same in all three: the server API (`src/lib.rs`), how amounts and dates are written, the texts, and the colours.
- Apps that are already installed keep using the API: add to it, do not change or remove what they use.
- The reading of a photo happens only on the server (`src/bill.rs`, `src/reader.rs`), so a better question to the model helps all three at once.
- After a change of the question or the model, scan each kind of bill several times: one right answer proves little (see "Reading a bill" in `README.md`).
- A change that only concerns this platform (a build setting, a platform bug) stays here. Say so when you finish.
- If you cannot change or test another version now, tell the user which one is behind and what is missing.
- Each project is its own git repo: commit in each one, and keep each `README.md` current.
