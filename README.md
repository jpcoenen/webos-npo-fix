# NPO Start Fix

A Homebrew Channel utility for rooted LG webOS TVs. It blocks Topspin and Atconnect fetches inside the official NPO Start app and clears its Govolte retry queue. Large queues can cause long JavaScript pauses on older TVs. This targets that specific cause of freezes.

## Install

1. On a rooted TV with Homebrew Channel root access, add this custom repository URL to Homebrew Channel:

   `https://raw.githubusercontent.com/jpcoenen/webos-npo-fix/main/homebrew/apps.json`

2. Refresh the catalog and install **NPO Start Fix**. You can also download the ARM IPK from [Releases](https://github.com/jpcoenen/webos-npo-fix/releases/latest).
3. Open **NPO Start Fix**, choose **Enable fix** with the remote, then open the official **NPO Start** app. A large existing queue can cause one automatic reload.
4. Return to the utility while NPO Start is still open to check **Patched** and **0 items**. An empty JSON array occupies two bytes. **Clear queue now** removes the saved queue without enabling the daemon.

Requires an ARMv7-compatible TV, Homebrew Channel's root exec service and boot hooks, and the local Chromium inspector at 127.0.0.1:9998 with an inspectable NPO page. No external debugging connection is needed. The official app must use https://smarttv.npoplayer.nl/. Older firmware and future NPO changes may affect compatibility.

## What changes

The utility links its startup script at `/var/lib/webosbrew/init.d/61-npofix` and stores enabled state in `/home/root/npofix/config.json`. A Rust process subscribes to foreground app events via Luna. When NPO Start enters the foreground, the process briefly attaches to its DevTools target, removes only `Govolte_queue`, wraps fetch in memory and disconnects. The daemon remembers the target ID and checks that the current document still owns the wrapper. While NPO is in the foreground it checks once a minute to recover from same-target navigation or a replaced fetch function. It never keeps the debugger attached. If the stored queue exceeds 50,000 characters, the initial patch can trigger one reload to discard the in-memory backlog. The follow-up patch skips further reloads.

On supported NPO player versions, the fix also skips the stream tracker's repeated playback-position analytics callback. This avoids session and date calculations on each video time update. A capture listener detects new trackers without polling. Other player callbacks stay intact. If NPO changes its internal player interface, the fetch block still works. This optimization does not prevent Chromium's periodic low-memory garbage collection.

Requests to topspin.npo.nl and atconnect.npo.nl receive a synthetic successful response. Other fetches pass through. The utility does not edit LG Store files, login data or DNS settings. Requests made before attachment or by other networking APIs may still reach NPO.

While the status screen is visible it checks the page every four seconds. If another inspector holds the target, wait for it to detach. After a short burst of retries the daemon checks every 30 seconds while NPO stays in the foreground. Switching away and back starts an immediate check. The UI shows size alone for large queues to avoid parsing them repeatedly. Service controls still work if the inspector is unavailable. The daemon records short failure messages in a size-limited log at `/tmp/npofix.log` without page or account data.

**Disable fix** removes the hook and stops the daemon. A running daemon detects package replacement and restarts itself, or cleans up the hook on removal after at least 15 seconds of continuous absence. It tries to restore fetch and the current tracker immediately and detach the media listener. If the page was busy, fully closing NPO Start discards the in-memory changes. Disable before uninstalling if the daemon is stopped.

## Build and release

On Linux with stable Rust, Python 3, Node.js and GNU tar:

```sh
rustup target add armv7-unknown-linux-musleabihf
cargo test --locked
node tests/shim.cjs
node tests/ui.cjs
dash tests/autostart.sh
bash build-ipk.sh
```

The static ARM package is written to `dist/`. For a release, update the version in Cargo.toml, Cargo.lock and app/appinfo.json, commit to main, then push a matching vX.Y.Z tag. GitHub Actions tests, builds, publishes a GitHub Release and commits the Homebrew index with the IPK's byte length and SHA-256 digest. Forks must also change the repository path in make-index.py.
