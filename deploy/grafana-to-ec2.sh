#!/usr/bin/env bash
# Install or update Grafana and the "FPS Chess" dashboard on the EC2, from
# this checkout, without pasting anything into a shell there
# (docs/observability.md, "The dashboard (Grafana)").
#
# Run it on your own computer, from the repo root:
#   deploy/grafana-to-ec2.sh
#
# It needs the aws CLI (logged in) and jq. The region, instance and app
# directory come from the fps-chess environment's GitHub variables (gh), or
# from AWS_REGION, EC2_INSTANCE_ID and EC2_APP_DIR when set.
#
# What it does on the host, through SSM Run Command (as root):
#   - writes deploy/grafana/ (data source, dashboard) into the app directory;
#   - adds the grafana service in docker-compose.override.yml next to the
#     host's compose file (docker compose reads it on its own; an existing
#     override that differs is left alone and the script stops);
#   - starts it: docker compose --profile metrics up -d grafana.
# The host's docker-compose.yml must already have the prometheus service.
# Rerun it after changing the dashboard JSON.
set -euo pipefail

cd "$(dirname "$0")/.."

var() {
  gh variable get "$1" --env fps-chess 2>/dev/null || true
}
REGION=${AWS_REGION:-$(var AWS_REGION)}
INSTANCE=${EC2_INSTANCE_ID:-$(var EC2_INSTANCE_ID)}
APP_DIR=${EC2_APP_DIR:-$(var EC2_APP_DIR)}
for v in REGION INSTANCE APP_DIR; do
  [ -n "${!v}" ] || { echo "missing $v (set AWS_REGION, EC2_INSTANCE_ID, EC2_APP_DIR)" >&2; exit 1; }
done
case "$APP_DIR" in /*) ;; *) echo "EC2_APP_DIR must be absolute" >&2; exit 1;; esac

stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
mkdir -p "$stage/deploy"
cp -r deploy/grafana "$stage/deploy/"
# The grafana service of docker-compose.prod.yml, without the shared logging
# anchor (it is not visible from an override file).
cat >"$stage/docker-compose.override.yml" <<'YAML'
# Written by deploy/grafana-to-ec2.sh: the grafana service of
# docker-compose.prod.yml (profile metrics, loopback only).
services:
  grafana:
    image: grafana/grafana:11.3.0
    profiles: [metrics]
    restart: unless-stopped
    environment:
      # Set it in .env; empty = Grafana's "admin", changed at first login.
      GF_SECURITY_ADMIN_PASSWORD: ${GRAFANA_ADMIN_PASSWORD:-}
      GF_USERS_ALLOW_SIGN_UP: "false"
      GF_AUTH_ANONYMOUS_ENABLED: "false"
      GF_ANALYTICS_REPORTING_ENABLED: "false"
      GF_DASHBOARDS_DEFAULT_HOME_DASHBOARD_PATH: /var/lib/grafana/dashboards/fps-chess.json
    volumes:
      - ./deploy/grafana/provisioning:/etc/grafana/provisioning:ro
      - ./deploy/grafana/dashboards:/var/lib/grafana/dashboards:ro
      - grafanadata:/var/lib/grafana
    ports: ["127.0.0.1:${GRAFANA_PORT:-3001}:3000"]
    depends_on: [prometheus]
    logging:
      driver: json-file
      options: { max-size: "10m", max-file: "3" }

volumes:
  grafanadata:
YAML

bundle=$(tar -C "$stage" -czf - deploy docker-compose.override.yml | base64 -w0)
echo "bundle: ${#bundle} bytes"

params=$(jq -n --arg dir "$APP_DIR" --arg b "$bundle" '{
  commands: [
    "set -eu",
    "cd \($dir)",
    "tmp=$(mktemp -d); trap \"rm -rf $tmp\" EXIT",
    "echo \($b) | base64 -d | tar -C $tmp -xzf -",
    "if [ -f docker-compose.override.yml ] && ! cmp -s docker-compose.override.yml $tmp/docker-compose.override.yml; then echo \"docker-compose.override.yml exists and differs: not touched\" >&2; exit 1; fi",
    "docker compose --profile metrics config --services | grep -qx prometheus || { echo \"no prometheus service in the host compose file\" >&2; exit 1; }",
    "mkdir -p deploy && rm -rf deploy/grafana && cp -r $tmp/deploy/grafana deploy/",
    "cp $tmp/docker-compose.override.yml .",
    "docker compose config --quiet",
    "docker compose --profile metrics up -d grafana",
    "docker compose --profile metrics restart grafana",
    "docker compose --profile metrics ps prometheus grafana"
  ],
  executionTimeout: ["300"]
}')

id=$(aws ssm send-command --region "$REGION" \
  --instance-ids "$INSTANCE" \
  --document-name AWS-RunShellScript \
  --comment "fps-chess grafana" \
  --parameters "$params" \
  --query Command.CommandId --output text)
echo "SSM command $id"

status=Pending
for _ in $(seq 1 60); do
  sleep 5
  status=$(aws ssm get-command-invocation --region "$REGION" --command-id "$id" \
    --instance-id "$INSTANCE" --query Status --output text 2>/dev/null || echo Pending)
  case "$status" in Pending|InProgress|Delayed) continue;; esac
  break
done

aws ssm get-command-invocation --region "$REGION" --command-id "$id" --instance-id "$INSTANCE" \
  --query '[StandardOutputContent, StandardErrorContent]' --output text
echo "status: $status"
[ "$status" = Success ] || exit 1

cat <<EOF

Grafana is up on the EC2's 127.0.0.1:3001. Open it with:
  aws ssm start-session --region $REGION --target $INSTANCE --document-name AWS-StartPortForwardingSession --parameters '{"portNumber":["3001"],"localPortNumber":["3001"]}'
then http://localhost:3001 (user admin; without GRAFANA_ADMIN_PASSWORD in the host's .env
the first password is admin and Grafana asks for a new one).
EOF
