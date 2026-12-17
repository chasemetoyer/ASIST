# Security policy

A.S.I.S.T. runs AI agents on your Mac with access to your projects, your agent sign-ins and, once
you add keys, paid model providers. Security reports are welcome and taken seriously.

## Reporting a vulnerability

Please report it privately through GitHub: open the repository's **Security** tab and choose
**Report a vulnerability**. Don't open a public issue, and don't include real secrets in the
report; describe where a secret was exposed instead.

Include what you found, how to reproduce it, the macOS version, and the commit you tested. You'll
get an acknowledgement, and the fix will be credited to you unless you'd rather it weren't.

## What is in scope

- The agent sandbox: anything an agent, an experiment or a worker can read, write, run or reach
  outside what its mandate allows.
- Approvals and spending: any way to spend money, widen a mandate, or approve a card without the
  window's presence secret and a valid signature.
- Secrets: any path by which a stored secret value reaches the database, a log, an agent, an
  experiment that didn't declare it, or the network.
- The local API: requests that get past the token check or the loopback guard.

## Known issues

- A chat without an agent profile runs your own agent CLI as you, outside the sandbox. Objectives
  and profile chats run inside it.

## Supported versions

Only the latest commit on `main` is supported.
