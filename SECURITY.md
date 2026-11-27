# Security policy

## Reporting a vulnerability

Please report security problems **privately**, not in a public issue.

Use GitHub's private vulnerability reporting: open the repository's
**Security** tab and choose **Report a vulnerability**
(<https://github.com/Gauge/RPGMrt/security/advisories/new>). Only the
maintainers can see the report. Include:

- the RPGMrt version (`rpgmrt --version`) and your operating system;
- what an attacker can do, and what they need first (a crafted game folder,
  a malicious model server, a crafted translation pack, local access, …);
- steps or a minimal synthetic reproduction. **Do not attach commercial game
  files or game text**; a small synthetic game folder is enough.

We aim to acknowledge a report within a week, and to agree a disclosure date
with you once a fix is ready. Please give us a reasonable time to ship a fix
before disclosing publicly.

## Supported versions

Only the latest release receives security fixes.

## What RPGMrt touches

These are the parts of the system RPGMrt can reach, and the best places to
look for problems:

- **API keys.** Keys for translation services are stored in the operating
  system's keychain (Secret Service on Linux, Credential Manager on Windows)
  and are never written to `config.json` or to logs.
- **Network.** RPGMrt only connects to the translator you chose, the standard
  local AI ports on this computer, a private-network scan when you press
  **Scan network**, and pinned download addresses for catalogue models and
  the llama.cpp server. There are no update checks and no telemetry uploads.
  The managed llama.cpp server binds to `127.0.0.1` on a random port.
- **Model output is untrusted.** Answers from any model are validated as plain
  display strings before they are written into a game's working copy. A
  model answer that could change game code or data structure is a bug.
- **Translation packs** (`.rpgmrt` files) from other people are untrusted
  input, parsed and validated on import.
- **Running games.** RPGMrt runs game executables you chose (natively, or
  through Proton on Linux), from a working copy in its data folder. Games run
  with your user's permissions; RPGMrt does not sandbox normal play. Original
  game folders are only ever read.
- **Diagnostics.** **Run Diagnostics** plays a disposable copy of the game. On
  Linux it runs inside Bubblewrap with private network, mount, PID and IPC
  namespaces and a read-only view of the host. A way for a game to escape that
  sandbox, or to reach the network from it, is a security bug. On Windows the
  disposable copy runs in a normal window without that isolation.
- **Local patches.** JavaScript you add as a local patch runs inside the game,
  in working copies only, and only when you enable it for that game.

Out of scope: problems in the games themselves, in Proton, Wine, NW.js or
llama.cpp (please report those upstream), and behaviour that needs an
attacker to already control your user account.
