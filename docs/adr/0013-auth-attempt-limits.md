# ADR-0013: Attempt limits on login and signup, fixed windows in Redis

Status: accepted (2026-11-28, plan [auth-throttle](../plans/auth-throttle.md), #58).

`POST /api/auth/login` and `POST /api/auth/signup` took unlimited attempts, so a password could be guessed at full
speed and signups spammed. We add an **Attempt limit**: fixed-window counters in Redis (the store session tokens
already need), per client IP and per lowercased **Username**. Past a limit the server answers `429
{"error":"too many attempts"}` with `Retry-After` (the counter's remaining TTL), before any password hashing.

## Considered options

- **Sliding windows** (a sorted set per counter): no 2× burst at a window boundary, but more Redis work and code;
  the burst is acceptable at these limits.
- **Fixed windows, `INCR` before the decision** (chosen): one key per counter, atomic, so concurrent requests cannot
  all slip past a check-then-record gap. A refused attempt still increments, but the TTL is set only when the window
  opens, so refusing never extends the wait.
- **In-process counters**: no Redis needed, but lost on restart and wrong with more than one server process.

## Consequences

- **A locked username refuses the correct password too.** Otherwise the attempt that succeeds reveals the password
  and the limit protects nothing. So anyone can lock an account out of new logins for up to 15 min; accepted
  (existing session tokens keep working). A successful login clears the username's count.
- **Fail open.** A Redis error while counting lets the attempt through with a warning; login and signup need Redis
  for the session token anyway.
- **The client IP is the TCP peer** unless the peer is in `TRUSTED_PROXIES`; only then is `X-Forwarded-For`
  read (rightmost untrusted entry). Unset in production behind a proxy, every player shares the proxy's IP and its
  per-IP limits: the deploy must set it.
- IPv6 clients are counted per /64, since one host commonly holds a whole /64.
- Players behind one shared IP (a school, an office NAT) share its 30 logins per 15 min, successes included: accepted at
  this game's scale; only that IP can spend the budget.
