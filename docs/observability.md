# Observability: metrics and client error reports

How to see what the live server is doing (plan [observability](plans/observability.md), [ADR-0016](adr/0016-metrics-on-a-private-listener.md), #71).

## Metrics

The server serves Prometheus metrics on a **private** listener, `METRICS_ADDR` (`GET /metrics` only). The production
compose sets `METRICS_ADDR=0.0.0.0:9100` and never publishes that port: only containers on the stack's network reach
it. Whoever publishes port 9100 publishes the metrics; don't.

### Start the collector

```sh
docker compose -f docker-compose.prod.yml --env-file .env.prod --profile metrics up -d
```

This adds a `prometheus` container that scrapes `app:9100` every 15 s and keeps 15 days of data (volume
`promdata`). Its UI listens on the host's loopback only (`127.0.0.1:9090`, `PROMETHEUS_PORT` to change it).

The CI deploy runs the host's own compose file in `EC2_APP_DIR` and never overwrites it. To get metrics there, copy
into that directory, once:

- `deploy/prometheus.yml` (as `deploy/prometheus.yml`),
- the app's `METRICS_ADDR: 0.0.0.0:9100` line, the `prometheus` service and the `promdata` volume from
  `docker-compose.prod.yml`,

then `docker compose --profile metrics up -d` there. Check the config with
`docker compose -f docker-compose.prod.yml --env-file .env.prod.example --profile metrics config -q`.

### Open the UI (no SSH, no open port)

With the AWS CLI and the Session Manager plugin on your machine:

```sh
aws ssm start-session --region $REGION --target $INSTANCE \
  --document-name AWS-StartPortForwardingSession \
  --parameters '{"portNumber":["9090"],"localPortNumber":["9090"]}'
```

Then open http://localhost:9090. The deploy role cannot do this; use your own admin credentials.

### The dashboard (Grafana)

The same profile starts **Grafana** with an "FPS Chess" dashboard, provisioned from files in `deploy/grafana/` (the
Prometheus data source and `dashboards/fps-chess.json`): players connected, matches and duels in progress (human vs
bot), practice sessions, the live build, the queues per time control, matches finished and duels decided per hour, the
share of duels ending by timeout, and the health counters (results not saved, Redis/PostgreSQL errors, browser error
reports). It refreshes every 30 s over the last 24 h. Change the dashboard by editing the JSON (edits in the UI are not
saved), then restart Grafana.

Set `GRAFANA_ADMIN_PASSWORD` in `.env` before the first start (unset, the login is `admin` / `admin` and Grafana asks for
a new one). Grafana listens on the host's loopback only (`127.0.0.1:3001`, `GRAFANA_PORT`); open it like Prometheus:

```sh
aws ssm start-session --region $REGION --target $INSTANCE --document-name AWS-StartPortForwardingSession --parameters '{"portNumber":["3001"],"localPortNumber":["3001"]}'
```

then http://localhost:3001 (user `admin`). To install or update it on the EC2, run `deploy/grafana-to-ec2.sh` on your
own computer (aws CLI logged in, jq; the region, instance and `EC2_APP_DIR` come from the `fps-chess` environment's
GitHub variables). Through SSM Run Command it writes `deploy/grafana/` into `EC2_APP_DIR`, adds the `grafana` service as
a `docker-compose.override.yml` beside the host's compose file (an existing, different override stops it), and runs
`docker compose --profile metrics up -d grafana`. The host's compose file must already have the `prometheus` service.
Rerun it after changing the dashboard JSON.

### What there is

All prefixed `fps_chess_`:

| Metric | What |
|---|---|
| `matches_live{opponent}` | matches being played (`human` / `bot`) |
| `matches_finished_total{opponent}` | matches that reached a result |
| `duels_live` | duels being fought |
| `duels_decided_total{reason}` | duels decided: `eliminated`, `timeout`, `abandoned` |
| `practice_live` | practice range sessions |
| `sockets` | open WebSocket sessions |
| `queue_length{time_control}` | seats waiting, per time control |
| `record_failures_total` | finished matches whose result could not be written |
| `redis_errors_total`, `postgres_errors_total` | errors from Redis / PostgreSQL |
| `client_errors_total{outcome}` | client error reports: `logged`, `limited`, `invalid` |
| `matches_aborted_total` | human matches ended with **No result** by a **Server restart** (still running when the **Restart grace** ran out) |
| `socket_limited_total{reason}` | sockets that met their **Socket limits**: `dropped` (a message over the rate, not answered), `oversize` (closed for a message over 4 KiB), `abuse` (closed with 1008 after 200 drops in 10 s), `idle` (closed with 1001 after 60 s of silence; the server pings every 20 s) |
| `build_info{build}` | the commit the server runs |

### Ten useful queries

```promql
sum(fps_chess_matches_live)                                   # matches right now
fps_chess_matches_live{opponent="bot"}                        # of them, against bots
fps_chess_sockets                                             # players connected
sum by (time_control) (fps_chess_queue_length)                # who is waiting, where
increase(fps_chess_matches_finished_total[1d])                # matches finished today, by opponent
sum by (reason) (increase(fps_chess_duels_decided_total[1d])) # how duels end
increase(fps_chess_duels_decided_total{reason="timeout"}[1d]) / ignoring(reason) group_left sum(increase(fps_chess_duels_decided_total[1d]))  # timeout share
increase(fps_chess_record_failures_total[1h]) > 0             # results lost: look at the logs now
rate(fps_chess_postgres_errors_total[5m]) + rate(fps_chess_redis_errors_total[5m])  # store trouble
increase(fps_chess_client_errors_total{outcome="logged"}[1h]) # browser errors this hour
```

`fps_chess_build_info` shows which commit is live (it changes on every deploy).

## Client error reports

Uncaught errors and promise rejections in a player's browser are sent to `POST /api/client-errors`: message (500
characters), stack (20 lines, 4000 characters), build id and the page path, nothing that identifies the player. Each
page load sends at most five, each message once. The server accepts 10 a minute per client IP and 120 a minute in all
(the **Report limit**) and logs each accepted one as a `warn` line with the target `client_error`:

```sh
cd $EC2_APP_DIR
docker compose logs app --since 24h | grep client_error              # the last day's reports
docker compose logs app --since 24h | grep client_error | grep -o 'message="[^"]*"' | sort | uniq -c | sort -rn  # most common
```

The message and stack are the browser's own text, so an error that quotes a URL can carry it; `path` alone is
guaranteed query-free. A report's `build` names the commit it came from; compare it with `fps_chess_build_info` to tell old tabs from the
current build. `client_errors_total{outcome="limited"}` rising means someone is flooding the endpoint.
